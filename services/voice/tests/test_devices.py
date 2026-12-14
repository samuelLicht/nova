import numpy as np
import pytest

from nova_voice.audio import Resampler, candidates, device_names, open_stream, resample

APIS = [
    {"name": "MME"},
    {"name": "Windows DirectSound"},
    {"name": "Windows WASAPI"},
    {"name": "Windows WDM-KS"},
]


def dev(name, api, inputs=1, outputs=0, rate=48_000):
    return {
        "name": name,
        "hostapi": api,
        "max_input_channels": inputs,
        "max_output_channels": outputs,
        "default_samplerate": rate,
    }


class FakeSD:
    """Imita lo que sounddevice muestra en Windows con un audífono USB."""

    def __init__(self, works):
        self.devices = [
            dev("Micrófono (USB Audio Device)", 3, rate=44_100),  # WDM-KS: falla
            dev("Asignador de sonido Microsoft - Input", 0, rate=44_100),
            dev("Micrófono (USB Audio Device)", 0, rate=44_100),  # MME
            dev("Micrófono (2- USB Audio Device)", 2),  # WASAPI
            dev("Altavoces (USB Audio Device)", 0, inputs=0, outputs=2),
            dev("Altavoces (2- USB Audio Device)", 2, inputs=0, outputs=2),
            dev("Steam Streaming Microphone", 0),
        ]
        self.works = works
        self.opened = []

    def query_devices(self, index=None, kind=None):
        if index is None and kind is None:
            return self.devices
        if index is None:
            return {"default_samplerate": 48_000}
        return self.devices[index]

    def query_hostapis(self, index):
        return APIS[index]

    def WasapiSettings(self, auto_convert=False):  # noqa: N802
        return ("wasapi", auto_convert)

    def factory(self, device, samplerate, extra_settings):
        self.opened.append((device, samplerate, extra_settings))
        if not self.works(device, samplerate):
            raise RuntimeError("Error opening InputStream: Invalid device [PaErrorCode -9996]")
        return "stream"


def test_the_same_headset_is_listed_once_with_its_wasapi_name():
    names = device_names(FakeSD(lambda *_: True))
    assert names["inputs"].count("Micrófono (2- USB Audio Device)") == 1
    assert "Micrófono (USB Audio Device)" not in names["inputs"]
    assert names["outputs"] == ["Altavoces (2- USB Audio Device)"]


def test_a_saved_mme_name_still_finds_every_way_and_tries_wasapi_first():
    sd = FakeSD(lambda *_: True)
    assert candidates(sd, "Micrófono (USB Audio Device)", True) == [3, 2, 0]


def test_wasapi_opens_at_16k_with_conversion():
    sd = FakeSD(lambda *_: True)
    stream, rate, note = open_stream(sd, sd.factory, "Micrófono (USB Audio Device)", True, 16_000)
    assert (stream, rate, note) == ("stream", 16_000, None)
    assert sd.opened == [(3, 16_000, ("wasapi", True))]


def test_falls_back_to_the_device_rate_and_then_other_ways():
    # Solo abre MME a su frecuencia propia, como algunos aparatos USB.
    sd = FakeSD(lambda device, rate: device == 2 and rate == 44_100)
    _, rate, note = open_stream(sd, sd.factory, "Micrófono (USB Audio Device)", True, 16_000)
    assert rate == 44_100
    assert note is None
    assert [o[:2] for o in sd.opened] == [(3, 16_000), (3, 48_000), (2, 16_000), (2, 44_100)]


def test_uses_the_windows_default_when_the_chosen_one_never_opens():
    sd = FakeSD(lambda device, rate: device is None)
    _, _, note = open_stream(sd, sd.factory, "Micrófono (USB Audio Device)", True, 16_000)
    assert "predeterminado de Windows" in note


def test_says_what_failed_when_nothing_opens():
    sd = FakeSD(lambda *_: False)
    with pytest.raises(RuntimeError, match="No pude abrir el micrófono: .*-9996"):
        open_stream(sd, sd.factory, None, True, 16_000)


def test_streaming_resampler_keeps_length_and_level():
    r = Resampler(48_000, 16_000)
    tone = np.sin(np.arange(48_000) * 2 * np.pi * 300 / 48_000).astype(np.float32)
    out = np.concatenate([r(tone[i : i + 441]) for i in range(0, len(tone), 441)])
    assert abs(len(out) - 16_000) <= 2
    expected = np.sin(np.arange(len(out)) * 2 * np.pi * 300 / 16_000)
    assert np.max(np.abs(out - expected)) < 0.02


def test_resample_whole_buffer():
    assert len(resample(np.zeros(24_000, dtype=np.float32), 24_000, 48_000)) == 48_000
