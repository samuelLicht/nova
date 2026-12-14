import numpy as np

from nova_voice.tts import MAX_CHUNK, chime, speakable


def test_speakable_drops_markdown_and_code() -> None:
    text = (
        "## Resultado\n\n"
        "Encontré **2 archivos**:\n"
        "- `factura.pdf`\n"
        "- notas.txt\n\n"
        "```powershell\nGet-ChildItem\n```\n"
        "Más en [la guía](https://ejemplo.com/guia) o en https://otro.com/x."
    )
    chunks = speakable(text)
    joined = " ".join(chunks)
    assert "**" not in joined and "`" not in joined and "#" not in joined
    assert "Get-ChildItem" not in joined
    assert "la guía" in joined and "ejemplo.com" not in joined
    assert "el enlace" in joined
    assert chunks[0] == "Resultado."


def test_speakable_splits_sentences_and_long_text() -> None:
    assert speakable("Hola. ¿Cómo estás? Bien!") == ["Hola.", "¿Cómo estás?", "Bien!"]
    long = " ".join(["palabra"] * 200)
    chunks = speakable(long)
    assert len(chunks) > 1
    assert all(len(c) <= MAX_CHUNK for c in chunks)


def test_speakable_skips_empty() -> None:
    assert speakable("```\ncódigo\n```\n\n- \n") == []


def test_chime_is_short_and_quiet() -> None:
    sound = chime()
    assert sound.dtype == np.float32
    assert 0.1 < len(sound) / 24_000 < 0.3
    assert float(np.abs(sound).max()) <= 0.2
