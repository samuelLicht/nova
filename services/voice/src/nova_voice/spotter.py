"""Detector propio de la frase de activación.

Vosk (Apache 2.0) con el modelo pequeño en español escucha cada trozo de voz
con una gramática que solo tiene las palabras de tus frases y «[unk]» (todo
lo demás). Es rápido y corre en el procesador: deja pasar a Whisper solo lo
que suena a tu frase, y Whisper confirma. Si Vosk o su modelo faltan, NOVA
sigue con Whisper solo, como antes.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Protocol

import numpy as np

from .vad import SAMPLE_RATE
from .wake import normalize


class KeywordSpotter(Protocol):
    def hears(self, audio: np.ndarray) -> bool: ...


def phrase_words(phrases: list[str]) -> list[str]:
    """Las palabras de las frases, en minúsculas, con y sin tildes."""
    words: list[str] = []
    for phrase in phrases:
        for word in phrase.lower().replace(",", " ").split():
            for form in (word, normalize(word)):
                if form not in words:
                    words.append(form)
    return words


def heard_phrase(text: str, phrases: list[str]) -> bool:
    """¿Lo que oyó Vosk trae alguna palabra de las frases?

    Vosk solo puede oír esas palabras o «[unk]», y Whisper confirma después,
    así que basta una: un filtro que deja pasar de más es mejor que uno que
    se coma tu frase.
    """
    heard = {normalize(w) for w in text.split() if w != "[unk]"}
    wanted = {normalize(w) for w in phrase_words(phrases)}
    return bool(heard & wanted)


# Lecturas que Vosk devuelve de cada trozo. Basta que una traiga la frase: con
# una sola, una voz baja o rápida se volvía «[unk]» y NOVA no despertaba.
ALTERNATIVES = 5


def heard_texts(result: dict) -> list[str]:
    """Los textos de un resultado de Vosk, con o sin lecturas alternativas."""
    if "alternatives" in result:
        return [str(a.get("text", "")) for a in result["alternatives"]]
    return [str(result.get("text", ""))]


def pcm16(audio: np.ndarray) -> bytes:
    """Audio de -1 a 1 en el formato que espera Vosk."""
    return (np.clip(audio, -1.0, 1.0) * 32767).astype("<i2").tobytes()


class VoskSpotter:
    def __init__(self, model_dir: Path, phrases: list[str]) -> None:
        from vosk import Model, SetLogLevel

        SetLogLevel(-1)
        self.model = Model(str(model_dir))
        known = [w for w in phrase_words(phrases) if self.model.find_word(w) >= 0]
        if not known:
            raise RuntimeError("el modelo de Vosk no conoce ninguna palabra de tus frases")
        self.phrases = phrases
        self.grammar = json.dumps([*known, "[unk]"], ensure_ascii=False)

    def hears(self, audio: np.ndarray) -> bool:
        from vosk import KaldiRecognizer

        recognizer = KaldiRecognizer(self.model, SAMPLE_RATE, self.grammar)
        recognizer.SetMaxAlternatives(ALTERNATIVES)
        recognizer.AcceptWaveform(pcm16(audio))
        result = json.loads(recognizer.FinalResult())
        return any(heard_phrase(text, self.phrases) for text in heard_texts(result))
