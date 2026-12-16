# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el
proyecto usa [versionado semántico](https://semver.org/lang/es/).

## [Sin publicar]

### Añadido

- Configuración → Actualizaciones: «Buscar actualización» revisa tu repo en
  GitHub y «Actualizar» baja los cambios a tu carpeta, compila la versión nueva
  y abre el instalador. Todo queda privado, en tu PC.
- NOVA mira tu pantalla cuando se lo pides («¿qué ves?», «¿qué dice este
  error?») con el modelo local. En Configuración → «Modelo para ver la
  pantalla» puedes elegir otro si el de la conversación no ve imágenes.
- Más control del PC: guardar capturas en Imágenes\NOVA\Capturas, bloquear la
  sesión, subir o bajar el brillo del monitor (DDC/CI) y leer o copiar texto
  del portapapeles.
- Leer y resumir documentos de tus carpetas permitidas: PDF, Word (.docx),
  PowerPoint (.pptx) y archivos de texto o código. Los largos se resumen por
  partes.
- Ordenar ventanas por voz o chat: maximizar, minimizar, restaurar, mandar a
  la mitad izquierda o derecha, pasar al otro monitor, poner dos apps lado a
  lado o minimizar todo.
- Dictar en cualquier app: con Ctrl+Alt+D (se cambia en Configuración → Voz) o
  diciendo «dicta …», NOVA escribe lo que dices en la ventana donde estabas.
- Resumen hablado de la mañana: la primera vez que usas el PC después de las 6
  (hasta el mediodía) NOVA te dice la fecha, lo que tienes en la agenda,
  recordatorios, tareas que vencen y el clima de donde estás, según la
  ubicación de Windows (sin ubicación, va sin clima). Se ajusta o se prueba en
  Automatizaciones. El clima viene de Open-Meteo y el nombre del lugar de
  OpenStreetMap, gratis y sin cuenta.
- Detector de activación propio: un modelo pequeño de Vosk corre en tu PC y
  revisa primero si sonó la frase; solo entonces se despierta Whisper. Se apaga
  en Configuración → Voz.
- Buscar archivos por lo que dicen: «el PDF donde hablé de redes». NOVA lee
  poco a poco los documentos de tus carpetas permitidas cuando el PC está
  tranquilo y guarda un índice local. Se apaga en Configuración → Carpetas
  permitidas.
- Traducir lo que tienes en pantalla o lo que copiaste, al idioma que digas
  (español si no dices otro), con el modelo local.

- Estructura del proyecto: workspace de Cargo, workspace de pnpm y servicio Python.
- `nova-core`: configuración TOML con validación y guardado atómico, base SQLite
  con migraciones e historial de acciones, diagnóstico de hardware con
  recomendación de modelos, y gestión del motor local (arranque, salud, parada).
- Motor de voz `nova_voice`: servidor local con token, `/health` y WebSocket de
  control. Se cierra solo si la app se cierra.
- App de escritorio con Tauri 2: bandeja del sistema, una sola instancia, inicio
  con Windows, ventana que se oculta al cerrar.
- Interfaz: inicio con el núcleo higanbana, rendimiento en vivo, historial de
  acciones, configuración y avance de las secciones de las próximas fases.
- Ícono de la app.
- Documentación inicial y CI.
- Chat con el modelo local por Ollama: respuestas en vivo, se pueden detener, y
  las conversaciones quedan guardadas en SQLite.
- Personalidad de NOVA: español, de tú, corto y honesto sobre lo que aún no sabe hacer.
- Herramientas con validación y niveles de riesgo: fecha y hora, estado del
  equipo, buscar y abrir archivos en carpetas permitidas, abrir apps de una lista,
  abrir páginas, buscar en Google y cerrar apps (esta última pide permiso).
- Página de chat con lista de conversaciones, avisos de herramientas, tarjeta de
  confirmación y pasos para instalar Ollama si falta.
- Configuración del modelo de IA: elegir otro modelo y la opción de pensar antes
  de responder.

- Voz: «Hey Nova» u «Oye Nova» la despiertan, también en una sola frase
  («Oye Nova, ¿qué hora es?»). Detección de voz con Silero, frase de activación
  con Whisper `base` en CPU y órdenes con Whisper `large-v3-turbo` en la GPU (pasa
  a la CPU si falta CUDA).
- NOVA responde hablando con Kokoro (Dora, Alex o Santa), con velocidad
  ajustable, y lee en voz alta cualquier respuesta del chat.
- Atajo global (Ctrl+Shift+Space por defecto) para hablarle, cancelar o callarla.
- Núcleo flotante en la esquina mientras escucha, piensa o habla, y estados del
  núcleo: activándose, escuchando, pensando, hablando, ejecutando, esperando
  confirmación y error.
- Lo que dices por voz aparece en el chat y sigue la conversación abierta. Si una
  orden hablada necesita permiso, NOVA lo pide en la pantalla.
- Herramienta de volumen: consultar, subir, bajar, fijar y silenciar.
- Configuración → Voz: micrófono y salida, voz con muestra, velocidad, atajo,
  modelo para entender y descarga de los modelos (unos 2,1 GB, una sola vez).
- Para pruebas sin micrófono: `NOVA_FAKE_MIC` y `NOVA_FAKE_SPEAKER`.
- Voz natural opcional con Chatterbox (MIT) en español latinoamericano, en la GPU.
  Se elige en Configuración → Voz («Natural» o «Ligera»), sus modelos se descargan
  desde la app y, si falla o falta memoria, NOVA sigue con Kokoro y lo avisa.

- Agenda local (fase 4): eventos con repetición, prioridad, aviso y detección de
  choques; recordatorios únicos o recurrentes que se pueden posponer; tareas con
  fecha límite. Entiende fechas dichas en español y «mejor a las siete» cambia el
  último evento en vez de duplicarlo.
- Avisos con notificación de Windows y voz, horas de silencio y resumen del día.
- Herramientas nuevas: controles multimedia, abrir carpetas y proyectos de
  programación (en VS Code), notas en Markdown, temporizador y ordenar archivos
  por tipo o por mes con vista previa y confirmación.
- Google Calendar opcional: conexión OAuth de escritorio con PKCE, el secreto y el
  token en el Administrador de credenciales de Windows, cola de cambios sin
  conexión, y los avisos llegan también al celular.
- Páginas de Agenda, Recordatorios y tareas, e Integraciones.

- Memoria de largo plazo (fase 5): recuerdos con tipo, búsqueda híbrida por
  palabras y por significado con embeddings locales, exportar e importar en JSON,
  y filtro que rechaza contraseñas, claves y números de documentos o tarjetas.
- Herramientas `memoria_guardar`, `memoria_buscar`, `memoria_olvidar`,
  `rutina_ejecutar` y `rutina_listar`. Los recuerdos que vienen al caso entran en
  el mensaje de sistema de cada turno.
- Rutinas con hasta 10 pasos, por nombre o a una hora y días fijos. Las
  herramientas peligrosas no pueden ir en una rutina.
- Iniciativa propia con reglas evaluadas sin el modelo de IA, filtros de nivel,
  concentración, juego, silencio y máximo por hora, e historial de intervenciones.
- Páginas de Memoria y Automatizaciones.

- Modo juego (fase 6): detecta tus juegos por el nombre del proceso cada 30
  segundos; mientras juegas suelta el modelo de IA de la GPU, pasa a la voz ligera,
  deja quieto el núcleo y solo notifica lo de prioridad alta. Se puede poner a mano.
- El instalador trae una copia del motor de voz para usar NOVA sin el código.
- Modo conversación: después de responder por voz, NOVA sigue escuchando unos
  segundos (8 por defecto) para que contestes sin repetir «hey Nova». «Gracias» o
  «eso es todo» lo terminan. Se cambia en Configuración → Voz.
- Activación estricta (encendida de fábrica): la frase tiene que abrir lo que se
  dice y sonar clara, y NOVA ignora lo que Whisper marca como música o video.
- Al pedir permiso, NOVA dice qué va a tocar y qué puede pasar en cada acción.
- Crear rutinas hablando («crea la rutina estudio que pause la música y abra VS
  Code a las 11:15»): entiende música, abrir apps o páginas, temporizador y
  volumen, y dice qué pasos no sabe poner.
- Pausa en llamadas (encendida de fábrica): mientras Discord, Teams, Zoom,
  WhatsApp u otra app de la lista usa el micrófono, NOVA no escucha la frase de
  activación ni sigue escuchando después de responder. Se sabe por el registro
  de uso del micrófono de Windows, sin escuchar la llamada.
- Pausar la escucha a mano: botón en el inicio, casilla en el icono de la
  bandeja y atajo Ctrl+Alt+N. El atajo para hablarle sigue funcionando.
- Poner música («ponme música de Francesc Limon»): con Spotify conectado en
  Integraciones (Web API con PKCE, app de desarrollador propia, cuenta Premium)
  la busca y la pone; si Spotify está cerrado lo abre y espera. Sin conectar,
  abre Spotify o YouTube Music con la búsqueda.

### Cambiado

- Motor de voz: dependencias al día. FastAPI y Starlette pasan a versiones sin
  fallos conocidos y ya no se instala Gradio, que Chatterbox solo usa en sus
  demos.
- La frase de activación de fábrica ahora es «Activación Nova»: «Hey Nova» salía
  sola en TikTok y videos. Si seguías con las frases de fábrica, cambian solas;
  si pusiste las tuyas, se quedan. En modo estricto Whisper ya no recibe la frase
  como pista, solo el nombre, para que no la «oiga» en audios confusos.
- El consumo de NOVA en Rendimiento ahora suma la vista web y la voz natural.
- Exportar la memoria la guarda en `Documentos\NOVA`.

- El núcleo ahora es una esfera de partículas brillantes en el color de acento,
  en la app y en el núcleo flotante. Late al hablar, gira más rápido al pensar y se
  tiñe de ámbar si necesita confirmación o algo falla. Usa WebGL (canvas 2D si no
  hay), como mucho 30 cuadros por segundo (15 en reposo) y se detiene cuando no se ve.

- El historial muestra los nombres de las herramientas y sus parámetros.
- NOVA solo ejecuta acciones que cambian algo (abrir, cerrar, volumen, búsquedas
  web) si tu último mensaje las pide. Antes podía abrir el navegador ante una
  pregunta.
- Al recomendar apps o servicios, NOVA da primero opciones gratis y avisa cuando
  algo es de pago.

### Corregido

- El detector de activación propio a veces se comía la frase dicha bajito o
  rápido: ahora revisa varias lecturas de Vosk antes de descartarla. En modo
  estricto también vale «Olle Nova», como Whisper suele escribir «Oye Nova».
- Agenda: el modelo copiaba la fecha de ejemplo de la herramienta y «hoy a la
  1:30» quedaba para otro día. Ahora pasa la fecha con tus palabras y, si manda
  una fecha exacta que no dijiste, NOVA se la devuelve para que la corrija.

- Windows: los enlaces y carpetas se abren con el programa predeterminado del
  sistema y no con explorer.exe, que cortaba las direcciones largas (como la de
  conectar Spotify o Google) y abría Documentos. Mientras se conecta Spotify, el
  panel deja copiar el enlace por si el navegador no se abre.
- «Olvidar» ya no borra un recuerdo que solo se parece al pedido: pregunta si
  es ese.
- NOVA a veces decía «He creado el evento» sin llamar la herramienta. Ahora, si
  dice que hizo algo sin hacerlo, ese texto se quita y se le pide que lo haga de
  verdad.
- «Acuérdame en un minuto…» y las respuestas a una pregunta de NOVA («¿cómo se
  llama?» → «gimnasio») ya no se cancelan como acciones que nadie pidió.
- Cambiar un evento lo encuentra aunque digas «mi cita del gimnasio», sin
  importar tildes; si no existe, NOVA ve la lista de próximos eventos y lo crea.
- El motor de voz dejaba de responder mientras cargaba la voz natural: ahora
  Chatterbox carga en un proceso aparte y, mientras tanto, NOVA habla con Kokoro.
  Configuración → Voz muestra si la voz natural está cargando o lista.
- En Windows, un puerto cerrado de Ollama se reporta como «Ollama no está abierto».
- El motor de voz incluye `websockets`; sin esa biblioteca el canal con la app no abría.
