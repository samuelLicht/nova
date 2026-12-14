import wave

import numpy as np
import pytest

from nova_voice.natural import SAMPLE_RATE, NaturalSpeaker
from nova_voice.natural_worker import FAKE_ENV, NO_CUDA, ChatterboxProcess, WorkerError


class Kokoro:
    def __init__(self):
        self.calls = []

    def synthesize(self, text, voice, speed=1.0):
        self.calls.append((text, voice))
        return np.full(SAMPLE_RATE, 0.1, dtype=np.float32)


class Model:
    """Hace de proceso de la voz natural."""

    def __init__(self, fail=None):
        self.prepared = []
        self.fail = fail
        self.used = []
        self.closed = False

    def prepare(self, voice, path):
        self.prepared.append((voice, str(path)))

    def generate(self, text, voice):
        if self.fail:
            raise RuntimeError(self.fail)
        self.used.append((text, voice))
        return np.full(4800, 0.5, dtype=np.float32), SAMPLE_RATE

    def close(self):
        self.closed = True


def speaker(tmp_path, model=None, reason=None):
    kokoro = Kokoro()
    s = NaturalSpeaker(tmp_path, kokoro, files_ready=True)
    s.check = lambda _ready: reason
    s.loader = lambda _dir, _device: model or Model()
    return s, kokoro


def test_speaks_spanish_with_the_kokoro_timbre_of_the_chosen_voice(tmp_path):
    model = Model()
    s, kokoro = speaker(tmp_path, model)
    out = s.synthesize("Hola, Sam.", "em_alex")
    assert len(out) == 4800
    timbre = tmp_path / "timbre-em_alex.wav"
    with wave.open(str(timbre)) as f:
        assert f.getframerate() == SAMPLE_RATE
    assert model.prepared == [("em_alex", str(timbre))]
    assert model.used == [("Hola, Sam.", "em_alex")]
    assert len(kokoro.calls) == 1  # solo para sacar el timbre
    s.synthesize("Otra frase.", "em_alex")
    assert len(model.prepared) == 1  # el timbre se guarda


def test_uses_kokoro_and_says_why_when_the_natural_voice_is_missing(tmp_path):
    s, kokoro = speaker(tmp_path, reason="La voz natural no está instalada; uso la voz ligera.")
    s.synthesize("Hola.", "ef_dora")
    s.synthesize("Chao.", "ef_dora")
    assert [c[0] for c in kokoro.calls] == ["Hola.", "Chao."]
    assert s.take_notices() == ["La voz natural no está instalada; uso la voz ligera."]
    assert s.take_notices() == []  # se avisa una sola vez


def test_falls_back_to_kokoro_when_the_gpu_runs_out_of_memory(tmp_path):
    s, kokoro = speaker(tmp_path, Model(fail="CUDA out of memory. Tried to allocate"))
    out = s.synthesize("Hola.", "em_alex")
    assert len(out) == SAMPLE_RATE
    assert kokoro.calls[-1] == ("Hola.", "em_alex")
    assert s.take_notices() == [
        "La voz natural falló (la GPU se quedó sin memoria); uso la voz ligera."
    ]
    s.synthesize("Sigo.", "em_alex")
    assert kokoro.calls[-1] == ("Sigo.", "em_alex")


def test_warm_loads_before_the_first_answer(tmp_path):
    model = Model()
    s, _ = speaker(tmp_path, model)
    s.warm("em_santa")
    assert model.prepared == [("em_santa", str(tmp_path / "timbre-em_santa.wav"))]
    assert s.state == "lista"


def test_speaks_with_kokoro_while_the_natural_voice_loads(tmp_path):
    s, kokoro = speaker(tmp_path)
    s.loading.set()
    s.synthesize("Ya voy.", "em_alex")
    assert kokoro.calls == [("Ya voy.", "em_alex")]
    assert s.state == "cargando"
    assert s.take_notices() == []  # no es un error: solo está cargando


def test_says_why_when_the_process_cannot_load(tmp_path):
    def no_cuda(_dir, _device):
        raise WorkerError(NO_CUDA)

    s, kokoro = speaker(tmp_path)
    s.loader = no_cuda
    s.warm("em_alex")
    assert s.state == "apagada"
    assert s.take_notices() == [NO_CUDA]
    s.synthesize("Hola.", "em_alex")
    assert kokoro.calls[-1] == ("Hola.", "em_alex")


def test_closing_ends_the_process(tmp_path):
    model = Model()
    s, _ = speaker(tmp_path, model)
    s.warm("em_alex")
    s.close()
    assert model.closed
    assert s.model is None


def test_the_separate_process_speaks_and_reports_errors(tmp_path, monkeypatch):
    monkeypatch.setenv(FAKE_ENV, "1")
    wav = tmp_path / "timbre.wav"
    wav.write_bytes(b"x")
    worker = ChatterboxProcess(tmp_path, "cpu")
    try:
        worker.prepare("em_alex", wav)
        samples, rate = worker.generate("hola", "em_alex")
        assert rate == SAMPLE_RATE
        assert samples.dtype == np.float32
        assert len(samples) == 400
        with pytest.raises(WorkerError, match="out of memory"):
            worker.generate("falla", "em_alex")
        # Sigue vivo después de un error.
        assert len(worker.generate("otra", "em_alex")[0]) == 400
    finally:
        worker.close()
    with pytest.raises(WorkerError):
        worker.generate("ya cerrado", "em_alex")
