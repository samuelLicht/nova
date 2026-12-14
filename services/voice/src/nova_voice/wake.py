"""Reconoce la frase de activación dentro de una transcripción.

La frase se detecta en el texto que da Whisper, no con un modelo aparte. Así
«Oye Nova, ¿qué hora es?» funciona de un solo tirón: lo que viene después de
la frase es la orden. Whisper escribe la misma palabra de varias formas
(«Hey», «Ey», «Oye», «Oie», «Noba»), por eso cada palabra acepta variantes.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass

# Variantes que Whisper escribe para cada palabra de las frases de fábrica.
VARIANTS: dict[str, frozenset[str]] = {
    "hey": frozenset({"hey", "hei", "hay", "ei", "ey", "eh", "he", "jey"}),
    "oye": frozenset({"oye", "oie", "olle", "oyé", "oyes", "oy"}),
    "nova": frozenset({"nova", "noba", "novah", "nowa", "nóva", "novas"}),
}

# Palabras pegadas que Whisper a veces junta.
JOINED: dict[str, tuple[str, ...]] = {
    "heynova": ("hey", "nova"),
    "eynova": ("hey", "nova"),
    "oyenova": ("oye", "nova"),
    # «Hey Nova» dicho rápido; el modelo pequeño lo escribe así.
    "inova": ("hey", "nova"),
    "innova": ("hey", "nova"),
    "ynova": ("hey", "nova"),
    "einova": ("hey", "nova"),
    "heinova": ("hey", "nova"),
    "jeinova": ("hey", "nova"),
}

# La frase tiene que estar al principio: dentro de las primeras palabras.
MAX_LEADING_WORDS = 2

_WORD = re.compile(r"[^\W_]+", re.UNICODE)


def normalize(word: str) -> str:
    """Minúsculas y sin tildes."""
    decomposed = unicodedata.normalize("NFD", word.lower())
    return "".join(c for c in decomposed if unicodedata.category(c) != "Mn")


def _accepts(expected: str, heard: str) -> bool:
    key = normalize(expected)
    options = VARIANTS.get(key, frozenset({key}))
    return heard in {normalize(o) for o in options}


@dataclass(frozen=True)
class WakeMatch:
    """Dónde está la frase y qué viene después."""

    start: int
    end: int
    rest: str


class WakeMatcher:
    def __init__(self, phrases: list[str]) -> None:
        parsed = [tuple(normalize(w) for w in _WORD.findall(p)) for p in phrases]
        self.phrases = [p for p in parsed if p]
        if not self.phrases:
            raise ValueError("no hay frases de activación")

    def find(self, text: str) -> WakeMatch | None:
        words: list[tuple[str, int, int]] = []
        for m in _WORD.finditer(text):
            heard = normalize(m.group())
            if heard in JOINED:
                for part in JOINED[heard]:
                    words.append((part, m.start(), m.end()))
            else:
                words.append((heard, m.start(), m.end()))

        for first in range(min(MAX_LEADING_WORDS + 1, len(words))):
            for phrase in self.phrases:
                window = words[first : first + len(phrase)]
                if len(window) < len(phrase):
                    continue
                if all(_accepts(e, h[0]) for e, h in zip(phrase, window, strict=True)):
                    end = window[-1][2]
                    rest = text[end:].lstrip(" ,.;:!?-–—").strip()
                    return WakeMatch(start=window[0][1], end=end, rest=rest)
        return None
