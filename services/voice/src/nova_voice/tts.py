"""Texto a voz con Kokoro-82M (ONNX, en la CPU).

La respuesta del chat viene en Markdown; antes de leerla en voz alta se quita
el formato y se parte en frases, así NOVA empieza a hablar mientras prepara
la siguiente.
"""

from __future__ import annotations

import re
import threading
from pathlib import Path

import numpy as np

VOICES = ("ef_dora", "em_alex", "em_santa")
SAMPLE_RATE = 24_000
MAX_CHUNK = 280

_CODE_BLOCK = re.compile(r"```.*?(```|$)", re.DOTALL)
_INLINE = re.compile(r"[*_`#>|~]+")
_LINK = re.compile(r"\[([^\]]+)\]\([^)]*\)")
_URL = re.compile(r"https?://\S+")
_BULLET = re.compile(r"^\s*(?:[-+•]|\d+[.)])\s+", re.MULTILINE)
_SENTENCE = re.compile(r"(?<=[.!?…:;])\s+")


def speakable(text: str) -> list[str]:
    """Texto listo para leer en voz alta, en trozos cortos."""
    text = _CODE_BLOCK.sub(" ", text)
    text = _LINK.sub(r"\1", text)
    text = _URL.sub("el enlace", text)
    text = _BULLET.sub("", text)
    text = _INLINE.sub("", text)
    chunks: list[str] = []
    for line in text.splitlines():
        line = " ".join(line.split())
        if not line:
            continue
        if line[-1] not in ".!?…:;,":
            line += "."
        for sentence in _SENTENCE.split(line):
            chunks.extend(_split_long(sentence.strip()))
    return [c for c in chunks if any(ch.isalnum() for ch in c)]


def _split_long(sentence: str) -> list[str]:
    if len(sentence) <= MAX_CHUNK:
        return [sentence]
    parts: list[str] = []
    current = ""
    for word in sentence.split(" "):
        if current and len(current) + 1 + len(word) > MAX_CHUNK:
            parts.append(current)
            current = word
        else:
            current = f"{current} {word}".strip()
    if current:
        parts.append(current)
    return parts


class Speaker:
    def __init__(self, model_path: Path, voices_path: Path) -> None:
        self.model_path = model_path
        self.voices_path = voices_path
        self.kokoro = None
        self._load_lock = threading.Lock()

    def load(self) -> None:
        with self._load_lock:
            if self.kokoro is None:
                from kokoro_onnx import Kokoro

                self.kokoro = Kokoro(str(self.model_path), str(self.voices_path))

    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray:
        if voice not in VOICES:
            raise ValueError(f"voz desconocida: {voice}")
        self.load()
        assert self.kokoro is not None
        samples, rate = self.kokoro.create(text, voice=voice, speed=speed, lang="es")
        if rate != SAMPLE_RATE:
            raise RuntimeError(f"Kokoro devolvió {rate} Hz")
        return np.asarray(samples, dtype=np.float32)


def chime(rate: int = SAMPLE_RATE) -> np.ndarray:
    """Dos notas suaves que avisan que NOVA te está escuchando."""
    notes = []
    for freq, dur in ((880.0, 0.07), (1318.5, 0.1)):
        t = np.arange(int(rate * dur)) / rate
        envelope = np.sin(np.pi * t / dur) ** 2
        notes.append(0.18 * envelope * np.sin(2 * np.pi * freq * t))
    return np.concatenate(notes).astype(np.float32)
