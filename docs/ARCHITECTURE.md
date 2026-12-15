# Arquitectura

NOVA tiene tres piezas que corren en el mismo equipo.

```
┌──────────────────────────── Ventana (WebView2) ───────────────────────────┐
│  React + TypeScript: páginas, núcleo animado, estado con zustand          │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ IPC de Tauri (comandos y eventos)
┌───────────────────────────────▼────────────────────────────────────────────┐
│  App Tauri (Rust)                                                          │
│  - bandeja, una sola instancia, inicio con Windows                         │
│  - nova-core: config TOML, SQLite, diagnóstico, motor, chat, herramientas  │
└──────────────┬─────────────────────────────────────────┬───────────────────┘
               │ HTTP + WebSocket en 127.0.0.1           │ HTTP en 127.0.0.1
               │ con token de sesión                     │ (streaming NDJSON)
┌──────────────▼──────────────┐               ┌──────────▼──────────┐
│  Motor de voz (Python)      │               │  Ollama             │
│  nova_voice                 │               │  Qwen 3.5           │
└─────────────────────────────┘               └─────────────────────┘
```

## Reglas de diseño

1. **La interfaz solo habla con Rust.** No abre conexiones de red; la política de
   contenido (CSP) solo permite el canal IPC de Tauri.
2. **Rust es el único cliente del motor y de Ollama.** Así el token, los permisos
   y el historial quedan en un solo lugar.
3. **Toda acción sobre el equipo pasa por una herramienta.** Cada herramienta
   declara sus parámetros, su nivel de riesgo y si necesita confirmación; Rust la
   valida y la anota en `action_log`.
4. **El rendimiento es configurable.** El perfil (bajo, equilibrado, rendimiento)
   decide qué modelos se cargan y cuánto tiempo se quedan en memoria.

## nova-core

| Módulo | Qué hace |
| --- | --- |
| `config` | `config.toml` en la carpeta de datos de la app. Valores por defecto para lo que falte, validación (acento hexadecimal, frases, carpetas absolutas, Ollama solo local) y guardado atómico. |
| `db` | `nova.db` en modo WAL con migraciones numeradas: `action_log`, `conversations` y `messages`. |
| `diagnostics` | CPU, RAM y sistema con `sysinfo`; GPU con `nvidia-smi`. Recomienda modelos según VRAM y RAM. |
| `engine` | Lanza `python -m nova_voice`, espera a que responda `/health`, lo reinicia y lo cierra. |
| `llm` | Cliente de Ollama: `/api/chat` en streaming, estado, modelos instalados y descarga de memoria. Detrás del trait `ChatBackend`, así las pruebas usan un modelo falso. |
| `chats` | Guarda y lee conversaciones y mensajes, con título a partir del primer mensaje. |
| `tools` | Herramientas que el modelo puede pedir: esquema, nivel de riesgo, validación y ejecución a través del trait `Host`. |
| `persona` | Mensaje de sistema con el nombre, la fecha, las carpetas permitidas y las reglas de comportamiento. |
| `when` | Lee fechas y horas en español («mañana a las 6», «el 15 de enero», «en 20 minutos») y duraciones. |
| `recurrence` | Repeticiones como subconjunto de RRULE (diaria o semanal, intervalo, días, cantidad, hasta). |
| `agenda` | Eventos, recordatorios, tareas, avisos pendientes y la cola de cambios para Google, en SQLite (migración 3). Las horas se guardan en UTC. |
| `actions` | Herramientas de la fase 4: agenda, recordatorios, tareas, multimedia, carpetas, proyectos, notas y ordenar archivos. |
| `secrets` | Secretos en el Administrador de credenciales de Windows (`NOVA/<clave>`). |
| `google` | OAuth de escritorio (loopback + PKCE), cliente de Google Calendar y subida de la cola. |
| `memory` | Recuerdos en SQLite (migración 4) con su vector. Búsqueda híbrida: palabras y coseno con embeddings de Ollama (`/api/embed`). Con 12 recuerdos o menos pasan todos al modelo. |
| `routines` | Rutinas: pasos validados como si los pidiera el modelo, horario y días, y ejecución. |
| `proactive` | Reglas de iniciativa con plantillas (sin el modelo), filtro y registro de intervenciones. |
| `smart_tools` | Herramientas de memoria y rutinas para el chat. |
| `presence` | Segundos sin tocar teclado ni ratón (`GetLastInputInfo`), para la regla de descanso. |
| `gaming` | Reconoce un juego de la lista por el nombre de su proceso. |
| `agent` | Un turno completo: guarda el mensaje, habla con el modelo, ejecuta herramientas (hasta 6 rondas), pide confirmación en las peligrosas y emite eventos a la ventana. |

## Un turno de chat

1. La ventana llama `chat_send`. Rust arranca el turno en un hilo aparte; solo
   hay un turno a la vez.
2. El agente arma el mensaje de sistema más los últimos 30 mensajes y llama a
   Ollama con las definiciones de herramientas.
3. El texto llega por partes como eventos `chat-event` (`delta`).
4. Si el modelo pide herramientas, cada una se valida y se ejecuta. Las
   peligrosas emiten `tool_start` con `needs_confirmation` y esperan
   `chat_confirm` hasta 2 minutos; sin respuesta, no se hacen.
5. El resultado vuelve al modelo y se repite hasta que conteste sin pedir más.
6. `chat_cancel` detiene el turno en el siguiente pedazo de texto; lo escrito
   hasta ahí se guarda.

## Agenda y avisos

Un hilo de la app revisa la agenda cada 15 segundos. Cuando toca un aviso (un
evento que empieza según su aviso, o un recordatorio), muestra una notificación
de Windows y, fuera de las horas de silencio, NOVA lo dice en voz alta. Cada aviso
queda en `alerts_fired` para no repetirse. El resumen del día sale una vez al día
a la hora configurada, o al encender el equipo si estaba apagado.

Si Google Calendar está conectado, cada cambio entra a `sync_queue` (varios
cambios del mismo elemento se juntan en uno). El mismo hilo sube la cola cada
minuto o al momento de un cambio. Sin internet se detiene en el primer error y
lo intenta después; un cambio que falla 20 veces se deja. Los recordatorios se
suben como eventos de 15 minutos marcados como libres, con aviso emergente, para
que el celular avise.

## Memoria, rutinas e iniciativa

En cada turno, la app pasa al mensaje de sistema hasta 8 recuerdos: todos si son
pocos, o los más parecidos al mensaje si hay muchos (siempre con hasta 3 de tipo
personal). El parecido mezcla palabras en común y la similitud de los vectores
de `qwen3-embedding:0.6b`, que Ollama carga un momento y suelta a los 2 minutos.
Si el modelo no está descargado, se busca solo por palabras. Los recuerdos nuevos
se indexan en un hilo aparte cada minuto.

El hilo de la agenda también corre las rutinas programadas (hasta 30 minutos
tarde si el PC estaba apagado, una vez por día) y revisa las reglas de
iniciativa. Cada regla arma su mensaje con una plantilla. Antes de hablar pasa
por el filtro: nivel de iniciativa, prioridad baja, modo juego, modo
concentración, máximo por hora, y horas de silencio o juego (solo notificación).
Todo queda en `interventions` con su motivo, y la misma clave nunca se avisa dos
veces. El historial se limpia a los 30 días.

## Modo juego

Cada 30 segundos el hilo de la agenda revisa la lista de procesos. Si aparece un
juego de la configuración, la app suelta de la GPU el modelo de chat y el de
embeddings (`keep_alive: 0` en Ollama), vuelve a configurar el motor de voz con
Kokoro (eso cierra el proceso de Chatterbox y su memoria de video) y emite
`gaming-changed`: el núcleo deja de animarse en las dos ventanas. Las reglas de
iniciativa ven `gaming` y solo dejan pasar lo de prioridad alta como
notificación. Al cerrar el juego todo vuelve a como estaba; los modelos se cargan
de nuevo cuando hacen falta.

## Voz

```
micrófono ─► Silero VAD ─► frase completa
                              │
             Whisper base (CPU) lee los primeros 3,5 s
                              │ ¿dice «Hey Nova» u «Oye Nova»?
                              ▼
        Whisper large-v3-turbo (GPU) transcribe la orden
                              │ evento «transcript»
                              ▼
   Rust: turno de chat (Source::Voz) ─► Ollama y herramientas
                              │ respuesta final
                              ▼
   Chatterbox (GPU), o Kokoro (CPU) de respaldo ─► audífonos
```

- El motor de voz y la app hablan por un WebSocket en `127.0.0.1` con el mismo
  token del motor. Rust usa un cliente `tungstenite` en su propio hilo; los
  pedidos llevan `id` y las respuestas vuelven a quien preguntó.
- Mientras espera la frase, solo corre la detección de voz y, cuando alguien
  habla, Whisper `base` en la CPU. El modelo grande solo se usa para la orden.
- La frase de activación se busca en el texto de Whisper con variantes («Ey»,
  «Oie», «Noba», «Inova»…). Se eligió así y no Vosk porque permite decir la frase y
  la orden de un tirón, funciona igual con «Hey» y «Oye», y se puede probar en CI.
- Las respuestas por voz piden al modelo una o dos frases sin markdown. La voz
  sintetiza la siguiente frase mientras suena la anterior.
- Hay dos motores de voz. «Natural» es Chatterbox multilingüe con el ajuste de
  español latinoamericano: el timbre se toma de una frase que Kokoro dice con la voz
  elegida, así que no se clona la voz de ninguna persona. «Ligera» es Kokoro solo.
  Si Chatterbox no está instalado, no hay CUDA o la GPU se queda sin memoria, el
  motor avisa una vez y responde con Kokoro. Al pasar a «Ligera», Chatterbox suelta
  la VRAM.
- Chatterbox corre en un proceso aparte (`natural_worker.py`), y el motor le pide
  las frases por una tubería. Cargar PyTorch congela por varios segundos al proceso
  que lo carga, porque Windows carga las librerías de la GPU sin soltar el intérprete.
  Así el motor sigue respondiendo a NOVA mientras tanto, y mientras carga las frases
  salen con Kokoro. Cerrar ese proceso libera toda su VRAM.
- Chatterbox carga sus pesos desde la carpeta de modelos, fijados a una revisión
  de Hugging Face y verificados por tamaño. El diccionario chino que su tokenizador
  pide a internet se omite, porque NOVA solo habla español: así la carga no usa la red.
- Si una orden hablada necesita confirmación, NOVA lo dice en voz alta y abre el
  chat: la confirmación siempre es en pantalla.
- El atajo global usa `RegisterHotKey` de Windows (plugin de Tauri): no lee el
  teclado ni toca otros procesos, así que no choca con antitrampas.
- El núcleo es una esfera de hasta 4.500 partículas. La posición de cada una se
  calcula en `lib/particles.ts` (funciones puras, con pruebas) y se dibuja con
  WebGL en puntos con mezcla aditiva, o con canvas 2D si no hay WebGL. Corre a 30
  cuadros por segundo como mucho (15 en reposo), se detiene si la ventana está
  oculta o el núcleo no se ve, y queda quieto con «reducir movimiento».
- El núcleo flotante es una ventana transparente, siempre encima, que no recibe
  el foco; aparece mientras NOVA escucha, piensa o habla.
- Los modelos se guardan en `%LOCALAPPDATA%\NOVA\modelos` (`NOVA_MODELS_DIR` lo
  cambia). Kokoro se verifica con sha256 y tamaño.

## Motor de voz

- Escucha en `127.0.0.1` en un puerto libre que elige Rust.
- Exige `Authorization: Bearer <token>` en HTTP y WebSocket; el token tiene 256
  bits y cambia en cada arranque.
- Rechaza peticiones con cabecera `Origin` (navegadores) y hosts que no sean
  `127.0.0.1` o `localhost`. No expone documentación interactiva.
- Lee su entrada estándar: si la app muere y la cierra, el motor termina.

## Modelos previstos para el equipo de Samuel

| Pieza | Modelo | Memoria aproximada |
| --- | --- | --- |
| Lenguaje | `qwen3.5:9b` en Ollama | 6,6 GB de VRAM |
| Voz a texto | faster-whisper `large-v3-turbo` en CUDA | 1,5 GB de VRAM |
| Texto a voz natural | Chatterbox multilingüe (español latinoamericano) | unos 3 GB de VRAM |
| Texto a voz ligera | Kokoro-82M | CPU |
| Detección de voz | Silero VAD | CPU |
| Palabra de activación | faster-whisper `base` | 150 MB, CPU |

Con 12 GB de VRAM y la voz ligera quedan unos 4 GB libres; con la voz natural
queda poco margen mientras el modelo de lenguaje está cargado (Ollama lo suelta a
los 5 minutos sin uso). El modo juego descarga el modelo de lenguaje y el de voz a
texto, y lo prudente al jugar es usar la voz ligera.

## Licencias de terceros

Kokoro usa `phonemizer` y `espeak-ng`, que tienen licencia GPL-3. Para usar NOVA
en tu equipo no cambia nada; si algún día se distribuye un instalador, el motor de
voz tiene que respetar esa licencia (o cambiar de fonemizador).

Chatterbox y sus modelos tienen licencia MIT. Cada audio que genera lleva una
marca de agua inaudible (PerTh, de Resemble AI) que permite reconocerlo como voz
sintética; no afecta cómo suena.

## Datos

En Windows, todo vive en `%APPDATA%\dev.samuellicht.nova\`:

- `config.toml`
- `nova.db`
- `logs\engine.log`
