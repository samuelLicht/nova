# NOVA

Asistente personal de escritorio para Windows 11, al estilo de JARVIS. Funciona
por voz y por texto, lleva la agenda y los recordatorios, recuerda lo que le
cuentas y controla el PC con herramientas validadas. Todo corre en el propio
equipo: el modelo de lenguaje, el reconocimiento de voz y la síntesis de voz son
locales y gratuitos, y nada de lo que dices sale del PC.

> Estado: **fases 1 a 6 completas** y mejoras posteriores en curso. Ver
> [ROADMAP](docs/ROADMAP.md) y [CHANGELOG](CHANGELOG.md).

## Qué hace

### Voz

- Se despierta con «Activación Nova» (u otra frase que elijas) o con un atajo de
  teclado. Un detector pequeño de Vosk revisa primero la frase y solo entonces
  entra Whisper, así gasta menos y no se confunde con la música.
- Entiende la orden con Whisper y responde hablando con Kokoro, o con la voz
  natural opcional de Chatterbox en la GPU.
- Modo conversación: sigue escuchando unos segundos para que contestes sin
  repetir la frase.
- Activación estricta y pausa automática durante llamadas (Discord, Teams, Zoom,
  WhatsApp…), sabiendo solo qué app usa el micrófono.
- Dictado en cualquier app: con Ctrl+Alt+D o diciendo «dicta …», escribe lo que
  dices en la ventana donde estabas.

### Agenda y día a día

- Agenda local con eventos, repeticiones, prioridades y choques; recordatorios
  que se pueden posponer; tareas con fecha límite. Entiende fechas dichas en
  español.
- Google Calendar opcional (OAuth de escritorio con PKCE, credenciales en el
  Administrador de credenciales de Windows), con avisos también en el celular.
- Resumen hablado de la mañana: fecha, agenda, recordatorios, tareas que vencen
  y el clima de donde estás según la ubicación de Windows. Sin ubicación, va sin
  clima.

### Memoria y automatizaciones

- Memoria de largo plazo con búsqueda por palabras y por significado, usando
  embeddings locales. Rechaza contraseñas, claves y números de tarjetas.
- Rutinas de hasta 10 pasos, por nombre o a una hora fija, que también se crean
  hablando.
- Iniciativa propia con reglas que no usan el modelo de IA, con límites de
  silencio, concentración y juego.

### Control del PC

- Abrir apps, páginas, carpetas y proyectos de programación; buscar en Google;
  volumen, controles multimedia, brillo del monitor y bloquear la sesión.
- Ordenar ventanas: maximizar, minimizar, mitad izquierda o derecha, otro
  monitor o dos apps lado a lado.
- Mirar la pantalla cuando se lo pides («¿qué dice este error?») y guardar
  capturas.
- Leer y copiar texto del portapapeles.
- Leer y resumir documentos: PDF, Word, PowerPoint, texto y código.
- Buscar archivos por lo que dicen («el PDF donde hablé de redes») con un índice
  local de tus carpetas permitidas.
- Traducir lo que tienes en pantalla o lo que copiaste, con el modelo local.
- Notas en Markdown, temporizadores y ordenar archivos con vista previa.
- Música con Spotify (Web API con tu propia app de desarrollador) o, sin
  conectarlo, abriendo Spotify o YouTube Music con la búsqueda.

### Rendimiento y app

- Modo juego: detecta tus juegos, suelta el modelo de la GPU, pasa a la voz
  ligera y solo avisa lo importante.
- Recomienda modelos según tu hardware y muestra el consumo del equipo y de NOVA
  en vivo.
- Botón de actualizar: revisa tu repo, baja los cambios, compila la versión
  nueva y abre el instalador.
- Solo actúa cuando se lo pides: las acciones pasan por herramientas con
  validación, las peligrosas piden confirmación y todo queda en el historial.

## Cómo está hecho

| Parte | Tecnología |
| --- | --- |
| App de escritorio | Tauri 2 (Rust) |
| Interfaz | React 19, TypeScript, Tailwind CSS 4, Motion |
| Núcleo | Crate `nova-core`: configuración, SQLite, chat, herramientas, agenda, memoria y rutinas |
| Motor de voz | Python 3.11 a 3.13, FastAPI, faster-whisper, Vosk, Kokoro, Chatterbox, Silero VAD |
| Modelo de lenguaje | Ollama con Qwen 3.5, siempre en tu equipo |
| Clima | Open-Meteo y OpenStreetMap, gratis y sin cuenta |

Detalles en [ARCHITECTURE](docs/ARCHITECTURE.md).

## Requisitos

- Windows 11.
- Rust estable, Visual Studio Build Tools 2022 (escritorio con C++), Node.js 20
  o más nueva, pnpm 10 y Python 3.11 a 3.13 (uv es opcional).
- [Ollama](https://ollama.com) con los modelos locales:

  ```powershell
  ollama pull qwen3.5:9b
  ollama pull qwen3-embedding:0.6b
  ```

- Una GPU NVIDIA ayuda a Whisper y a la voz natural, pero no es obligatoria.

## Instalar y compilar

Desde la carpeta raíz del proyecto (la que tiene `apps` y `services`):

```powershell
git clone https://github.com/samuelLicht/nova.git
cd nova
pnpm install
cd services\voice
uv sync --extra cuda
cd ..\..
pnpm dev     # abre NOVA desde el código
pnpm build   # genera el instalador
```

El instalador queda en `target\release\bundle\nsis`. No está firmado, así que la
primera vez Windows SmartScreen pide tocar **Más información** y luego
**Ejecutar de todas formas**. Los pasos completos, también sin uv, están en
[INSTALLATION](docs/INSTALLATION.md).

## Documentación

- Instalación: [INSTALLATION](docs/INSTALLATION.md)
- Desarrollo: [DEVELOPMENT](docs/DEVELOPMENT.md)
- Pruebas: [TESTING](docs/TESTING.md)
- Seguridad y privacidad: [SECURITY](docs/SECURITY.md)
- Hoja de ruta: [ROADMAP](docs/ROADMAP.md)
- Tareas abiertas: [TASKS](docs/TASKS.md)
- Cambios: [CHANGELOG](CHANGELOG.md)

## Principios

- **Local y gratis.** Solo servicios con plan gratuito permanente; nada de
  pruebas ni créditos.
- **Privada.** La voz, la pantalla, los documentos y la memoria se procesan en
  tu PC. Los secretos van al Administrador de credenciales de Windows.
- **Ligera.** El perfil por defecto deja margen de GPU y RAM para otras apps, y
  el modo juego libera los modelos.
- **Segura.** Solo actúa cuando se lo pides, valida cada herramienta y pide
  confirmación para lo peligroso.

## Licencia

[MIT](LICENSE). Ojo: Kokoro depende de `espeak-ng` (GPL-3); ver
[ARCHITECTURE](docs/ARCHITECTURE.md#licencias-de-terceros).
