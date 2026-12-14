"""Detección de voz (Silero VAD) y corte del audio en frases.

`StreamingVad` usa el modelo Silero que trae faster-whisper y guarda su estado
entre cuadros, así cada cuadro de 32 ms cuesta muy poco. `Segmenter` no sabe
nada de modelos: recibe cuadros con su probabilidad de voz y devuelve una
frase completa cuando la persona se calla.
"""

from __future__ import annotations

from collections import deque
from dataclasses import dataclass
from pathlib import Path

import numpy as np

SAMPLE_RATE = 16_000
FRAME = 512  # 32 ms a 16 kHz
FRAME_MS = FRAME * 1000 // SAMPLE_RATE
_CONTEXT = 64


def silero_path() -> Path:
    import faster_whisper

    return Path(faster_whisper.__file__).parent / "assets" / "silero_vad_v6.onnx"


class StreamingVad:
    def __init__(self, model_path: Path | None = None) -> None:
        import onnxruntime

        options = onnxruntime.SessionOptions()
        options.inter_op_num_threads = 1
        options.intra_op_num_threads = 1
        options.log_severity_level = 4
        self.session = onnxruntime.InferenceSession(
            str(model_path or silero_path()),
            providers=["CPUExecutionProvider"],
            sess_options=options,
        )
        self.reset()

    def reset(self) -> None:
        self.h = np.zeros((1, 1, 128), dtype=np.float32)
        self.c = np.zeros((1, 1, 128), dtype=np.float32)
        self.context = np.zeros(_CONTEXT, dtype=np.float32)

    def __call__(self, frame: np.ndarray) -> float:
        if frame.shape != (FRAME,):
            raise ValueError(f"el cuadro debe tener {FRAME} muestras")
        batch = np.concatenate([self.context, frame.astype(np.float32)])[None, :]
        prob, self.h, self.c = self.session.run(None, {"input": batch, "h": self.h, "c": self.c})
        self.context = frame[-_CONTEXT:].astype(np.float32)
        return float(np.asarray(prob).reshape(-1)[0])


@dataclass
class SegmenterConfig:
    threshold: float = 0.5
    # Por debajo de este valor un cuadro cuenta como silencio.
    release: float = 0.35
    # Una frase más corta que esto se descarta (un golpe, una tos).
    min_speech_ms: int = 250
    # Silencio que cierra la frase.
    end_silence_ms: int = 600
    # Audio que se guarda antes de que empiece la voz, para no cortar la primera sílaba.
    pre_roll_ms: int = 300
    max_ms: int = 15_000


class Segmenter:
    def __init__(self, config: SegmenterConfig | None = None) -> None:
        self.config = config or SegmenterConfig()
        self._pre: deque[np.ndarray] = deque(maxlen=max(1, self.config.pre_roll_ms // FRAME_MS))
        self._frames: list[np.ndarray] = []
        self._voiced = 0
        self._silence = 0
        self.in_speech = False

    def reset(self) -> None:
        self._pre.clear()
        self._frames = []
        self._voiced = 0
        self._silence = 0
        self.in_speech = False

    def push(self, frame: np.ndarray, prob: float) -> np.ndarray | None:
        """Agrega un cuadro. Devuelve la frase cuando termina, si no `None`."""
        cfg = self.config
        if not self.in_speech:
            if prob >= cfg.threshold:
                self.in_speech = True
                self._frames = [*self._pre, frame]
                self._voiced = 1
                self._silence = 0
                self._pre.clear()
            else:
                self._pre.append(frame)
            return None

        self._frames.append(frame)
        if prob >= cfg.threshold:
            self._voiced += 1
            self._silence = 0
        elif prob < cfg.release:
            self._silence += 1

        too_long = len(self._frames) * FRAME_MS >= cfg.max_ms
        if self._silence * FRAME_MS >= cfg.end_silence_ms or too_long:
            frames, voiced = self._frames, self._voiced
            self.reset()
            if voiced * FRAME_MS < cfg.min_speech_ms:
                return None
            return np.concatenate(frames)
        return None

    def flush(self) -> np.ndarray | None:
        """Entrega lo que haya en curso (por ejemplo, al soltar el atajo)."""
        if not self.in_speech:
            self.reset()
            return None
        frames, voiced = self._frames, self._voiced
        self.reset()
        if voiced * FRAME_MS < self.config.min_speech_ms:
            return None
        return np.concatenate(frames)
