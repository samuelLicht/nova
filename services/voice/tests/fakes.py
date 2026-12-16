"""Piezas falsas del motor de voz: micrófono, modelos y parlante."""

from __future__ import annotations

import threading
import time
from pathlib import Path

import numpy as np

from nova_voice.models import ModelStore
from nova_voice.vad import FRAME


def utterance(level: float, seconds: float) -> list[np.ndarray]:
    """Cuadros con un nivel fijo: el nivel identifica la frase en los STT falsos."""
    return [np.full(FRAME, level, dtype=np.float32) for _ in range(int(seconds * 16000 / FRAME))]


def silence(seconds: float) -> list[np.ndarray]:
    return utterance(0.0, seconds)


class FakeMic:
    def __init__(self, frames: list[np.ndarray]) -> None:
        self.frames = list(frames)
        self.started = False
        self.stopped = False

    def start(self) -> None:
        self.started = True

    def read(self, timeout: float) -> np.ndarray | None:
        if self.frames:
            return self.frames.pop(0)
        time.sleep(min(timeout, 0.01))
        return None

    def stop(self) -> None:
        self.stopped = True


class FakeStt:
    def __init__(self, texts: dict[float, str], device: str = "gpu") -> None:
        self.texts = texts
        self.device = device
        self.calls: list[float] = []
        self.prompts: list[str] = []

    def load(self) -> str:
        return self.device

    def transcribe(self, audio: np.ndarray, beam_size: int = 5, prompt: str = "Nova.") -> str:
        self.prompts.append(prompt)
        level = round(float(audio.max()), 2)
        self.calls.append(level)
        return self.texts.get(level, "")


class FakeOutput:
    def __init__(self, hold: float = 0.0) -> None:
        self.hold = hold
        self.played: list[int] = []

    def play(self, samples: np.ndarray, rate: int, stop: threading.Event) -> bool:
        self.played.append(len(samples))
        end = time.monotonic() + self.hold
        while time.monotonic() < end:
            if stop.wait(0.01):
                return False
        return True


class FakeSpeaker:
    def __init__(self) -> None:
        self.texts: list[tuple[str, str]] = []

    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray:
        self.texts.append((text, voice))
        return np.zeros(2400, dtype=np.float32)


class FakeSpotter:
    """Oye la frase solo en los niveles de `hits`."""

    def __init__(self, hits: set[float]) -> None:
        self.hits = hits
        self.calls: list[float] = []
        self.phrases: list[str] = []

    def hears(self, audio: np.ndarray) -> bool:
        level = round(float(audio.max()), 2)
        self.calls.append(level)
        return level in self.hits


class ReadyStore(ModelStore):
    def __init__(self, root: Path, ready: bool = True) -> None:
        super().__init__(root)
        self.ready = ready

    def has_kokoro(self) -> bool:
        return self.ready

    def has_whisper(self, name: str) -> bool:
        return self.ready

    def has_vosk(self) -> bool:
        return self.ready


class FakeComponents:
    def __init__(
        self,
        root: Path,
        frames: list[np.ndarray] | None = None,
        wake: dict[float, str] | None = None,
        stt: dict[float, str] | None = None,
        ready: bool = True,
        hold: float = 0.0,
        spotter: FakeSpotter | None = None,
    ) -> None:
        self.store = ReadyStore(root, ready)
        self.spot = spotter
        self.mic = FakeMic(frames or [])
        self.wake = FakeStt(wake or {}, device="cpu")
        self.stt = FakeStt(stt or {})
        self.out = FakeOutput(hold)
        self.tts = FakeSpeaker()

    def microphone(self, device: str | None) -> FakeMic:
        return self.mic

    def output(self, device: str | None) -> FakeOutput:
        return self.out

    def vad(self):  # noqa: ANN201
        return lambda frame: 0.9 if float(np.abs(frame).max()) > 0.05 else 0.0

    def transcriber(self, model: str, prefer_gpu: bool) -> FakeStt:
        return self.stt if prefer_gpu else self.wake

    def speaker(self, engine: str = "kokoro") -> FakeSpeaker:
        self.engine = engine
        return self.tts

    def spotter(self, phrases: list[str]) -> FakeSpotter | None:
        if self.spot is not None:
            self.spot.phrases = phrases
        return self.spot

    def devices(self) -> dict[str, list[str]]:
        return {"inputs": ["Micrófono de los audífonos"], "outputs": ["Audífonos"]}


class Recorder:
    def __init__(self) -> None:
        self.events: list[dict] = []
        self.lock = threading.Lock()

    def __call__(self, event: dict) -> None:
        with self.lock:
            self.events.append(event)

    def of(self, kind: str) -> list[dict]:
        with self.lock:
            return [e for e in self.events if e["type"] == kind]

    def wait_for(self, kind: str, count: int = 1, timeout: float = 5.0) -> list[dict]:
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            found = self.of(kind)
            if len(found) >= count:
                return found
            time.sleep(0.01)
        raise AssertionError(f"no llegó {kind}; llegaron {[e['type'] for e in self.events]}")
