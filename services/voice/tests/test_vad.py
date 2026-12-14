import numpy as np
import pytest

from nova_voice.vad import FRAME, Segmenter, SegmenterConfig

SPEECH = np.ones(FRAME, dtype=np.float32)
QUIET = np.zeros(FRAME, dtype=np.float32)


def feed(seg: Segmenter, pattern: list[tuple[float, int]]) -> list[np.ndarray]:
    out = []
    for prob, count in pattern:
        for _ in range(count):
            frame = SPEECH if prob >= 0.5 else QUIET
            result = seg.push(frame, prob)
            if result is not None:
                out.append(result)
    return out


def test_cuts_a_phrase_after_silence_with_pre_roll() -> None:
    seg = Segmenter(SegmenterConfig(end_silence_ms=320, pre_roll_ms=96, min_speech_ms=100))
    out = feed(seg, [(0.0, 20), (0.9, 30), (0.0, 10)])
    assert len(out) == 1
    # 3 cuadros previos + 30 de voz + 10 de silencio
    assert len(out[0]) == (3 + 30 + 10) * FRAME
    assert not seg.in_speech


def test_short_pauses_do_not_cut() -> None:
    seg = Segmenter(SegmenterConfig(end_silence_ms=320))
    out = feed(seg, [(0.9, 10), (0.0, 5), (0.9, 10), (0.0, 10)])
    assert len(out) == 1


def test_middle_values_neither_start_nor_end() -> None:
    seg = Segmenter(SegmenterConfig(end_silence_ms=320))
    assert feed(seg, [(0.4, 20)]) == []
    assert not seg.in_speech
    out = feed(seg, [(0.9, 10), (0.4, 30), (0.1, 10)])
    assert len(out) == 1


def test_drops_clicks() -> None:
    seg = Segmenter(SegmenterConfig(min_speech_ms=250, end_silence_ms=320))
    assert feed(seg, [(0.9, 3), (0.0, 20)]) == []


def test_cuts_at_max_length() -> None:
    seg = Segmenter(SegmenterConfig(max_ms=FRAME * 1000 // 16000 * 20, pre_roll_ms=32))
    out = feed(seg, [(0.9, 45)])
    assert len(out) == 2


def test_flush() -> None:
    seg = Segmenter(SegmenterConfig(min_speech_ms=64))
    feed(seg, [(0.9, 10)])
    assert seg.flush() is not None
    assert seg.flush() is None


def test_streaming_vad_on_real_model() -> None:
    pytest.importorskip("onnxruntime")
    from nova_voice.vad import StreamingVad

    vad = StreamingVad()
    probs = [vad(np.zeros(FRAME, dtype=np.float32)) for _ in range(10)]
    assert max(probs) < 0.2
    with pytest.raises(ValueError):
        vad(np.zeros(100, dtype=np.float32))
