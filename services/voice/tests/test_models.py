import hashlib
import http.server
import threading
from pathlib import Path

import pytest

from nova_voice import models
from nova_voice.models import ModelStore, RemoteFile


def test_status_counts_what_is_missing(tmp_path: Path) -> None:
    store = ModelStore(tmp_path)
    status = store.status(["base", "large-v3-turbo"])
    assert status["ready"] is False
    assert status["whisper"] == {"base": False, "large-v3-turbo": False}
    assert status["missing_mb"] > 1900

    base = store.whisper_dir("base")
    base.mkdir(parents=True)
    (base / "model.bin").write_bytes(b"x")
    (base / "config.json").write_text("{}")
    assert store.has_whisper("base")
    assert not store.has_whisper("large-v3-turbo")


def test_default_dir_can_be_overridden(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("NOVA_MODELS_DIR", str(tmp_path))
    assert models.default_dir() == tmp_path


@pytest.fixture
def server(tmp_path: Path):  # noqa: ANN201
    root = tmp_path / "remoto"
    root.mkdir()

    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs) -> None:  # noqa: ANN002, ANN003
            super().__init__(*args, directory=str(root), **kwargs)

        def log_message(self, *args) -> None:  # noqa: ANN002
            pass

    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    yield root, f"http://127.0.0.1:{httpd.server_address[1]}/"
    httpd.shutdown()


def test_download_checks_size_and_hash(
    server: tuple[Path, str], tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, url = server
    good, bad = b"modelo" * 1000, b"voces" * 10
    (root / "m.onnx").write_bytes(good)
    (root / "v.bin").write_bytes(bad)
    files = (
        RemoteFile("m.onnx", hashlib.sha256(good).hexdigest(), len(good)),
        RemoteFile("v.bin", "0" * 64, len(bad)),
    )
    monkeypatch.setattr(models, "KOKORO_FILES", files)
    monkeypatch.setattr(models, "KOKORO_BASE", url)
    store = ModelStore(tmp_path / "modelos")
    seen: list[tuple[str, int, int]] = []

    with pytest.raises(RuntimeError, match="dañado"):
        store.download_kokoro(lambda *a: seen.append(a))

    model, voices = store.kokoro_paths()
    assert model.read_bytes() == good
    assert not voices.exists()
    assert not voices.with_suffix(".bin.part").exists()
    assert seen[-1][0] == "v.bin"
    assert ("m.onnx", len(good), len(good)) in seen
