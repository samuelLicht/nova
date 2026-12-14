"""Micrófono y parlantes con sounddevice (PortAudio).

sounddevice se importa solo aquí y solo al usarlo: en un equipo sin audio el
resto del motor sigue funcionando.
"""

from __future__ import annotations

import queue
import re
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


# Windows muestra el mismo aparato por varias vías (MME, DirectSound, WASAPI, WDM-KS) y
# no todas aceptan cualquier formato. Se prueban en este orden: WASAPI convierte el formato
# por su cuenta, MME casi siempre abre y WDM-KS es la que más falla.
HOSTAPI_ORDER = ("Windows WASAPI", "MME", "Windows DirectSound")
MME_NAME_LIMIT = 31  # MME corta los nombres en 31 caracteres


def _plain(name: str) -> str:
    # WASAPI numera los aparatos repetidos («Micrófono (2- USB Audio Device)») y MME no.
    return re.sub(r"\(\d+- ", "(", name).strip()


def _same_device(listed: str, wanted: str) -> bool:
    listed, wanted = _plain(listed), _plain(wanted)
    if listed == wanted:
        return True
    shorter, longer = sorted((listed, wanted), key=len)
    return len(shorter) >= MME_NAME_LIMIT and longer.startswith(shorter)


def _api_rank(sd, device: dict) -> int:  # noqa: ANN001
    try:
        api = sd.query_hostapis(device["hostapi"])["name"]
    except Exception:  # noqa: BLE001
        return len(HOSTAPI_ORDER) + 1
    return HOSTAPI_ORDER.index(api) if api in HOSTAPI_ORDER else len(HOSTAPI_ORDER)


def _is_wasapi(sd, index: int | None) -> bool:  # noqa: ANN001
    if index is None:
        return False
    try:
        api = sd.query_hostapis(sd.query_devices(index)["hostapi"])["name"]
    except Exception:  # noqa: BLE001
        return False
    return api == "Windows WASAPI"


def _native_rate(sd, index: int | None, want_input: bool) -> int | None:  # noqa: ANN001
    try:
        info = sd.query_devices(index, "input" if want_input else "output")
        return int(info["default_samplerate"])
    except Exception:  # noqa: BLE001
        return None


def candidates(sd, name: str | None, want_input: bool) -> list[int]:  # noqa: ANN001
    """Índices del aparato con ese nombre, de la vía más confiable a la menos."""
    if not name:
        return []
    key = "max_input_channels" if want_input else "max_output_channels"
    found = [
        (index, device)
        for index, device in enumerate(sd.query_devices())
        if device[key] > 0 and _same_device(device["name"], name)
    ]
    found.sort(key=lambda pair: (_api_rank(sd, pair[1]), pair[0]))
    return [index for index, _ in found]


def list_devices() -> dict[str, list[str]]:
    import sounddevice as sd

    return device_names(sd)


def device_names(sd) -> dict[str, list[str]]:  # noqa: ANN001
    devices = sorted(enumerate(sd.query_devices()), key=lambda p: (_api_rank(sd, p[1]), p[0]))
    names: dict[str, list[str]] = {"inputs": [], "outputs": []}
    for _, device in devices:
        for key, field in (("inputs", "max_input_channels"), ("outputs", "max_output_channels")):
            if device[field] > 0 and not any(_same_device(n, device["name"]) for n in names[key]):
                names[key].append(device["name"])
    return names


def open_stream(sd, factory, name: str | None, want_input: bool, rate: int):  # noqa: ANN001, ANN201
    """Abre el aparato elegido probando cada vía y, si hace falta, su frecuencia propia.

    Si el aparato elegido no abre de ninguna forma, usa el predeterminado de Windows.
    Devuelve `(stream, frecuencia, aviso)`; el aviso es `None` si abrió el elegido.
    """
    chosen = candidates(sd, name, want_input)
    errors: list[str] = []
    for index in [*chosen, None]:
        rates = [rate]
        native = _native_rate(sd, index, want_input)
        if native and native != rate:
            rates.append(native)
        for r in rates:
            extra = None
            if _is_wasapi(sd, index):
                try:
                    extra = sd.WasapiSettings(auto_convert=True)
                except Exception:  # noqa: BLE001
                    extra = None
            try:
                stream = factory(device=index, samplerate=r, extra_settings=extra)
            except Exception as exc:  # noqa: BLE001
                errors.append(str(exc))
                continue
            note = None
            if name and index is None:
                kind = "el micrófono" if want_input else "la salida"
                note = f"No pude abrir «{name}», así que uso {kind} predeterminado de Windows."
            return stream, r, note
    kind = "el micrófono" if want_input else "la salida de audio"
    detail = errors[-1] if errors else "no hay aparatos"
    raise RuntimeError(f"No pude abrir {kind}: {detail}")


class Resampler:
    """Cambia la frecuencia de un audio que llega por pedazos (interpolación lineal)."""

    def __init__(self, source: int, target: int) -> None:
        self.step = source / target
        self.pos = 0.0
        self.rest = np.empty(0, dtype=np.float32)

    def __call__(self, chunk: np.ndarray) -> np.ndarray:
        buf = np.concatenate([self.rest, chunk.astype(np.float32)])
        if len(buf) < 2:
            self.rest = buf
            return np.empty(0, dtype=np.float32)
        count = max(0, int(np.ceil((len(buf) - 1 - self.pos) / self.step)))
        where = self.pos + self.step * np.arange(count)
        out = np.interp(where, np.arange(len(buf)), buf).astype(np.float32)
        nxt = self.pos + self.step * count
        keep = min(int(nxt), len(buf) - 1)
        self.rest = buf[keep:]
        self.pos = nxt - keep
        return out


def resample(samples: np.ndarray, source: int, target: int) -> np.ndarray:
    if source == target or len(samples) == 0:
        return samples
    n = max(1, int(round(len(samples) * target / source)))
    where = np.linspace(0, len(samples) - 1, n)
    return np.interp(where, np.arange(len(samples)), samples).astype(np.float32)


class SoundDeviceMic:
    def __init__(self, device: str | None = None) -> None:
        self.device = device
        self.frames: queue.Queue[np.ndarray] = queue.Queue(maxsize=600)
        self.stream = None
        self.note: str | None = None
        self._resampler: Resampler | None = None
        self._pending = np.empty(0, dtype=np.float32)

    def _callback(self, indata, _frames, _time, _status) -> None:  # noqa: ANN001
        audio = indata[:, 0]
        if self._resampler is not None:
            audio = self._resampler(audio)
        self._pending = np.concatenate([self._pending, audio.astype(np.float32)])
        while len(self._pending) >= FRAME:
            frame, self._pending = self._pending[:FRAME].copy(), self._pending[FRAME:]
            try:
                self.frames.put_nowait(frame)
            except queue.Full:
                pass  # si el motor se atrasa, se pierde audio viejo y no memoria

    def start(self) -> None:
        import sounddevice as sd

        self._pending = np.empty(0, dtype=np.float32)

        def factory(device, samplerate, extra_settings):  # noqa: ANN001, ANN202
            return sd.InputStream(
                samplerate=samplerate,
                channels=1,
                dtype="float32",
                blocksize=FRAME if samplerate == SAMPLE_RATE else 0,
                device=device,
                callback=self._callback,
                extra_settings=extra_settings,
            )

        self.stream, rate, self.note = open_stream(sd, factory, self.device, True, SAMPLE_RATE)
        self._resampler = None if rate == SAMPLE_RATE else Resampler(rate, SAMPLE_RATE)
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
        state = {"samples": samples, "position": 0}

        def callback(outdata, frames, _time, _status) -> None:  # noqa: ANN001
            data, position = state["samples"], state["position"]
            chunk = data[position : position + frames]
            outdata[: len(chunk), 0] = chunk
            outdata[len(chunk) :, 0] = 0
            state["position"] = position + frames
            if state["position"] >= len(data):
                raise sd.CallbackStop

        def factory(device, samplerate, extra_settings):  # noqa: ANN001, ANN202
            return sd.OutputStream(
                samplerate=samplerate,
                channels=1,
                dtype="float32",
                device=device,
                callback=callback,
                finished_callback=done.set,
                extra_settings=extra_settings,
            )

        stream, stream_rate, _note = open_stream(sd, factory, self.device, False, rate)
        state["samples"] = resample(samples, rate, stream_rate)
        with stream:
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
