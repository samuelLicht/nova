"""Reconoce la frase de activación dentro de una transcripción.

La frase se detecta en el texto que da Whisper, no con un modelo aparte. Así
«Activación Nova, ¿qué hora es?» funciona de un solo tirón: lo que viene después de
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
    "activacion": frozenset({"activacion", "activasion", "actibacion", "activaciones"}),
}

# En modo estricto solo valen las variantes que casi nunca salen de otra cosa.
# «he», «eh», «hay» o «novas» aparecen solos en canciones y videos.
STRICT_VARIANTS: dict[str, frozenset[str]] = {
    "hey": frozenset({"hey", "hei", "ey", "jey"}),
    # «Olle» es como Whisper base suele escribir «oye» dicho rápido.
    "oye": frozenset({"oye", "oie", "oyé", "olle"}),
    "nova": frozenset({"nova", "noba", "nóva"}),
    "activacion": frozenset({"activacion", "activasion"}),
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
    "activacionnova": ("activacion", "nova"),
}

# En modo estricto no vale lo que también es una palabra de verdad («innova»).
STRICT_JOINED = frozenset(
    {"heynova", "eynova", "oyenova", "inova", "einova", "heinova", "jeinova", "activacionnova"}
)

# La frase tiene que estar al principio: dentro de las primeras palabras.
MAX_LEADING_WORDS = 2

# Marcas que Whisper pone cuando lo que oye es música o un video, no una persona.
MUSIC_MARKS = ("♪", "♫", "[música]", "(música)", "[music]", "(music)", "[musica]", "(musica)")
MUSIC_PHRASES = ("subtitulos", "suscribete", "gracias por ver")

_WORD = re.compile(r"[^\W_]+", re.UNICODE)


def normalize(word: str) -> str:
    """Minúsculas y sin tildes."""
    decomposed = unicodedata.normalize("NFD", word.lower())
    return "".join(c for c in decomposed if unicodedata.category(c) != "Mn")


def looks_like_media(text: str) -> bool:
    """¿Whisper marcó el audio como música o como el final de un video?"""
    lowered = text.lower()
    if any(mark in lowered for mark in MUSIC_MARKS):
        return True
    plain = normalize(lowered)
    return any(phrase in plain for phrase in MUSIC_PHRASES)


def _accepts(expected: str, heard: str, strict: bool) -> bool:
    key = normalize(expected)
    table = STRICT_VARIANTS if strict else VARIANTS
    options = table.get(key, frozenset({key}))
    return heard in {normalize(o) for o in options}


@dataclass(frozen=True)
class WakeMatch:
    """Dónde está la frase y qué viene después."""

    start: int
    end: int
    rest: str


class WakeMatcher:
    """`strict`: la frase tiene que abrir lo que se dijo y sonar clara. Así no
    la despiertan canciones ni videos; apagado acepta más variantes."""

    def __init__(self, phrases: list[str], strict: bool = True) -> None:
        parsed = [tuple(normalize(w) for w in _WORD.findall(p)) for p in phrases]
        self.phrases = [p for p in parsed if p]
        self.strict = strict
        if not self.phrases:
            raise ValueError("no hay frases de activación")

    def find(self, text: str) -> WakeMatch | None:
        words: list[tuple[str, int, int]] = []
        for m in _WORD.finditer(text):
            heard = normalize(m.group())
            if heard in JOINED and (not self.strict or heard in STRICT_JOINED):
                for part in JOINED[heard]:
                    words.append((part, m.start(), m.end()))
            else:
                words.append((heard, m.start(), m.end()))

        leading = 0 if self.strict else MAX_LEADING_WORDS
        for first in range(min(leading + 1, len(words))):
            for phrase in self.phrases:
                window = words[first : first + len(phrase)]
                if len(window) < len(phrase):
                    continue
                pairs = zip(phrase, window, strict=True)
                if all(_accepts(e, h[0], self.strict) for e, h in pairs):
                    end = window[-1][2]
                    rest = text[end:].lstrip(" ,.;:!?-–—").strip()
                    return WakeMatch(start=window[0][1], end=end, rest=rest)
        return None


def stt_prompt(phrases: list[str], strict: bool) -> str:
    """Texto que se le da a Whisper para que escriba bien el nombre.

    En modo estricto solo lleva el nombre: si llevara la frase entera, Whisper
    la «oye» en audios confusos (TikTok, videos) y NOVA se despierta sola.
    """
    if strict:
        return "Nova."
    return " ".join(f"{p.strip().capitalize()}." for p in phrases if p.strip())
