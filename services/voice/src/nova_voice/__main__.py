"""Punto de entrada: `python -m nova_voice`.

NOVA pasa el puerto y el token por variables de entorno. Cuando NOVA se
cierra, su extremo de la entrada estándar se cierra y este proceso termina.
"""

from __future__ import annotations

import logging
import os
import sys
import threading

import uvicorn

from .app import create_app

log = logging.getLogger("nova_voice")


def _watch_parent(server: uvicorn.Server) -> None:
    try:
        while sys.stdin.buffer.read(1024):
            pass
    except (OSError, ValueError):
        pass
    log.info("NOVA se cerró; apago el motor")
    server.should_exit = True


def main() -> int:
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    try:
        port = int(os.environ["NOVA_PORT"])
        token = os.environ["NOVA_TOKEN"]
    except (KeyError, ValueError):
        log.error("faltan NOVA_PORT o NOVA_TOKEN; este motor lo arranca NOVA")
        return 2

    app = create_app(token)
    config = uvicorn.Config(
        app,
        host="127.0.0.1",
        port=port,
        log_level="warning",
        access_log=False,
        ws_ping_interval=20,
    )
    server = uvicorn.Server(config)
    threading.Thread(target=_watch_parent, args=(server,), daemon=True).start()
    log.info("motor escuchando en 127.0.0.1:%s", port)
    try:
        server.run()
    finally:
        app.state.voice.shutdown()
    return 0


if __name__ == "__main__":
    sys.exit(main())
