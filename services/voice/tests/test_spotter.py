import numpy as np

from nova_voice.spotter import heard_phrase, heard_texts, pcm16, phrase_words


def test_grammar_has_the_phrase_words_with_and_without_accents() -> None:
    assert phrase_words(["activación nova", "Oye, Nova"]) == [
        "activación",
        "activacion",
        "nova",
        "oye",
    ]


def test_any_phrase_word_lets_whisper_check() -> None:
    phrases = ["activación nova"]
    assert heard_phrase("activación nova", phrases)
    assert heard_phrase("[unk] nova", phrases)
    assert heard_phrase("activacion", phrases)
    assert not heard_phrase("[unk] [unk]", phrases)
    assert not heard_phrase("", phrases)


def test_audio_becomes_16_bit_pcm() -> None:
    data = pcm16(np.array([0.0, 1.0, -1.0, 2.0], dtype=np.float32))
    assert np.frombuffer(data, dtype="<i2").tolist() == [0, 32767, -32767, 32767]


def test_any_alternative_reading_counts() -> None:
    phrases = ["oye nova"]
    result = {
        "alternatives": [
            {"text": "[unk] [unk]", "confidence": 210.0},
            {"text": "[unk] nova", "confidence": 205.0},
        ]
    }
    assert heard_texts(result) == ["[unk] [unk]", "[unk] nova"]
    assert any(heard_phrase(t, phrases) for t in heard_texts(result))
    assert heard_texts({"text": "oye nova"}) == ["oye nova"]
    assert heard_texts({}) == [""]
