import pytest

from nova_voice.wake import WakeMatcher, normalize

PHRASES = ["hey nova", "oye nova"]


@pytest.mark.parametrize(
    "heard",
    [
        "Oye Nova.",
        "Hey, Nova!",
        "Ey Nova",
        "oie noba",
        "Oyenova",
        "¡Oye, Nova!",
        "Bueno, oye Nova",
        "Inova, cuál es",
        "Innova cuál es",
    ],
)
def test_finds_phrase_with_whisper_spellings(heard: str) -> None:
    assert WakeMatcher(PHRASES).find(heard) is not None


@pytest.mark.parametrize(
    "heard",
    [
        "Nova",
        "El proyecto Nova va bien",
        "Oye, ¿viste lo de la supernova?",
        "Mi amigo trabaja en Inova desde hace años",
        "Gracias por ver el video",
        "ya te dije que oye nova no",
        "",
    ],
)
def test_ignores_other_speech(heard: str) -> None:
    assert WakeMatcher(PHRASES).find(heard) is None


def test_returns_the_command_after_the_phrase() -> None:
    match = WakeMatcher(PHRASES).find("Oye Nova, ¿qué hora es?")
    assert match is not None
    assert match.rest == "¿qué hora es?"
    assert WakeMatcher(PHRASES).find("Hey Nova.").rest == ""  # type: ignore[union-attr]


def test_custom_phrase() -> None:
    matcher = WakeMatcher(["hola compañera"])
    assert matcher.find("Hola, compañera, abre Spotify").rest == "abre Spotify"  # type: ignore[union-attr]
    assert matcher.find("Oye Nova") is None


def test_needs_a_phrase() -> None:
    with pytest.raises(ValueError):
        WakeMatcher(["  ", "¿?"])


def test_normalize() -> None:
    assert normalize("NÓVA") == "nova"


def test_fast_hey_nova_keeps_only_the_command() -> None:
    match = WakeMatcher(PHRASES).find("Innova cuál es la clave para aprender inglés.")
    assert match is not None
    assert match.rest == "cuál es la clave para aprender inglés."
