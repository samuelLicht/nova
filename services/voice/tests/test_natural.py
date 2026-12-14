import wave

import numpy as np

from nova_voice.natural import SAMPLE_RATE, NaturalSpeaker


class Kokoro:
    def __init__(self):
        self.calls = []

    def synthesize(self, text, voice, speed=1.0):
        self.calls.append((text, voice))
        return np.full(SAMPLE_RATE, 0.1, dtype=np.float32)


class Tensor:
    def __init__(self, data):
        self.data = data

    def squeeze(self, _):
        return self

    def detach(self):
        return self

    def cpu(self):
        return self

    def numpy(self):
        return self.data


class Model:
    sr = SAMPLE_RATE

    def __init__(self, fail=None):
        self.conds = "fabrica"
        self.prepared = []
        self.fail = fail
        self.used = []

    def prepare_conditionals(self, path):
        self.prepared.append(path)
        self.conds = f"timbre:{path}"

    def generate(self, text, language_id):
        if self.fail:
            raise RuntimeError(self.fail)
        self.used.append((text, language_id, self.conds))
        return Tensor(np.full(4800, 0.5, dtype=np.float32))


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
    assert model.used == [("Hola, Sam.", "es", f"timbre:{timbre}")]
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
    assert model.prepared == [str(tmp_path / "timbre-em_santa.wav")]
