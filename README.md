# NOVA

Asistente personal de escritorio para Windows 11. Funciona por voz y por texto,
organiza la agenda y los recordatorios, y controla el equipo con herramientas
validadas. Todo corre en el propio PC: el modelo de lenguaje, el reconocimiento
de voz y la síntesis de voz son locales y gratuitos.

> Estado: **fase 3 de 6** (voz). Ver [ROADMAP](docs/ROADMAP.md).

## Qué hace hoy

- Abre una ventana oscura con el núcleo animado de NOVA y vive en la bandeja.
- Conversa por texto con un modelo local (Qwen 3.5 en Ollama), con respuestas en
  vivo e historial de conversaciones.
- Escucha «Activación Nova» u otra frase que elijas (o un atajo de teclado), entiende la orden con
  Whisper y responde hablando con Kokoro. Un núcleo flotante muestra si escucha,
  piensa o habla.
- Usa herramientas validadas: hora y fecha, estado del equipo, buscar y abrir
  archivos en tus carpetas permitidas, abrir apps y páginas, buscar en Google,
  volumen y cerrar apps (esto último solo con tu permiso). Solo actúa cuando se
  lo pides.
- Lee el hardware y recomienda qué modelos usar sin saturar la GPU.
- Arranca y supervisa el motor local de voz (un servicio Python que solo escucha
  en `127.0.0.1` y exige un token por sesión).
- Muestra el consumo del equipo y de la propia NOVA cada 2 segundos.
- Guarda la configuración en un archivo TOML y anota cada acción en SQLite.
- Permite elegir el color de acento, la voz, las frases para despertarla, las
  carpetas permitidas, el perfil de rendimiento y el inicio con Windows.

## Cómo está hecho

| Parte | Tecnología |
| --- | --- |
| App de escritorio | Tauri 2 (Rust) |
| Interfaz | React 19, TypeScript, Tailwind CSS 4, Motion |
| Núcleo | Crate `nova-core`: configuración, SQLite, diagnóstico, motor, chat y herramientas |
| Motor de voz | Python 3.11 a 3.13, FastAPI, faster-whisper, Kokoro, Silero VAD |
| Modelo de lenguaje | Ollama con Qwen 3.5, siempre en tu equipo |

Detalles en [ARCHITECTURE](docs/ARCHITECTURE.md).

## Empezar

- Instalación para usarla: [INSTALLATION](docs/INSTALLATION.md)
- Desarrollo: [DEVELOPMENT](docs/DEVELOPMENT.md)
- Pruebas: [TESTING](docs/TESTING.md)
- Seguridad: [SECURITY](docs/SECURITY.md)
- Tareas abiertas: [TASKS](docs/TASKS.md)
- Cambios: [CHANGELOG](CHANGELOG.md)

## Principios

- **Local y gratis.** Solo servicios con plan gratuito permanente; nada de pruebas
  ni créditos.
- **Ligera.** El perfil por defecto deja margen de GPU y RAM para otras apps, y el
  modo juego libera los modelos.
- **Segura.** Las acciones pasan por herramientas con validación, las peligrosas
  piden confirmación y todo queda en el historial.

## Licencia

Por definir. Ojo: Kokoro depende de `espeak-ng` (GPL-3); ver
[ARCHITECTURE](docs/ARCHITECTURE.md#licencias-de-terceros).
