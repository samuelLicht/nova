"""El canal real: uvicorn de verdad y un cliente WebSocket, como lo usa la app."""

import json
import socket
import threading
import time

import uvicorn
from fakes import FakeComponents
from websockets.sync.client import connect

from nova_voice.app import create_app

TOKEN = "b" * 64


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def test_websocket_works_through_uvicorn(tmp_path) -> None:
    port = free_port()
    app = create_app(TOKEN, FakeComponents(tmp_path))
    server = uvicorn.Server(uvicorn.Config(app, host="127.0.0.1", port=port, log_level="warning"))
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    try:
        for _ in range(100):
            if server.started:
                break
            time.sleep(0.05)
        url = f"ws://127.0.0.1:{port}/ws"
        with connect(url, additional_headers={"Authorization": f"Bearer {TOKEN}"}) as ws:
            first = json.loads(ws.recv(timeout=5))
            assert first["type"] == "voice_state"
            ws.send(json.dumps({"type": "ping", "id": 1}))
            reply = json.loads(ws.recv(timeout=5))
            assert reply["id"] == 1
    finally:
        server.should_exit = True
        thread.join(timeout=5)
        app.state.voice.shutdown()
