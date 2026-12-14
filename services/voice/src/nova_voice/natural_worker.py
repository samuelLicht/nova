"""La voz natural corre en un proceso aparte.

Cargar PyTorch y Chatterbox deja congelado por varios segundos al proceso que los
carga: Windows carga las librerías de la GPU sin soltar el intérprete. Si eso
pasara dentro del motor, NOVA no recibiría respuestas mientras tanto. En un
proceso aparte el motor sigue atendiendo, y al cerrarlo se libera toda la memoria
de la GPU.

El motor y este proceso se hablan por una tubería: el motor manda un pedido y
espera la respuesta `(ok, valor)`.
"""

from __future__ import annotations

import contextlib
import logging
import multiprocessing as mp
import os
import threading
from pathlib import Path
from typing import Any

import numpy as np

log = logging.getLogger("nova.voz")

LANGUAGE = "es"
NO_CUDA = (
    "La voz natural necesita la GPU con CUDA y no la encontré; uso la voz ligera. "
    "Revisa que PyTorch se haya instalado con CUDA."
)
# Solo para las pruebas: un modelo de mentira que no necesita PyTorch.
FAKE_ENV = "NOVA_FAKE_CHATTERBOX"


class WorkerError(RuntimeError):
    """El proceso de la voz natural no pudo hacer lo pedido."""


class ChatterboxProcess:
    """Abre el proceso, espera a que cargue el modelo y le pide frases."""

    def __init__(self, model_dir: Path, device: str = "cuda") -> None:
        ctx = mp.get_context("spawn")
        self._conn, child = ctx.Pipe()
        self._proc = ctx.Process(
            target=serve,
            args=(child, str(model_dir), device),
            daemon=True,
            name="nova-voz-natural",
        )
        self._proc.start()
        child.close()
        self._lock = threading.Lock()
        try:
            self._receive()  # avisa cuando terminó de cargar
        except WorkerError:
            self.close()
            raise

    def _receive(self) -> Any:  # noqa: ANN401
        try:
            ok, value = self._conn.recv()
        except (EOFError, OSError) as exc:
            raise WorkerError("el proceso de la voz natural se cerró") from exc
        if not ok:
            raise WorkerError(value)
        return value

    def _call(self, *request: object) -> Any:  # noqa: ANN401
        with self._lock:
            try:
                self._conn.send(request)
            except (EOFError, OSError) as exc:
                raise WorkerError("el proceso de la voz natural se cerró") from exc
            return self._receive()

    def prepare(self, voice: str, wav: Path) -> None:
        """Saca el timbre de `voice` de una grabación."""
        self._call("prepare", voice, str(wav))

    def generate(self, text: str, voice: str) -> tuple[np.ndarray, int]:
        samples, rate = self._call("generate", text, voice)
        return np.asarray(samples, dtype=np.float32), int(rate)

    def close(self) -> None:
        with contextlib.suppress(EOFError, OSError):
            self._conn.send(("quit",))
        self._proc.join(5)
        if self._proc.is_alive():
            self._proc.terminate()
            self._proc.join(5)
        self._conn.close()


class _FakeModel:
    sr = 24_000

    def __init__(self) -> None:
        self.conds: Any = None

    def prepare_conditionals(self, path: str) -> None:
        if not Path(path).is_file():
            raise FileNotFoundError(path)
        self.conds = path

    def generate(self, text: str, language_id: str) -> np.ndarray:
        if text == "falla":
            raise RuntimeError("CUDA out of memory")
        return np.full((1, len(text) * 100), 0.25, dtype=np.float32)


def _load(model_dir: Path, device: str) -> Any:  # noqa: ANN401
    if os.environ.get(FAKE_ENV):
        return _FakeModel()
    import torch

    if device == "cuda" and not torch.cuda.is_available():
        raise WorkerError(NO_CUDA)
    from .natural import load_chatterbox

    return load_chatterbox(model_dir, device)


def _to_numpy(wav: Any) -> np.ndarray:  # noqa: ANN401
    if isinstance(wav, np.ndarray):
        return wav.reshape(-1).astype(np.float32)
    return wav.squeeze(0).detach().cpu().numpy().astype(np.float32)


def serve(conn: Any, model_dir: str, device: str) -> None:  # noqa: ANN401
    """Lo que corre dentro del proceso de la voz natural."""
    # Ctrl+C en la consola llega también a este proceso: se cierra sin ruido.
    with contextlib.suppress(KeyboardInterrupt):
        _serve(conn, model_dir, device)


def _serve(conn: Any, model_dir: str, device: str) -> None:  # noqa: ANN401
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    # Sin barras de progreso en el registro: tqdm lee esto al importarse.
    os.environ["TQDM_DISABLE"] = "1"
    try:
        model = _load(Path(model_dir), device)
    except WorkerError as exc:
        conn.send((False, str(exc)))
        return
    except Exception as exc:  # noqa: BLE001
        log.exception("no pude cargar la voz natural")
        conn.send((False, f"La voz natural no cargó ({exc}); uso la voz ligera."))
        return
    conn.send((True, None))
    log.info("voz natural cargada en %s", device)

    timbres: dict[str, Any] = {}
    while True:
        try:
            request = conn.recv()
        except (EOFError, OSError):
            return  # el motor se cerró
        kind = request[0]
        if kind == "quit":
            return
        try:
            if kind == "prepare":
                _, voice, path = request
                model.prepare_conditionals(path)
                timbres[voice] = model.conds
                conn.send((True, None))
            elif kind == "generate":
                _, text, voice = request
                model.conds = timbres[voice]
                wav = model.generate(text, language_id=LANGUAGE)
                conn.send((True, (_to_numpy(wav), int(model.sr))))
            else:
                conn.send((False, f"pedido desconocido: {kind}"))
        except Exception as exc:  # noqa: BLE001
            log.exception("la voz natural falló")
            conn.send((False, str(exc)))
