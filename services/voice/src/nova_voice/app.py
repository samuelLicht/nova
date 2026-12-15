"""Aplicación HTTP y WebSocket del motor.

Solo acepta conexiones de este mismo equipo, con el token que NOVA genera
en cada arranque. Un navegador no puede conectarse: se rechaza cualquier
petición que traiga cabecera Origin.
"""

from __future__ import annotations

import asyncio
import contextlib
import hmac
import logging
from typing import Any

from fastapi import FastAPI, HTTPException, Request, WebSocket, status
from fastapi.middleware.trustedhost import TrustedHostMiddleware
from starlette.websockets import WebSocketDisconnect

from . import SERVICE_NAME, __version__
from .voice import Components, RealComponents, VoiceEngine

log = logging.getLogger("nova_voice")

ALLOWED_HOSTS = ["127.0.0.1", "localhost"]


def _token_ok(header: str | None, token: str) -> bool:
    if not header or not header.startswith("Bearer "):
        return False
    return hmac.compare_digest(header.removeprefix("Bearer ").encode(), token.encode())


def create_app(token: str, components: Components | None = None) -> FastAPI:
    if len(token) < 32:
        raise ValueError("el token del motor es demasiado corto")

    app = FastAPI(title="NOVA motor local", docs_url=None, redoc_url=None, openapi_url=None)
    app.add_middleware(TrustedHostMiddleware, allowed_hosts=ALLOWED_HOSTS)
    app.state.sink = None

    def emit(event: dict[str, Any]) -> None:
        sink = app.state.sink
        if sink is None:
            return
        loop, queue = sink
        with contextlib.suppress(RuntimeError):  # el bucle ya cerró
            loop.call_soon_threadsafe(queue.put_nowait, event)

    app.state.voice = VoiceEngine(components or RealComponents(), emit)

    def check(request: Request) -> None:
        if request.headers.get("origin") is not None:
            raise HTTPException(status.HTTP_403_FORBIDDEN, "origen no permitido")
        if not _token_ok(request.headers.get("authorization"), token):
            raise HTTPException(status.HTTP_401_UNAUTHORIZED, "token inválido")

    @app.get("/health")
    def health(request: Request) -> dict[str, str]:
        check(request)
        return {"status": "ok", "service": SERVICE_NAME, "version": __version__}

    @app.websocket("/ws")
    async def ws(socket: WebSocket) -> None:
        if socket.headers.get("origin") is not None or not _token_ok(
            socket.headers.get("authorization"), token
        ):
            await socket.close(code=status.WS_1008_POLICY_VIOLATION)
            return
        await socket.accept()
        queue: asyncio.Queue[dict[str, Any]] = asyncio.Queue()
        # Un solo cliente: NOVA. Si se reconecta, el anterior deja de recibir eventos.
        app.state.sink = (asyncio.get_running_loop(), queue)
        queue.put_nowait(app.state.voice.snapshot())

        async def sender() -> None:
            while True:
                event = await queue.get()
                try:
                    await socket.send_json(event)
                except (TypeError, ValueError):
                    # Un evento que no se puede enviar no debe dejar a NOVA sin respuestas.
                    log.exception("no pude enviar %s", event.get("type"))

        sending = asyncio.create_task(sender())
        try:
            while True:
                message = await socket.receive_json()
                reply = await asyncio.to_thread(handle, app, message)
                queue.put_nowait(reply)
        except WebSocketDisconnect:
            return
        except RuntimeError:
            # NOVA cerró el canal mientras le enviábamos algo: es una desconexión normal.
            log.info("NOVA cerró el canal")
            return
        finally:
            if app.state.sink is not None and app.state.sink[1] is queue:
                app.state.sink = None
            sending.cancel()

    return app


def handle(app: FastAPI, message: object) -> dict[str, object]:
    """Responde un mensaje del canal."""
    if not isinstance(message, dict) or not isinstance(message.get("type"), str):
        return {"type": "error", "message": "mensaje sin tipo"}
    kind = message["type"]
    msg_id = message.get("id")
    voice: VoiceEngine = app.state.voice
    try:
        reply = _dispatch(voice, kind, message)
    except ValueError as exc:
        return {"type": "error", "id": msg_id, "message": str(exc)}
    except Exception as exc:  # noqa: BLE001
        log.exception("falló %s", kind)
        return {"type": "error", "id": msg_id, "message": str(exc)}
    return {**reply, "id": msg_id}


def _text(message: dict[str, Any], key: str, limit: int) -> str:
    value = message.get(key)
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"falta {key}")
    if len(value) > limit:
        raise ValueError(f"{key} es demasiado largo")
    return value


def _dispatch(voice: VoiceEngine, kind: str, message: dict[str, Any]) -> dict[str, object]:
    ok: dict[str, object] = {"type": "ok"}
    if kind == "ping":
        return {"type": "pong"}
    if kind == "status":
        return {"type": "status", "version": __version__, "voice": voice.state()}
    if kind == "voice_configure":
        settings = message.get("settings")
        if not isinstance(settings, dict):
            raise ValueError("faltan los ajustes")
        voice.configure(settings)
        return ok
    if kind == "voice_listen":
        voice.listen_now()
        return ok
    if kind == "voice_cancel":
        voice.cancel()
        return ok
    if kind == "speak":
        voice.speak(
            _text(message, "speak_id", 64),
            _text(message, "text", 20_000),
            follow_up=message.get("follow_up") is True,
        )
        return ok
    if kind == "stop_speaking":
        voice.stop_speaking()
        return ok
    if kind == "voice_preview":
        voice.preview(_text(message, "voice", 32))
        return ok
    if kind == "models_status":
        return voice.models_status()
    if kind == "models_download":
        voice.download_models()
        return ok
    if kind == "devices":
        return voice.devices()
    raise ValueError(f"tipo desconocido: {kind}")
