"""Voz natural: Chatterbox en español latino (licencia MIT), con Kokoro de respaldo.

Chatterbox entona como una persona, pero necesita la GPU y unos 3 GB de memoria de
video. Para no copiar la voz de nadie real, toma el timbre de una frase dicha por
Kokoro con la voz elegida (Dora, Alex o Santa).

Si algo falla (no hay CUDA, faltan los modelos o la GPU se queda sin memoria),
la frase sale con Kokoro y queda un aviso para la app.
"""

from __future__ import annotations

import importlib.util
import logging
import os
import threading
import wave
from pathlib import Path
from typing import Any, Protocol

import numpy as np

log = logging.getLogger("nova.voz")

SAMPLE_RATE = 24_000
# Una frase larga y variada para sacar el timbre (unos 8 segundos con Kokoro).
TIMBRE_TEXT = (
    "Hola, soy NOVA. Te ayudo con tu agenda, tus recordatorios y lo que necesites "
    "en el computador. ¿Empezamos con lo de hoy?"
)
LANGUAGE = "es"


class Synth(Protocol):
    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray: ...


def installed() -> bool:
    """¿Están instaladas las bibliotecas de la voz natural?"""
    return all(importlib.util.find_spec(m) is not None for m in ("torch", "chatterbox"))


def unavailable_reason(files_ready: bool) -> str | None:
    if not installed():
        return (
            "La voz natural no está instalada; uso la voz ligera. "
            "Mira «Voz natural» en docs/INSTALLATION.md."
        )
    if not files_ready:
        return "Faltan los modelos de la voz natural; descárgalos en Configuración → Voz."
    import torch

    if not torch.cuda.is_available():
        return (
            "La voz natural necesita la GPU con CUDA y no la encontré; uso la voz ligera. "
            "Revisa que PyTorch se haya instalado con CUDA."
        )
    return None


def _write_wav(path: Path, samples: np.ndarray, rate: int) -> None:
    pcm = (np.clip(samples, -1, 1) * 32767).astype("<i2")
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(rate)
        f.writeframes(pcm.tobytes())


def _skip_chinese_extras() -> None:
    """Evita que el tokenizador baje de internet un diccionario que solo sirve para chino.

    NOVA solo habla español, así que la carga queda local y no toca la red.
    """
    from chatterbox.models.tokenizers import tokenizer as cb_tokenizer

    converter = cb_tokenizer.ChineseCangjieConverter

    def _no_mapping(self: Any, model_dir: Any = None) -> None:  # noqa: ANN401, ARG001
        return None

    def _no_segmenter(self: Any) -> None:  # noqa: ANN401
        self.segmenter = None

    converter._load_cangjie_mapping = _no_mapping  # type: ignore[method-assign]  # noqa: SLF001
    converter._init_segmenter = _no_segmenter  # type: ignore[method-assign]  # noqa: SLF001


def load_chatterbox(model_dir: Path, device: str) -> Any:  # noqa: ANN401
    """Carga el modelo multilingüe con el ajuste fino de español latino."""
    import torch
    from chatterbox.models.s3gen import S3Gen
    from chatterbox.models.t3 import T3
    from chatterbox.models.t3.modules.t3_config import T3Config
    from chatterbox.models.tokenizers import MTLTokenizer
    from chatterbox.models.voice_encoder import VoiceEncoder
    from chatterbox.mtl_tts import ChatterboxMultilingualTTS, Conditionals
    from safetensors.torch import load_file

    where = None if device == "cuda" else torch.device("cpu")

    ve = VoiceEncoder()
    ve.load_state_dict(torch.load(model_dir / "ve.pt", map_location=where, weights_only=True))
    ve.to(device).eval()

    t3 = T3(T3Config.multilingual())
    state = load_file(model_dir / "t3_es_mx_latam.safetensors")
    if "model" in state:
        state = state["model"][0]
    t3.load_state_dict(state)
    t3.to(device).eval()

    s3gen = S3Gen()
    # Los filtros de mel no vienen en el archivo: S3Gen los calcula al crearse.
    s3gen.load_state_dict(
        torch.load(model_dir / "s3gen_v3.pt", map_location=where, weights_only=True),
        strict=False,
    )
    s3gen.to(device).eval()

    # Sin barras de progreso en el registro del motor.
    os.environ.setdefault("TQDM_DISABLE", "1")
    _skip_chinese_extras()
    tokenizer = MTLTokenizer(str(model_dir / "grapheme_mtl_merged_expanded_v1.json"))
    conds = Conditionals.load(model_dir / "conds.pt", map_location=where).to(device)
    return ChatterboxMultilingualTTS(t3, s3gen, ve, tokenizer, device, conds=conds)


class NaturalSpeaker:
    def __init__(self, model_dir: Path, fallback: Synth, files_ready: bool) -> None:
        self.model_dir = model_dir
        self.fallback = fallback
        self.files_ready = files_ready
        self.loader = load_chatterbox
        self.check = unavailable_reason
        self.model: Any = None
        self.timbres: dict[str, Any] = {}
        self.disabled: str | None = None
        self.notices: list[str] = []
        self._lock = threading.Lock()

    def take_notices(self) -> list[str]:
        with self._lock:
            notices, self.notices = self.notices, []
        return notices

    def _give_up(self, reason: str) -> None:
        with self._lock:
            if self.disabled is None:
                self.disabled = reason
                self.notices.append(reason)

    def load(self) -> None:
        if self.model is not None or self.disabled:
            return
        reason = self.check(self.files_ready)
        if reason:
            self._give_up(reason)
            return
        self.model = self.loader(self.model_dir, "cuda")

    def _timbre(self, voice: str) -> Any:  # noqa: ANN401
        if voice not in self.timbres:
            path = self.model_dir / f"timbre-{voice}.wav"
            if not path.is_file():
                _write_wav(path, self.fallback.synthesize(TIMBRE_TEXT, voice, 1.0), SAMPLE_RATE)
            self.model.prepare_conditionals(str(path))
            self.timbres[voice] = self.model.conds
        return self.timbres[voice]

    def close(self) -> None:
        """Suelta la memoria de la GPU (al cambiar a la voz ligera, por ejemplo)."""
        self.model = None
        self.timbres.clear()
        if importlib.util.find_spec("torch") is not None:
            import torch

            if torch.cuda.is_available():
                torch.cuda.empty_cache()

    def warm(self, voice: str) -> None:
        """Carga el modelo y el timbre antes de la primera frase."""
        try:
            self.load()
            if not self.disabled:
                self._timbre(voice)
        except Exception as exc:  # noqa: BLE001
            log.exception("no pude preparar la voz natural")
            self.model = None
            self._give_up(f"La voz natural no cargó ({exc}); uso la voz ligera.")

    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray:
        try:
            self.load()
            if self.disabled:
                return self.fallback.synthesize(text, voice, speed)
            self.model.conds = self._timbre(voice)
            wav = self.model.generate(text, language_id=LANGUAGE)
            samples = wav.squeeze(0).detach().cpu().numpy().astype(np.float32)
            if self.model.sr != SAMPLE_RATE:
                from .audio import resample

                samples = resample(samples, self.model.sr, SAMPLE_RATE)
            return samples
        except Exception as exc:  # noqa: BLE001
            log.exception("la voz natural falló; sigo con Kokoro")
            self.close()
            message = str(exc)
            if "out of memory" in message.lower():
                message = "la GPU se quedó sin memoria"
            self._give_up(f"La voz natural falló ({message}); uso la voz ligera.")
            return self.fallback.synthesize(text, voice, speed)
