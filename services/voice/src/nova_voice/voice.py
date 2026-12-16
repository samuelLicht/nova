"""Motor de voz: escucha, reconoce la frase de activación, transcribe y habla.

Corre en hilos propios y avisa todo con eventos (diccionarios) que la app
reenvía a NOVA por el WebSocket. Los componentes pesados (micrófono, modelos)
se inyectan, así las pruebas usan versiones falsas.

Modos de escucha:
- apagado: el micrófono está cerrado.
- pasivo: escucha en espera de la frase de activación («Activación Nova»).
- escuchando: graba la orden (después de la frase o con el atajo).
"""

from __future__ import annotations

import logging
import os
import threading
import time
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass, field, replace
from typing import Any, Protocol

import numpy as np

from .audio import Microphone, Output
from .models import ModelStore, vosk_installed
from .natural import installed as natural_installed
from .spotter import KeywordSpotter
from .tts import SAMPLE_RATE as TTS_RATE
from .tts import VOICES, chime, speakable
from .vad import SAMPLE_RATE, Segmenter, SegmenterConfig
from .wake import WakeMatcher, looks_like_media, stt_prompt

log = logging.getLogger("nova_voice")

Event = dict[str, Any]
Emit = Callable[[Event], None]

# Para reconocer la frase basta con el principio de la frase grabada.
# Un haz corto cuesta poco con el modelo pequeño y oye mejor la frase.
WAKE_BEAM = 3
WAKE_HEAD_SECONDS = 3.5
PREVIEW_TEXT = "Hola, soy NOVA. Así sueno cuando te leo un recordatorio o te respondo algo."

ENGINES = ("chatterbox", "kokoro")

PASSIVE_SEGMENTS = SegmenterConfig(end_silence_ms=600, max_ms=12_000)
COMMAND_SEGMENTS = SegmenterConfig(end_silence_ms=900, max_ms=20_000)


class SpeechToText(Protocol):
    device: str

    def load(self) -> str: ...
    def transcribe(self, audio: np.ndarray, beam_size: int = 5, prompt: str = "Nova.") -> str: ...


class TextToSpeech(Protocol):
    def synthesize(self, text: str, voice: str, speed: float = 1.0) -> np.ndarray: ...


@dataclass
class Settings:
    passive: bool = True
    wake_phrases: list[str] = field(default_factory=lambda: ["activación nova"])
    # Estricta: la frase abre lo que se dijo y suena clara; ignora música y videos.
    wake_strict: bool = True
    voice: str = "ef_dora"
    speed: float = 1.0
    input_device: str | None = None
    output_device: str | None = None
    chime: bool = True
    wake_model: str = "base"
    stt_model: str = "large-v3-turbo"
    listen_timeout: float = 8.0
    # Modo conversación: segundos que sigue escuchando después de responder. 0 lo apaga.
    follow_up: float = 8.0
    # chatterbox: voz natural en la GPU (con Kokoro de respaldo). kokoro: voz ligera.
    engine: str = "kokoro"
    # Detector propio (Vosk) antes de Whisper: solo pasa lo que suena a tu frase.
    own_detector: bool = True

    def updated(self, data: dict[str, Any]) -> Settings:
        changes: dict[str, Any] = {}
        if isinstance(data.get("passive"), bool):
            changes["passive"] = data["passive"]
        phrases = data.get("wake_phrases")
        if isinstance(phrases, list) and all(isinstance(p, str) for p in phrases):
            WakeMatcher(phrases)  # falla si no queda ninguna frase válida
            changes["wake_phrases"] = phrases
        if isinstance(data.get("wake_strict"), bool):
            changes["wake_strict"] = data["wake_strict"]
        if isinstance(data.get("own_detector"), bool):
            changes["own_detector"] = data["own_detector"]
        if data.get("voice") in VOICES:
            changes["voice"] = data["voice"]
        speed = data.get("speed")
        if isinstance(speed, int | float) and 0.6 <= speed <= 1.6:
            changes["speed"] = float(speed)
        for key in ("input_device", "output_device"):
            if key in data and (data[key] is None or isinstance(data[key], str)):
                changes[key] = data[key] or None
        if isinstance(data.get("chime"), bool):
            changes["chime"] = data["chime"]
        follow = data.get("follow_up")
        if isinstance(follow, int | float) and not isinstance(follow, bool):
            if follow == 0 or 3 <= follow <= 30:
                changes["follow_up"] = float(follow)
        if data.get("engine") in ENGINES:
            changes["engine"] = data["engine"]
        for key in ("wake_model", "stt_model"):
            if data.get(key) in {"tiny", "base", "small", "large-v3-turbo"}:
                changes[key] = data[key]
        return replace(self, **changes)


class Components(Protocol):
    store: ModelStore

    def microphone(self, device: str | None) -> Microphone: ...
    def output(self, device: str | None) -> Output: ...
    def vad(self) -> Callable[[np.ndarray], float]: ...
    def transcriber(self, model: str, prefer_gpu: bool) -> SpeechToText: ...
    def speaker(self, engine: str) -> TextToSpeech: ...
    def spotter(self, phrases: list[str]) -> KeywordSpotter | None: ...
    def devices(self) -> dict[str, list[str]]: ...


class RealComponents:
    def __init__(self, store: ModelStore | None = None) -> None:
        self.store = store or ModelStore()

    def microphone(self, device: str | None) -> Microphone:
        if path := os.environ.get("NOVA_FAKE_MIC"):
            from .audio import FileMic

            return FileMic(path)
        from .audio import SoundDeviceMic

        return SoundDeviceMic(device)

    def output(self, device: str | None) -> Output:
        if path := os.environ.get("NOVA_FAKE_SPEAKER"):
            from .audio import FileOutput

            return FileOutput(path)
        from .audio import SoundDeviceOutput

        return SoundDeviceOutput(device)

    def vad(self) -> Callable[[np.ndarray], float]:
        from .vad import StreamingVad

        return StreamingVad()

    def transcriber(self, model: str, prefer_gpu: bool) -> SpeechToText:
        from .stt import Transcriber

        return Transcriber(self.store.whisper_dir(model), prefer_gpu=prefer_gpu)

    def speaker(self, engine: str) -> TextToSpeech:
        from .tts import Speaker

        kokoro = Speaker(*self.store.kokoro_paths())
        if engine != "chatterbox":
            return kokoro
        from .natural import NaturalSpeaker

        return NaturalSpeaker(self.store.natural_dir(), kokoro, self.store.has_natural())

    def spotter(self, phrases: list[str]) -> KeywordSpotter | None:
        if not vosk_installed() or not self.store.has_vosk():
            return None
        from .spotter import VoskSpotter

        try:
            return VoskSpotter(self.store.vosk_dir(), phrases)
        except Exception as exc:  # noqa: BLE001
            log.warning("sin detector propio, sigo con Whisper: %s", exc)
            return None

    def devices(self) -> dict[str, list[str]]:
        from .audio import list_devices

        return list_devices()


@dataclass
class _SpeakJob:
    id: str
    text: str
    voice: str
    generation: int
    follow_up: bool = False


class VoiceEngine:
    def __init__(self, components: Components, emit: Emit) -> None:
        self.c = components
        self.emit = emit
        self.settings = Settings()
        self.matcher = WakeMatcher(self.settings.wake_phrases, self.settings.wake_strict)
        self._lock = threading.RLock()
        self.mode = "apagado"
        self.speaking = False
        self.transcribing = False
        self.loading = False
        self.stt_device = "sin cargar"
        self._listen_thread: threading.Thread | None = None
        self._running = threading.Event()
        self._deadline = 0.0
        # La escucha actual es el modo conversación, no una orden con frase.
        self._conversing = False
        self._mic: Microphone | None = None
        self._wake_stt: SpeechToText | None = None
        self._stt: SpeechToText | None = None
        # None: aún no se cargó; False: no hay detector propio (se usa Whisper).
        self._spotter: KeywordSpotter | bool | None = None
        self._tts: TextToSpeech | None = None
        self._tts_lock = threading.Lock()
        self._speak_jobs: list[_SpeakJob] = []
        self._speak_cv = threading.Condition()
        self._generation = 0
        self._interrupt = threading.Event()
        self._synth = ThreadPoolExecutor(max_workers=1, thread_name_prefix="nova-tts")
        self._downloading = False
        threading.Thread(target=self._speak_loop, daemon=True, name="nova-speak").start()

    # ---------- estado ----------

    def state(self) -> str:
        if self.speaking:
            return "hablando"
        if self.transcribing:
            return "transcribiendo"
        if self.loading:
            return "cargando"
        return self.mode

    def _announce(self) -> None:
        self.emit({"type": "voice_state", "state": self.state(), "device": self.stt_device})

    def snapshot(self) -> Event:
        return {
            "type": "voice_state",
            "state": self.state(),
            "device": self.stt_device,
            "settings": self.settings.__dict__.copy(),
        }

    # ---------- comandos ----------

    def configure(self, data: dict[str, Any]) -> None:
        with self._lock:
            old = self.settings
            self.settings = old.updated(data)
            self.matcher = WakeMatcher(self.settings.wake_phrases, self.settings.wake_strict)
            models_changed = (old.wake_model, old.stt_model) != (
                self.settings.wake_model,
                self.settings.stt_model,
            )
            if (old.wake_phrases, old.own_detector) != (
                self.settings.wake_phrases,
                self.settings.own_detector,
            ):
                self._spotter = None
            engine_changed = old.engine != self.settings.engine
            if engine_changed or self._tts is None:
                self._reset_speaker()
            if models_changed:
                self._wake_stt = None
                self._stt = None
                self.stt_device = "sin cargar"
            restart = self._running.is_set() and (
                old.input_device != self.settings.input_device or models_changed
            )
        if restart:
            self.stop_listening()
        if engine_changed:
            # La voz natural pide sus propios modelos: la pantalla de ajustes debe saberlo.
            self.emit(self.models_status())
        self._apply_passive()

    def _apply_passive(self) -> None:
        if self.settings.passive and not self._running.is_set():
            self.start_listening()
        elif not self.settings.passive and self.mode == "pasivo":
            self.stop_listening()

    def start_listening(self, mode: str | None = None) -> bool:
        with self._lock:
            if self._running.is_set():
                if mode is not None:
                    self.mode = mode
                return True
            missing = self._missing_models()
            if missing:
                self.emit(
                    {
                        "type": "voice_error",
                        "kind": "sin_modelos",
                        "message": "Faltan los modelos de voz. Descárgalos en Configuración → Voz.",
                        "missing": missing,
                    }
                )
                return False
            self._running.set()
            self.mode = mode or ("pasivo" if self.settings.passive else "apagado")
            self._listen_thread = threading.Thread(
                target=self._listen_loop, daemon=True, name="nova-listen"
            )
            self._listen_thread.start()
        return True

    def stop_listening(self) -> None:
        self._running.clear()
        thread = self._listen_thread
        if thread is not None and thread is not threading.current_thread():
            thread.join(timeout=3)
        with self._lock:
            self._listen_thread = None
            self.mode = "apagado"
        self._announce()

    def listen_now(self) -> None:
        """Atajo de teclado: graba la orden ya, sin frase de activación."""
        self.stop_speaking()
        with self._lock:
            self._conversing = False
            self._deadline = time.monotonic() + self.settings.listen_timeout
            if not self.start_listening("escuchando"):
                return
        self._play_chime()
        self._announce()

    def cancel(self) -> None:
        self.stop_speaking()
        with self._lock:
            if self.mode == "escuchando":
                self._after_command()
        self._announce()

    def speak(
        self, msg_id: str, text: str, voice: str | None = None, follow_up: bool = False
    ) -> None:
        if not self.c.store.has_kokoro():
            self.emit(
                {
                    "type": "speak_done",
                    "id": msg_id,
                    "ok": False,
                    "message": "Falta la voz de Kokoro; descárgala en Configuración → Voz.",
                }
            )
            return
        with self._speak_cv:
            self._speak_jobs.append(
                _SpeakJob(msg_id, text, voice or self.settings.voice, self._generation, follow_up)
            )
            self._speak_cv.notify()

    def preview(self, voice: str) -> None:
        if voice not in VOICES:
            raise ValueError("voz desconocida")
        self.stop_speaking()
        self.speak(f"muestra-{voice}", PREVIEW_TEXT, voice)

    def stop_speaking(self) -> None:
        with self._speak_cv:
            self._generation += 1
            self._speak_jobs.clear()
        self._interrupt.set()

    def devices(self) -> Event:
        try:
            return {"type": "devices", **self.c.devices()}
        except Exception as exc:  # noqa: BLE001
            return {"type": "devices", "inputs": [], "outputs": [], "error": str(exc)}

    def models_status(self) -> Event:
        status = self.c.store.status(
            self._whisper_models(), natural=self._wants_natural(), spotter=self._wants_spotter()
        )
        return {
            "type": "models",
            **status,
            "natural_installed": natural_installed(),
            "natural_state": self.natural_state(),
        }

    def download_models(self) -> None:
        with self._lock:
            if self._downloading:
                return
            self._downloading = True
        threading.Thread(target=self._download, daemon=True, name="nova-download").start()

    def shutdown(self) -> None:
        self.stop_speaking()
        self.stop_listening()
        self._synth.shutdown(wait=False, cancel_futures=True)

    # ---------- modelos ----------

    def _wants_spotter(self) -> bool:
        return self.settings.own_detector and vosk_installed()

    def _current_spotter(self) -> KeywordSpotter | None:
        """El detector propio, cargado la primera vez que hace falta."""
        with self._lock:
            if self._spotter is None:
                found = (
                    self.c.spotter(self.settings.wake_phrases)
                    if self.settings.own_detector
                    else None
                )
                self._spotter = found if found is not None else False
                log.info("detector propio: %s", "activo" if found else "no, solo Whisper")
            spotter = self._spotter
        return spotter if spotter is not False else None

    def _wants_natural(self) -> bool:
        return self.settings.engine == "chatterbox" and natural_installed()

    def _reset_speaker(self) -> None:
        with self._tts_lock:
            close = getattr(self._tts, "close", None)
            if close:
                close()
            self._tts = None
        # Prepara la voz en segundo plano para que la primera respuesta no espere la carga.
        threading.Thread(target=self._warm_speaker, daemon=True, name="nova-warm").start()

    def _speaker(self) -> TextToSpeech:
        with self._tts_lock:
            if self._tts is None:
                self._tts = self.c.speaker(self.settings.engine)
            return self._tts

    def _warm_speaker(self) -> None:
        try:
            if not self.c.store.has_kokoro():
                return
            tts = self._speaker()
            natural = hasattr(tts, "state")
            if natural:
                self._emit_natural(tts, "cargando")
            warm = getattr(tts, "warm", None)
            if warm:
                warm(self.settings.voice)
            if tts is not self._tts:
                return  # cambiaron de voz mientras cargaba
            self._emit_notices(tts)
            if natural:
                self._emit_natural(tts, tts.state)
        except Exception:  # noqa: BLE001
            log.exception("no pude preparar la voz")

    def _emit_natural(self, tts: object, state: str) -> None:
        if tts is self._tts:
            self.emit({"type": "natural", "state": state})

    def natural_state(self) -> str:
        """`cargando`, `lista` o `apagada`; `apagada` también si se usa la voz ligera."""
        tts = self._tts
        return getattr(tts, "state", "apagada") if self._wants_natural() else "apagada"

    def _emit_notices(self, tts: object) -> None:
        take = getattr(tts, "take_notices", None)
        for notice in take() if take else []:
            self.emit({"type": "voice_error", "kind": "voz", "message": notice})

    def _whisper_models(self) -> list[str]:
        return list(dict.fromkeys([self.settings.wake_model, self.settings.stt_model]))

    def _missing_models(self) -> list[str]:
        store = self.c.store
        missing = [m for m in self._whisper_models() if not store.has_whisper(m)]
        if not store.has_kokoro():
            missing.append("kokoro")
        return missing

    def _download(self) -> None:
        def progress(name: str, done: int, total: int) -> None:
            self.emit({"type": "download", "file": name, "done": done, "total": total})

        try:
            for model in self._whisper_models():
                self.c.store.download_whisper(model, progress)
            self.c.store.download_kokoro(progress)
            if self._wants_natural():
                self.c.store.download_natural(progress)
            if self._wants_spotter():
                self.c.store.download_vosk(progress)
                with self._lock:
                    self._spotter = None
            self._reset_speaker()
            self.emit({**self.models_status(), "type": "models"})
            if self.settings.passive:
                self.start_listening()
        except Exception as exc:  # noqa: BLE001
            log.exception("falló la descarga de modelos")
            self.emit({"type": "voice_error", "kind": "descarga", "message": str(exc)})
        finally:
            with self._lock:
                self._downloading = False

    def _load_models(self) -> None:
        if self._wake_stt is None:
            self._wake_stt = self.c.transcriber(self.settings.wake_model, prefer_gpu=False)
            self._wake_stt.load()
        if self._stt is None:
            if self.settings.stt_model == self.settings.wake_model:
                self._stt = self._wake_stt
            else:
                self._stt = self.c.transcriber(self.settings.stt_model, prefer_gpu=True)
                self._stt.load()
        self.stt_device = self._stt.device

    # ---------- escucha ----------

    def _listen_loop(self) -> None:
        try:
            self.loading = True
            self._announce()
            self._load_models()
            vad = self.c.vad()
            mic = self.c.microphone(self.settings.input_device)
            mic.start()
            self._mic = mic
            note = getattr(mic, "note", None)
            if note:
                self.emit({"type": "voice_error", "kind": "microfono", "message": note})
        except Exception as exc:  # noqa: BLE001
            log.exception("no pude abrir la escucha")
            self.loading = False
            self._running.clear()
            with self._lock:
                self.mode = "apagado"
                self._listen_thread = None
            self.emit({"type": "voice_error", "kind": "microfono", "message": str(exc)})
            self._announce()
            return
        self.loading = False
        with self._lock:
            # Cargar los modelos la primera vez tarda; el tiempo para hablar cuenta desde ahora.
            wait = self.settings.follow_up if self._conversing else self.settings.listen_timeout
            self._deadline = time.monotonic() + wait
        self._announce()

        segmenter = Segmenter(PASSIVE_SEGMENTS)
        current_mode = ""  # fuerza a elegir los cortes del modo actual en la primera vuelta
        try:
            while self._running.is_set():
                with self._lock:
                    mode = self.mode
                    if mode != current_mode and not segmenter.in_speech:
                        segmenter = Segmenter(
                            COMMAND_SEGMENTS if mode == "escuchando" else PASSIVE_SEGMENTS
                        )
                        current_mode = mode
                    if (
                        mode == "escuchando"
                        and not segmenter.in_speech
                        and time.monotonic() > self._deadline
                    ):
                        conversing = self._conversing
                        self.emit({"type": "conversation_end" if conversing else "no_speech"})
                        self._after_command()
                        self._announce()
                        continue
                    if mode == "apagado":
                        # Solo pasa si la escucha pasiva está apagada y no hay orden.
                        self._running.clear()
                        break

                frame = mic.read(0.1)
                if frame is None:
                    continue
                speech = segmenter.push(frame, vad(frame))
                if speech is None:
                    continue
                if current_mode == "escuchando":
                    self._handle_command(speech)
                else:
                    self._handle_passive(speech)
        except Exception as exc:  # noqa: BLE001
            log.exception("la escucha se detuvo por un error")
            self.emit({"type": "voice_error", "kind": "escucha", "message": str(exc)})
        finally:
            mic.stop()
            self._mic = None
            self._running.clear()
            with self._lock:
                self.mode = "apagado"
                self._listen_thread = None
            self._announce()

    def _transcribe(self, stt: SpeechToText, audio: np.ndarray, beam: int) -> str:
        self.transcribing = True
        self._announce()
        try:
            return stt.transcribe(audio, beam_size=beam, prompt=self._prompt())
        finally:
            self.transcribing = False
            self._announce()

    def _prompt(self) -> str:
        return stt_prompt(self.settings.wake_phrases, self.settings.wake_strict)

    def _handle_passive(self, audio: np.ndarray) -> None:
        assert self._wake_stt is not None and self._stt is not None
        head_len = int(WAKE_HEAD_SECONDS * SAMPLE_RATE)
        head = audio[:head_len]
        spotter = self._current_spotter()
        if spotter is not None and not spotter.hears(head):
            return
        heard = self._wake_stt.transcribe(head, beam_size=WAKE_BEAM, prompt=self._prompt())
        if self.settings.wake_strict and looks_like_media(heard):
            return
        match = self.matcher.find(heard)
        if match is None:
            return
        log.info("frase de activación reconocida")
        self.stop_speaking()
        self.emit({"type": "wake"})
        self._play_chime()

        command = match.rest
        if len(audio) > head_len or match.rest:
            full = self._transcribe(self._stt, audio, beam=5)
            again = self.matcher.find(full)
            command = again.rest if again else full if match.rest else ""
        if _has_words(command):
            self.emit({"type": "transcript", "text": command, "wake": True})
            self._announce()
            return
        with self._lock:
            self.mode = "escuchando"
            self._deadline = time.monotonic() + self.settings.listen_timeout
        self._announce()

    def _handle_command(self, audio: np.ndarray) -> None:
        assert self._stt is not None
        text = self._transcribe(self._stt, audio, beam=5)
        with self._lock:
            conversing = self._conversing
            self._after_command()
        if conversing:
            # En el modo conversación también vale empezar con la frase de activación.
            match = self.matcher.find(text)
            if match is not None:
                text = match.rest
            if not _has_words(text) or is_goodbye(text):
                self.emit({"type": "conversation_end"})
                self._announce()
                return
        if _has_words(text):
            self.emit({"type": "transcript", "text": text, "wake": False})
        else:
            self.emit({"type": "no_speech"})
        self._announce()

    def _after_command(self) -> None:
        self._conversing = False
        self.mode = "pasivo" if self.settings.passive else "apagado"

    def _start_follow_up(self) -> None:
        """Modo conversación: después de responder sigue escuchando un rato,
        para que contestes sin repetir la frase de activación."""
        with self._lock:
            seconds = self.settings.follow_up
            if seconds <= 0 or self.mode == "escuchando":
                return
            self._conversing = True
            self._deadline = time.monotonic() + seconds
            if not self.start_listening("escuchando"):
                self._conversing = False
                return
            self.mode = "escuchando"
        self._announce()

    # ---------- habla ----------

    def _play_chime(self) -> None:
        if not self.settings.chime:
            return
        output = self.c.output(self.settings.output_device)
        never = threading.Event()
        threading.Thread(
            target=lambda: _quiet(lambda: output.play(chime(), TTS_RATE, never)),
            daemon=True,
            name="nova-chime",
        ).start()

    def _speak_loop(self) -> None:
        while True:
            with self._speak_cv:
                while not self._speak_jobs:
                    self._speak_cv.wait()
                job = self._speak_jobs.pop(0)
                if job.generation != self._generation:
                    continue
                self._interrupt.clear()
            self._run_job(job)

    def _run_job(self, job: _SpeakJob) -> None:
        chunks = speakable(job.text)
        if not chunks:
            self.emit({"type": "speak_done", "id": job.id, "ok": True, "interrupted": False})
            return
        self.speaking = True
        self._announce()
        self.emit({"type": "speak_start", "id": job.id})
        interrupted = False
        error: str | None = None
        futures: list[Future[np.ndarray]] = []
        try:
            tts = self._speaker()
            speed = self.settings.speed
            futures = [self._synth.submit(tts.synthesize, c, job.voice, speed) for c in chunks]
            output = self.c.output(self.settings.output_device)
            for future in futures:
                if self._interrupt.is_set() or job.generation != self._generation:
                    interrupted = True
                    break
                samples = future.result()
                self._emit_notices(tts)
                if not output.play(samples, TTS_RATE, self._interrupt):
                    interrupted = True
                    break
        except Exception as exc:  # noqa: BLE001
            log.exception("no pude hablar")
            error = str(exc)
        finally:
            for future in futures:
                future.cancel()
            self.speaking = False
            done: Event = {
                "type": "speak_done",
                "id": job.id,
                "ok": error is None,
                "interrupted": interrupted,
            }
            if error:
                done["message"] = error
            self.emit(done)
            self._announce()
        if job.follow_up and error is None and not interrupted:
            with self._speak_cv:
                more = bool(self._speak_jobs)
            if not more:
                self._start_follow_up()


_GOODBYES = ("gracias", "chao", "adios", "hasta luego", "eso es todo", "es todo", "nada mas")
_STILL_ASKING = {"si", "dale", "hazlo", "claro", "ok", "porfa", "favor", "agendalo", "hagale"}


def _plain(text: str) -> str:
    table = str.maketrans("áéíóúüñ", "aeiouun")
    cleaned = "".join(ch if ch.isalnum() else " " for ch in text.lower().translate(table))
    return " ".join(cleaned.split())


def is_goodbye(text: str) -> bool:
    """`True` si en el modo conversación solo dijiste que ya terminaste
    («gracias», «eso es todo», «nada más»). «Sí, gracias» sigue siendo una respuesta."""
    plain = _plain(text)
    words = plain.split()
    if not words or len(words) > 5:
        return False
    if any(w in _STILL_ASKING for w in words):
        return False
    padded = f" {plain} "
    return plain == "nada" or plain == "no" or any(f" {g} " in padded for g in _GOODBYES)


def _has_words(text: str) -> bool:
    return sum(ch.isalnum() for ch in text) >= 2


def _quiet(action: Callable[[], object]) -> None:
    try:
        action()
    except Exception:  # noqa: BLE001
        log.debug("no se pudo sonar el aviso", exc_info=True)
