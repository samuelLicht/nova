"""Micrófono y parlantes con sounddevice (PortAudio).

sounddevice se importa solo aquí y solo al usarlo: en un equipo sin audio el
resto del motor sigue funcionando.
"""

from __future__ import annotations

import queue
import threading
from typing import Protocol

import numpy as np

from .vad import FRAME, SAMPLE_RATE


class Microphone(Protocol):
    def start(self) -> None: ...
    def read(self, timeout: float) -> np.ndarray | None: ...
    def stop(self) -> None: ...


class Output(Protocol):
    def play(self, samples: np.ndarray, rate: int, stop: threading.Event) -> bool: ...


def _device_index(name: str | None, want_input: bool) -> int | None:
    if not name:
        return None
    import sounddevice as sd

    for index, device in enumerate(sd.query_devices()):
        channels = device["max_input_channels" if want_input else "max_output_channels"]
        if channels > 0 and device["name"] == name:
            return index
    return None


def list_devices() -> dict[str, list[str]]:
    import sounddevice as sd

    inputs: list[str] = []
    outputs: list[str] = []
    for device in sd.query_devices():
        if device["max_input_channels"] > 0 and device["name"] not in inputs:
            inputs.append(device["name"])
        if device["max_output_channels"] > 0 and device["name"] not in outputs:
            outputs.append(device["name"])
    return {"inputs": inputs, "outputs": outputs}


class SoundDeviceMic:
    def __init__(self, device: str | None = None) -> None:
        self.device = device
        self.frames: queue.Queue[np.ndarray] = queue.Queue(maxsize=600)
        self.stream = None

    def _callback(self, indata, _frames, _time, _status) -> None:  # noqa: ANN001
        try:
            self.frames.put_nowait(indata[:, 0].copy())
        except queue.Full:
            pass  # si el motor se atrasa, se pierde audio viejo y no memoria

    def start(self) -> None:
        import sounddevice as sd

        self.stream = sd.InputStream(
            samplerate=SAMPLE_RATE,
            channels=1,
            dtype="float32",
            blocksize=FRAME,
            device=_device_index(self.device, want_input=True),
            callback=self._callback,
        )
        self.stream.start()

    def read(self, timeout: float) -> np.ndarray | None:
        try:
            return self.frames.get(timeout=timeout)
        except queue.Empty:
            return None

    def stop(self) -> None:
        if self.stream is not None:
            self.stream.stop()
            self.stream.close()
            self.stream = None
        while not self.frames.empty():
            self.frames.get_nowait()


class SoundDeviceOutput:
    def __init__(self, device: str | None = None) -> None:
        self.device = device

    def play(self, samples: np.ndarray, rate: int, stop: threading.Event) -> bool:
        """Reproduce y espera. Devuelve `False` si se detuvo antes de terminar."""
        import sounddevice as sd

        done = threading.Event()
        position = 0

        def callback(outdata, frames, _time, _status) -> None:  # noqa: ANN001
            nonlocal position
            chunk = samples[position : position + frames]
            outdata[: len(chunk), 0] = chunk
            outdata[len(chunk) :, 0] = 0
            position += frames
            if position >= len(samples):
                raise sd.CallbackStop

        with sd.OutputStream(
            samplerate=rate,
            channels=1,
            dtype="float32",
            device=_device_index(self.device, want_input=False),
            callback=callback,
            finished_callback=done.set,
        ):
            while not done.wait(0.05):
                if stop.is_set():
                    return False
        return True


# ---------- audio de prueba, para equipos sin micrófono ni parlantes ----------


def read_wav(path: str) -> np.ndarray:
    """Lee un WAV PCM de 16 bits y lo deja mono a 16 kHz."""
    import wave

    with wave.open(path, "rb") as f:
        if f.getsampwidth() != 2:
            raise ValueError(f"{path}: el WAV debe ser PCM de 16 bits")
        rate, channels = f.getframerate(), f.getnchannels()
        raw = np.frombuffer(f.readframes(f.getnframes()), dtype="<i2")
    audio = raw.reshape(-1, channels).mean(axis=1).astype(np.float32) / 32768
    if rate != SAMPLE_RATE:
        n = int(len(audio) * SAMPLE_RATE / rate)
        audio = np.interp(np.linspace(0, len(audio) - 1, n), np.arange(len(audio)), audio)
    return audio.astype(np.float32)


class FileMic:
    """Reproduce un WAV como si fuera el micrófono, al ritmo real, y luego silencio.

    Se usa con la variable NOVA_FAKE_MIC para probar sin micrófono.
    """

    def __init__(self, path: str) -> None:
        audio = read_wav(path)
        self.frames = [audio[i : i + FRAME] for i in range(0, len(audio) - FRAME + 1, FRAME)]
        self.index = 0
        self.started = 0.0
        self.noise = np.random.default_rng(0)

    def start(self) -> None:
        import time

        self.started = time.monotonic()

    def read(self, timeout: float) -> np.ndarray | None:
        import time

        due = self.started + self.index * FRAME / SAMPLE_RATE
        wait = due - time.monotonic()
        if wait > timeout:
            time.sleep(timeout)
            return None
        if wait > 0:
            time.sleep(wait)
        frame = (
            self.frames[self.index]
            if self.index < len(self.frames)
            else self.noise.normal(0, 0.003, FRAME).astype(np.float32)
        )
        self.index += 1
        return frame

    def stop(self) -> None:
        pass


class FileOutput:
    """Guarda lo último que NOVA dijo en un WAV, tardando lo mismo que al sonar.

    Se usa con la variable NOVA_FAKE_SPEAKER para probar sin parlantes.
    """

    def __init__(self, path: str) -> None:
        self.path = path

    def play(self, samples: np.ndarray, rate: int, stop: threading.Event) -> bool:
        import wave

        pcm = (np.clip(samples, -1, 1) * 32767).astype("<i2")
        with wave.open(self.path, "wb") as f:
            f.setnchannels(1)
            f.setsampwidth(2)
            f.setframerate(rate)
            f.writeframes(pcm.tobytes())
        return not stop.wait(len(samples) / rate)
