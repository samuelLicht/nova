"""Modelos de voz: dónde viven, si ya están y cómo bajarlos.

Todos son gratis y de licencia abierta:
- Whisper (MIT) en formato CTranslate2, desde Hugging Face.
- Kokoro-82M (Apache 2.0) en ONNX, desde las versiones publicadas de kokoro-onnx.
"""

from __future__ import annotations

import hashlib
import os
import sys
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

KOKORO_BASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/"


@dataclass(frozen=True)
class RemoteFile:
    name: str
    sha256: str
    size: int


KOKORO_FILES = (
    RemoteFile(
        "kokoro-v1.0.onnx",
        "7d5df8ecf7d4b1878015a32686053fd0eebe2bc377234608764cc0ef3636a6c5",
        325_532_387,
    ),
    RemoteFile(
        "voices-v1.0.bin",
        "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
        28_214_398,
    ),
)

# Tamaño aproximado de cada modelo de Whisper, para avisar antes de bajarlo.
WHISPER_SIZES_MB = {"tiny": 75, "base": 145, "small": 485, "large-v3-turbo": 1620}

ProgressFn = Callable[[str, int, int], None]


def default_dir() -> Path:
    if env := os.environ.get("NOVA_MODELS_DIR"):
        return Path(env)
    if sys.platform == "win32":
        base = Path(os.environ.get("LOCALAPPDATA", Path.home() / "AppData" / "Local"))
        return base / "NOVA" / "modelos"
    return (
        Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share")) / "nova" / "modelos"
    )


class ModelStore:
    def __init__(self, root: Path | None = None) -> None:
        self.root = root or default_dir()

    def kokoro_dir(self) -> Path:
        return self.root / "kokoro"

    def kokoro_paths(self) -> tuple[Path, Path]:
        d = self.kokoro_dir()
        return d / KOKORO_FILES[0].name, d / KOKORO_FILES[1].name

    def whisper_dir(self, name: str) -> Path:
        return self.root / "whisper" / name

    def has_kokoro(self) -> bool:
        return all(
            p.is_file() and p.stat().st_size == f.size
            for p, f in zip(self.kokoro_paths(), KOKORO_FILES, strict=True)
        )

    def has_whisper(self, name: str) -> bool:
        d = self.whisper_dir(name)
        return (d / "model.bin").is_file() and (d / "config.json").is_file()

    def status(self, whisper_models: list[str]) -> dict[str, object]:
        missing_mb = 0
        whisper = {}
        for name in whisper_models:
            ready = self.has_whisper(name)
            whisper[name] = ready
            if not ready:
                missing_mb += WHISPER_SIZES_MB.get(name, 500)
        kokoro = self.has_kokoro()
        if not kokoro:
            missing_mb += sum(f.size for f in KOKORO_FILES) // 1_000_000
        return {
            "dir": str(self.root),
            "kokoro": kokoro,
            "whisper": whisper,
            "ready": kokoro and all(whisper.values()),
            "missing_mb": missing_mb,
        }

    def download_kokoro(self, progress: ProgressFn | None = None) -> None:
        target = self.kokoro_dir()
        target.mkdir(parents=True, exist_ok=True)
        for f, path in zip(KOKORO_FILES, self.kokoro_paths(), strict=True):
            if path.is_file() and path.stat().st_size == f.size:
                continue
            _download(KOKORO_BASE + f.name, path, f, progress)

    def download_whisper(self, name: str, progress: ProgressFn | None = None) -> None:
        if self.has_whisper(name):
            return
        from faster_whisper import download_model

        if progress:
            progress(f"whisper-{name}", 0, WHISPER_SIZES_MB.get(name, 0) * 1_000_000)
        download_model(name, output_dir=str(self.whisper_dir(name)))
        if not self.has_whisper(name):
            raise RuntimeError(f"el modelo {name} no quedó completo")
        if progress:
            size = WHISPER_SIZES_MB.get(name, 0) * 1_000_000
            progress(f"whisper-{name}", size, size)


def _download(url: str, path: Path, expected: RemoteFile, progress: ProgressFn | None) -> None:
    partial = path.with_suffix(path.suffix + ".part")
    digest = hashlib.sha256()
    done = 0
    request = urllib.request.Request(url, headers={"User-Agent": "nova-voice"})  # noqa: S310
    with urllib.request.urlopen(request, timeout=60) as response, partial.open("wb") as out:  # noqa: S310
        while chunk := response.read(1 << 20):
            out.write(chunk)
            digest.update(chunk)
            done += len(chunk)
            if progress:
                progress(expected.name, done, expected.size)
    if digest.hexdigest() != expected.sha256:
        partial.unlink(missing_ok=True)
        raise RuntimeError(f"{expected.name} llegó dañado; vuelve a intentarlo")
    partial.replace(path)
