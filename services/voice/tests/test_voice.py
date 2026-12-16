import threading
import time
from pathlib import Path

import numpy as np
import pytest
from fakes import FakeComponents, FakeSpotter, Recorder, silence, utterance

from nova_voice.voice import Settings, VoiceEngine, is_goodbye


def engine(comps: FakeComponents) -> tuple[VoiceEngine, Recorder]:
    events = Recorder()
    return VoiceEngine(comps, events), events


def test_wake_phrase_with_command_in_one_breath(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=silence(0.5) + utterance(0.3, 2.0) + silence(1.0),
        wake={0.3: "Activación Nova, ¿qué hora es?"},
        stt={0.3: "Activación Nova, ¿qué hora es?"},
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    transcript = events.wait_for("transcript")[0]
    assert transcript == {"type": "transcript", "text": "¿qué hora es?", "wake": True}
    assert events.of("wake")
    assert comps.mic.started
    # Whisper no recibe la frase entera, solo el nombre.
    assert set(comps.wake.prompts) == {"Nova."}
    voice.shutdown()
    assert comps.mic.stopped


def test_wake_phrase_then_pause_then_command(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 0.8) + silence(1.2) + utterance(0.4, 1.5) + silence(1.5),
        wake={0.3: "Activación Nova."},
        stt={0.3: "Activación Nova.", 0.4: "Abre la calculadora."},
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    transcript = events.wait_for("transcript")[0]
    assert transcript["text"] == "Abre la calculadora."
    assert transcript["wake"] is False
    assert voice.mode == "pasivo"
    voice.shutdown()


def test_other_speech_is_ignored_and_never_reaches_the_big_model(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 1.5) + silence(1.0),
        wake={0.3: "y entonces le dije que no"},
        stt={0.3: "no debería usarse"},
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    time.sleep(0.6)
    assert comps.wake.calls == [0.3]
    assert comps.stt.calls == []
    assert not events.of("transcript")
    voice.shutdown()


def test_own_detector_keeps_other_speech_away_from_whisper(tmp_path: Path) -> None:
    spotter = FakeSpotter(hits={0.4})
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 1.5) + silence(1.0) + utterance(0.4, 1.5) + silence(1.0),
        wake={0.3: "Activación Nova, abre Chrome", 0.4: "Activación Nova, ¿qué hora es?"},
        stt={0.4: "Activación Nova, ¿qué hora es?"},
        spotter=spotter,
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    transcript = events.wait_for("transcript")[0]
    assert transcript["text"] == "¿qué hora es?"
    # El primer trozo no sonó a la frase: Whisper ni lo oyó.
    assert spotter.calls == [0.3, 0.4]
    assert comps.wake.calls == [0.4]
    assert spotter.phrases == ["activación nova"]
    voice.shutdown()


def test_whisper_still_confirms_what_the_detector_lets_through(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 1.5) + silence(1.0),
        wake={0.3: "la nova de la serie"},
        spotter=FakeSpotter(hits={0.3}),
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    time.sleep(0.6)
    assert comps.wake.calls == [0.3]
    assert not events.of("wake")
    voice.shutdown()


def test_own_detector_can_be_turned_off(tmp_path: Path) -> None:
    spotter = FakeSpotter(hits=set())
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 1.5) + silence(1.0),
        wake={0.3: "Activación Nova, ¿qué hora es?"},
        stt={0.3: "Activación Nova, ¿qué hora es?"},
        spotter=spotter,
    )
    voice, events = engine(comps)
    voice.configure({"passive": True, "own_detector": False})
    assert events.wait_for("transcript")[0]["text"] == "¿qué hora es?"
    assert spotter.calls == []
    voice.shutdown()


def test_music_with_the_phrase_does_not_wake_it(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.3, 1.5) + silence(1.0),
        wake={0.3: "♪ Hey Nova ♪"},
        stt={0.3: "no debería usarse"},
    )
    voice, events = engine(comps)
    voice.configure({"passive": True})
    time.sleep(0.6)
    assert not events.of("wake")
    assert comps.stt.calls == []
    voice.shutdown()


def test_hotkey_listens_without_phrase_and_closes_the_mic_after(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=utterance(0.5, 1.0) + silence(1.5),
        stt={0.5: "Pon el volumen al treinta."},
    )
    voice, events = engine(comps)
    voice.configure({"passive": False})
    assert voice.mode == "apagado"
    voice.listen_now()
    assert events.wait_for("transcript")[0]["text"] == "Pon el volumen al treinta."
    deadline = time.monotonic() + 3
    while comps.mic.stopped is False and time.monotonic() < deadline:
        time.sleep(0.01)
    assert comps.mic.stopped
    assert voice.mode == "apagado"
    assert comps.wake.calls == []


def test_listening_gives_up_when_nobody_talks(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, events = engine(comps)
    voice.configure({"passive": False})
    voice.settings.listen_timeout = 0.2
    voice.listen_now()
    events.wait_for("no_speech")
    assert not events.of("transcript")
    voice.shutdown()


def test_missing_models_stop_the_listening(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path, ready=False)
    voice, events = engine(comps)
    voice.configure({"passive": True})
    error = events.wait_for("voice_error")[0]
    assert error["kind"] == "sin_modelos"
    assert not comps.mic.started
    voice.speak("r1", "hola")
    assert events.wait_for("speak_done")[0]["ok"] is False


def test_speaks_in_chunks_with_the_chosen_voice(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, events = engine(comps)
    voice.configure({"passive": False, "voice": "em_alex", "chime": False})
    voice.speak("r1", "Listo. Abrí la **calculadora**.")
    done = events.wait_for("speak_done")[0]
    assert done == {"type": "speak_done", "id": "r1", "ok": True, "interrupted": False}
    assert comps.tts.texts == [("Listo.", "em_alex"), ("Abrí la calculadora.", "em_alex")]
    assert events.of("speak_start")[0]["id"] == "r1"
    states = [e["state"] for e in events.of("voice_state")]
    assert "hablando" in states


def test_stop_speaking_interrupts_and_drops_the_queue(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path, hold=2.0)
    voice, events = engine(comps)
    voice.configure({"passive": False})
    voice.speak("r1", "Una respuesta larga.")
    voice.speak("r2", "Otra que no debe sonar.")
    events.wait_for("speak_start")
    voice.stop_speaking()
    done = events.wait_for("speak_done")[0]
    assert done["id"] == "r1" and done["interrupted"] is True
    time.sleep(0.2)
    assert [e["id"] for e in events.of("speak_done")] == ["r1"]


def test_preview_uses_the_requested_voice(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, events = engine(comps)
    voice.configure({"passive": False})
    voice.preview("em_santa")
    events.wait_for("speak_done")
    assert {v for _, v in comps.tts.texts} == {"em_santa"}
    with pytest.raises(ValueError):
        voice.preview("otra")


def test_settings_ignore_bad_values() -> None:
    s = Settings().updated(
        {"voice": "x", "speed": 9, "wake_model": "enorme", "passive": "sí", "input_device": 3}
    )
    assert s == Settings()
    s = Settings().updated({"voice": "em_santa", "speed": 1.2, "input_device": "Mic"})
    assert (s.voice, s.speed, s.input_device) == ("em_santa", 1.2, "Mic")
    with pytest.raises(ValueError):
        Settings().updated({"wake_phrases": [" "]})


def test_status_and_devices(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, _ = engine(comps)
    assert voice.models_status()["ready"] is True
    assert voice.devices()["outputs"] == ["Audífonos"]
    assert voice.snapshot()["state"] == "apagado"


def test_switching_voice_engine_rebuilds_the_speaker(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, _ = engine(comps)
    voice.configure({"passive": False, "engine": "chatterbox"})
    deadline = time.time() + 2
    while getattr(comps, "engine", None) != "chatterbox" and time.time() < deadline:
        time.sleep(0.01)
    assert comps.engine == "chatterbox"
    voice.configure({"engine": "kokoro"})
    deadline = time.time() + 2
    while comps.engine != "kokoro" and time.time() < deadline:
        time.sleep(0.01)
    assert comps.engine == "kokoro"
    voice.configure({"engine": "piper"})
    assert voice.settings.engine == "kokoro"
    voice.shutdown()


class SlowNatural:
    """Una voz natural que tarda en cargar, como Chatterbox la primera vez."""

    def __init__(self) -> None:
        self.state = "cargando"
        self.release = threading.Event()

    def warm(self, voice: str) -> None:
        self.release.wait(2)
        self.state = "lista"

    def take_notices(self) -> list[str]:
        return []

    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray:
        return np.zeros(2400, dtype=np.float32)


def test_the_engine_keeps_answering_while_the_natural_voice_loads(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("nova_voice.voice.natural_installed", lambda: True)
    comps = FakeComponents(tmp_path)
    natural = SlowNatural()
    comps.tts = natural
    voice, events = engine(comps)
    voice.configure({"passive": False, "engine": "chatterbox"})
    deadline = time.time() + 2
    while not events.of("natural") and time.time() < deadline:
        time.sleep(0.01)
    assert events.of("natural")[-1]["state"] == "cargando"
    started = time.time()
    assert voice.models_status()["natural_state"] == "cargando"
    voice.preview("em_alex")
    assert time.time() - started < 0.5  # no espera a que cargue
    natural.release.set()
    deadline = time.time() + 2
    while events.of("natural")[-1]["state"] != "lista" and time.time() < deadline:
        time.sleep(0.01)
    assert events.of("natural")[-1]["state"] == "lista"
    voice.shutdown()


def test_conversation_mode_keeps_listening_after_a_reply(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=silence(0.3) + utterance(0.5, 1.0) + silence(1.5),
        stt={0.5: "Sí, a las siete."},
    )
    voice, events = engine(comps)
    voice.configure({"passive": False, "chime": False, "follow_up": 5})
    voice.speak("r1", "¿A qué hora lo agendo?", follow_up=True)
    transcript = events.wait_for("transcript")[0]
    assert transcript == {"type": "transcript", "text": "Sí, a las siete.", "wake": False}
    assert comps.wake.calls == []
    voice.shutdown()


def test_conversation_mode_ends_with_a_goodbye(tmp_path: Path) -> None:
    comps = FakeComponents(
        tmp_path,
        frames=silence(0.3) + utterance(0.5, 1.0) + silence(1.5),
        stt={0.5: "No, eso es todo, gracias."},
    )
    voice, events = engine(comps)
    voice.configure({"passive": False, "chime": False, "follow_up": 5})
    voice.speak("r1", "¿Algo más?", follow_up=True)
    events.wait_for("conversation_end")
    assert not events.of("transcript")
    voice.shutdown()


def test_conversation_mode_gives_up_quietly(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, events = engine(comps)
    voice.configure({"passive": False, "chime": False, "follow_up": 3})
    voice.settings.follow_up = 0.2
    voice.speak("r1", "Listo.", follow_up=True)
    events.wait_for("conversation_end")
    assert not events.of("no_speech")
    voice.shutdown()


def test_alerts_do_not_open_the_conversation(tmp_path: Path) -> None:
    comps = FakeComponents(tmp_path)
    voice, events = engine(comps)
    voice.configure({"passive": False, "chime": False, "follow_up": 5})
    voice.speak("r1", "Tienes una reunión en 10 minutos.")
    events.wait_for("speak_done")
    time.sleep(0.2)
    assert voice.mode == "apagado"
    assert not comps.mic.started


def test_goodbyes() -> None:
    assert is_goodbye("Gracias.")
    assert is_goodbye("No, eso es todo.")
    assert is_goodbye("Nada más, chao")
    assert not is_goodbye("Sí, gracias.")
    assert not is_goodbye("Ponlo a las siete, gracias por recordarme lo del gimnasio")
    assert not is_goodbye("Mejor a las ocho.")
