import threading
import wave

import numpy as np

from nova_voice.audio import FileMic, FileOutput, read_wav
from nova_voice.vad import FRAME, SAMPLE_RATE


def write_wav(path, samples, rate):
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(rate)
        f.writeframes((samples * 32767).astype("<i2").tobytes())


def test_read_wav_resamples_to_16k(tmp_path):
    path = tmp_path / "a.wav"
    write_wav(path, np.full(24_000, 0.5, dtype=np.float32), 24_000)
    audio = read_wav(str(path))
    assert len(audio) == SAMPLE_RATE
    assert abs(float(audio.mean()) - 0.5) < 0.01


def test_file_mic_plays_the_file_then_silence(tmp_path):
    path = tmp_path / "a.wav"
    write_wav(path, np.full(FRAME * 2, 0.25, dtype=np.float32), SAMPLE_RATE)
    mic = FileMic(str(path))
    mic.start()
    first, second, third = (mic.read(1.0) for _ in range(3))
    assert first is not None and abs(float(first.mean()) - 0.25) < 0.01
    assert second is not None and len(second) == FRAME
    assert third is not None and abs(float(third.mean())) < 0.01


def test_file_output_writes_what_was_said(tmp_path):
    path = tmp_path / "out.wav"
    out = FileOutput(str(path))
    assert out.play(np.zeros(240, dtype=np.float32), 24_000, threading.Event())
    with wave.open(str(path), "rb") as f:
        assert f.getnframes() == 240
    stop = threading.Event()
    stop.set()
    assert not out.play(np.zeros(24_000, dtype=np.float32), 24_000, stop)
