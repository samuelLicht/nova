"""Voz a texto con faster-whisper.

Intenta la GPU (CUDA) y, si no hay o faltan sus bibliotecas, sigue en la CPU.
La prueba se hace transcribiendo un segundo de silencio al cargar, porque
CTranslate2 solo descubre que le faltan las DLL de CUDA en la primera pasada.
"""

from __future__ import annotations

import logging
import os
import sys
from pathlib import Path

import numpy as np

log = logging.getLogger("nova_voice")

# Ayuda a Whisper a escribir bien el nombre.
PROMPT = "Nova."


def _add_cuda_dll_dirs() -> None:
    """En Windows, las DLL de CUDA instaladas con pip viven en site-packages/nvidia/*/bin."""
    if sys.platform != "win32":
        return
    import site

    for base in site.getsitepackages():
        nvidia = Path(base) / "nvidia"
        if not nvidia.is_dir():
            continue
        for bin_dir in nvidia.glob("*/bin"):
            os.add_dll_directory(str(bin_dir))
            os.environ["PATH"] = f"{bin_dir}{os.pathsep}{os.environ.get('PATH', '')}"


class Transcriber:
    def __init__(self, model_dir: Path, prefer_gpu: bool = True, cpu_threads: int = 4) -> None:
        self.model_dir = model_dir
        self.prefer_gpu = prefer_gpu
        self.cpu_threads = cpu_threads
        self.model = None
        self.device = "sin cargar"

    def load(self) -> str:
        if self.model is not None:
            return self.device
        from faster_whisper import WhisperModel

        if self.prefer_gpu:
            _add_cuda_dll_dirs()
            try:
                model = WhisperModel(
                    str(self.model_dir), device="cuda", compute_type="int8_float16"
                )
                self._warm(model)
                self.model, self.device = model, "gpu"
                return self.device
            except Exception as exc:  # noqa: BLE001 - cualquier fallo de CUDA nos manda a la CPU
                log.warning("Whisper no pudo usar la GPU (%s); uso la CPU", exc)
        model = WhisperModel(
            str(self.model_dir), device="cpu", compute_type="int8", cpu_threads=self.cpu_threads
        )
        self._warm(model)
        self.model, self.device = model, "cpu"
        return self.device

    @staticmethod
    def _warm(model: object) -> None:
        segments, _ = model.transcribe(np.zeros(16_000, dtype=np.float32), language="es")  # type: ignore[attr-defined]
        list(segments)

    def transcribe(self, audio: np.ndarray, beam_size: int = 5, prompt: str = PROMPT) -> str:
        self.load()
        assert self.model is not None
        segments, _ = self.model.transcribe(
            audio.astype(np.float32),
            language="es",
            beam_size=beam_size,
            initial_prompt=prompt or None,
            condition_on_previous_text=False,
            vad_filter=False,
        )
        return " ".join(s.text.strip() for s in segments).strip()

    def unload(self) -> None:
        self.model = None
        self.device = "sin cargar"
