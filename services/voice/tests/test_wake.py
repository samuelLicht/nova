import pytest

from nova_voice.wake import WakeMatcher, looks_like_media, normalize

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
        "Inova, cuál es",
        "Olle Nova, qué hora es",
    ],
)
def test_finds_phrase_with_whisper_spellings(heard: str) -> None:
    assert WakeMatcher(PHRASES).find(heard) is not None


@pytest.mark.parametrize("heard", ["Bueno, oye Nova", "Innova cuál es", "Eh nova", "He, Nova"])
def test_loose_mode_accepts_more(heard: str) -> None:
    assert WakeMatcher(PHRASES, strict=False).find(heard) is not None
    assert WakeMatcher(PHRASES).find(heard) is None


@pytest.mark.parametrize(
    "heard",
    ["♪ Hey Nova ♪", "[Música] oye nova", "Subtítulos realizados por la comunidad", "¡Suscríbete!"],
)
def test_spots_music_and_videos(heard: str) -> None:
    assert looks_like_media(heard)


def test_people_are_not_media() -> None:
    assert not looks_like_media("Oye Nova, pon música")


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
    match = WakeMatcher(PHRASES).find("Inova cuál es la clave para aprender inglés.")
    assert match is not None
    assert match.rest == "cuál es la clave para aprender inglés."


@pytest.mark.parametrize(
    "heard",
    ["Activación Nova", "Activación, Nova, ¿qué hora es?", "activacion noba", "Activaciónnova"],
)
def test_activation_phrase(heard: str) -> None:
    assert WakeMatcher(["activación nova"]).find(heard) is not None


@pytest.mark.parametrize(
    "heard",
    ["Oye Nova", "Hey Nova", "La activación de la cuenta", "Mi activación nova no sirve"],
)
def test_activation_phrase_ignores_the_rest(heard: str) -> None:
    assert WakeMatcher(["activación nova"]).find(heard) is None


def test_strict_prompt_leaves_the_phrase_out() -> None:
    from nova_voice.wake import stt_prompt

    assert stt_prompt(["activación nova"], strict=True) == "Nova."
    assert stt_prompt(["activación nova", "oye nova"], strict=False) == "Activación nova. Oye nova."
