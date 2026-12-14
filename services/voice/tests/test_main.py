"""Prueba de punta a punta: arranca el motor real y lo apaga cerrando stdin."""

import json
import os
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

SRC = Path(__file__).resolve().parents[1] / "src"
TOKEN = "b" * 64


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def health(port: int) -> dict:
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/health", headers={"Authorization": f"Bearer {TOKEN}"}
    )
    with urllib.request.urlopen(request, timeout=1) as response:  # noqa: S310
        return json.load(response)


def test_engine_starts_and_stops_when_parent_closes_stdin() -> None:
    port = free_port()
    env = {**os.environ, "NOVA_PORT": str(port), "NOVA_TOKEN": TOKEN, "PYTHONPATH": str(SRC)}
    proc = subprocess.Popen(  # noqa: S603
        [sys.executable, "-m", "nova_voice"],
        stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=env,
    )
    try:
        deadline = time.monotonic() + 15
        while True:
            try:
                assert health(port)["status"] == "ok"
                break
            except OSError:
                assert proc.poll() is None, "el motor se cerró al arrancar"
                assert time.monotonic() < deadline, "el motor no respondió"
                time.sleep(0.1)
        proc.stdin.close()
        assert proc.wait(timeout=10) == 0
    finally:
        if proc.poll() is None:
            proc.kill()


def test_engine_refuses_to_start_without_env() -> None:
    env = {k: v for k, v in os.environ.items() if not k.startswith("NOVA_")}
    env["PYTHONPATH"] = str(SRC)
    result = subprocess.run(  # noqa: S603
        [sys.executable, "-m", "nova_voice"], env=env, capture_output=True, timeout=30
    )
    assert result.returncode == 2
