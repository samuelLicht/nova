"""Aplicación HTTP y WebSocket del motor.

Solo acepta conexiones de este mismo equipo, con el token que NOVA genera
en cada arranque. Un navegador no puede conectarse: se rechaza cualquier
petición que traiga cabecera Origin.
"""

from __future__ import annotations

import hmac

from fastapi import FastAPI, HTTPException, Request, WebSocket, status
from fastapi.middleware.trustedhost import TrustedHostMiddleware
from starlette.websockets import WebSocketDisconnect

from . import SERVICE_NAME, __version__

ALLOWED_HOSTS = ["127.0.0.1", "localhost"]


def _token_ok(header: str | None, token: str) -> bool:
    if not header or not header.startswith("Bearer "):
        return False
    return hmac.compare_digest(header.removeprefix("Bearer ").encode(), token.encode())


def create_app(token: str) -> FastAPI:
    if len(token) < 32:
        raise ValueError("el token del motor es demasiado corto")

    app = FastAPI(title="NOVA motor local", docs_url=None, redoc_url=None, openapi_url=None)
    app.add_middleware(TrustedHostMiddleware, allowed_hosts=ALLOWED_HOSTS)
    app.state.listening = False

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
        try:
            while True:
                message = await socket.receive_json()
                await socket.send_json(handle(app, message))
        except WebSocketDisconnect:
            return

    return app


def handle(app: FastAPI, message: object) -> dict[str, object]:
    """Responde un mensaje del canal. Los tipos crecen fase a fase."""
    if not isinstance(message, dict) or not isinstance(message.get("type"), str):
        return {"type": "error", "message": "mensaje sin tipo"}
    kind = message["type"]
    msg_id = message.get("id")
    if kind == "ping":
        return {"type": "pong", "id": msg_id}
    if kind == "status":
        return {
            "type": "status",
            "id": msg_id,
            "version": __version__,
            "listening": app.state.listening,
        }
    return {"type": "error", "id": msg_id, "message": f"tipo desconocido: {kind}"}
