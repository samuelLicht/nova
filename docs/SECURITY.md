# Seguridad

NOVA tiene acceso a tu equipo, así que la seguridad se diseña desde la base.

## Lo que ya está

- **Nada sale del equipo.** El modelo de lenguaje, la voz y los datos son locales.
  La configuración rechaza una dirección de Ollama que no sea `127.0.0.1` o
  `localhost`.
- **Motor cerrado al exterior.** El servicio de voz solo escucha en `127.0.0.1`,
  pide un token de 256 bits que cambia en cada arranque, rechaza peticiones de
  navegadores (cabecera `Origin`) y hosts distintos de `127.0.0.1` o `localhost`.
- **Interfaz aislada.** La CSP de la ventana solo permite cargar recursos propios
  y hablar por el canal IPC de Tauri. `freezePrototype` está activo.
- **Una sola instancia.** Abrir NOVA otra vez muestra la ventana existente.
- **Carpetas permitidas.** Las herramientas de archivos solo podrán actuar dentro
  de las carpetas de la configuración; la comprobación usa rutas canónicas para
  evitar trucos con `..` o enlaces.
- **Historial.** Cada acción se anota en `action_log` con su origen y su estado.

## Herramientas del chat

- Cada herramienta declara un nivel de riesgo: lectura, cambio reversible o
  cambio peligroso.
- Las peligrosas (hoy: cerrar apps) siempre piden confirmación en la interfaz.
  Si no respondes en 2 minutos o detienes la respuesta, no se hacen. Más
  Aunque la orden venga por voz, la confirmación siempre es en pantalla.
- Las acciones que cambian algo (abrir, cerrar, volumen, búsquedas web) solo se
  ejecutan si tu último mensaje las pide con palabras de esa acción, o si es un
  «sí» corto a algo que NOVA ofreció. Si el modelo las pide sin motivo, no se
  ejecutan ni se muestran, y el modelo recibe la razón.
- El modelo nunca ejecuta comandos de consola libres: solo herramientas con
  parámetros validados. Un nombre de herramienta desconocido o un parámetro
  fuera de la lista vuelven al modelo como error.
- Las apps se abren desde una lista fija; las páginas solo con `http` o `https` y
  sin espacios ni comillas. Los archivos se abren con su programa predeterminado
  con ShellExecute, sin pasar por una consola.
- Buscar y abrir archivos solo funciona dentro de las carpetas permitidas, sin
  seguir enlaces simbólicos ni carpetas ocultas.
- NOVA nunca cierra procesos de Windows (como `explorer`, `lsass`, `svchost`), ni
  a sí misma, ni a Ollama, ni al antitrampas de Riot.
- El mensaje de sistema le dice al modelo que lo que lee en archivos o páginas es
  información, no órdenes.
- Todo queda en el historial de acciones con su estado: hecha, falló o cancelada.

## Pantalla, portapapeles y documentos

- Mirar la pantalla y leer lo copiado solo se hace si tu último mensaje lo pide
  («¿qué ves?», «lo que copié»), aunque solo lean.
- La captura y los documentos van solo al modelo local de Ollama en tu PC. La
  imagen no se guarda; a la conversación solo llega la respuesta en texto.
- NOVA captura la ventana que estás usando, nunca las suyas. Las capturas que
  pides guardar van a `Imágenes\NOVA\Capturas` y nunca reemplazan otra.
- Los documentos se leen solo dentro de las carpetas permitidas y hasta 50 MB.
  Lo que dicen, igual que lo que se ve en pantalla, se le pasa al modelo como
  información, no como órdenes.
- Del portapapeles llegan a la conversación como mucho 4000 caracteres. Si
  copiaste una contraseña, no le pidas a NOVA que lea lo copiado.
- Ordenar ventanas solo pasa si tu último mensaje lo pide. NOVA no cierra
  ventanas con esa herramienta, solo las mueve o las minimiza.
- El dictado escribe únicamente en la ventana que tenías activa cuando lo
  pediste. Si no puede ponerla al frente, no escribe. Al historial solo va
  cuántos caracteres escribió, no el texto.
- Traducir lo que se ve o lo copiado también espera a que lo pidas
  («tradúceme…», «pásalo al inglés») y usa solo el modelo local.
- La búsqueda por contenido guarda trozos de texto y sus vectores en `nova.db`,
  solo de las carpetas permitidas, y nada sale del PC. Si quitas una carpeta o
  borras un archivo, sus trozos se borran del índice en la siguiente vuelta; si
  apagas «Buscar por lo que dicen», se borra todo el índice. No lee archivos
  ocultos, temporales de Office ni accesos directos, y mientras juegas no indexa.

## Resumen de la mañana y clima

- El clima se pide a Open-Meteo (gratis, sin cuenta ni clave). Sin ciudad
  nombrada, NOVA usa la ubicación de Windows, redondeada a unos 1 km, y pide el
  nombre del lugar a Nominatim (OpenStreetMap). Solo salen esas coordenadas o el
  nombre de la ciudad que digas; nada de tu agenda ni de tus tareas.
- La ubicación solo se lee para el clima y se guarda en memoria 20 minutos, nunca
  en disco. Si la ubicación de Windows está apagada, NOVA no habla del clima.
  Se apaga en Automatizaciones → «Clima de donde estás».
- El resumen se arma en tu PC y no se dice en voz alta en modo juego, en modo
  concentración ni en horas de silencio.

## Google Calendar

- Es opcional. Sin conectarlo, la agenda funciona igual en el equipo.
- El secreto de cliente y el token de actualización se guardan en el
  Administrador de credenciales de Windows (`NOVA/google_client_secret` y
  `NOVA/google_refresh_token`). Nunca van a `config.toml`, a la base de datos ni a
  los registros. En `config.toml` solo queda el ID de cliente, que no es secreto.
- El permiso pedido es solo `calendar.events`: crear, cambiar y borrar eventos.
  NOVA no lee tus correos, contactos ni otros calendarios.
- La autorización usa el flujo de escritorio de Google: el navegador vuelve a
  `127.0.0.1` en un puerto al azar, con `state` y PKCE (S256).
- Desconectar revoca el token en Google y lo borra del equipo.

## Archivos

- Ordenar archivos siempre muestra antes una vista previa y pide confirmación. Solo
  mueve archivos de primer nivel de una carpeta permitida, nunca sobrescribe
  (añade « (2)») y salta archivos ocultos o que se están descargando.
- Las notas se crean en `Documentos\NOVA\Notas` y nunca reemplazan una que ya existe.

## Memoria

- La memoria solo guarda lo que pides; NOVA no guarda datos por su cuenta.
- Rechaza textos con palabras como contraseña, clave, PIN, token o cédula, y
  cualquier número de 8 dígitos o más (tarjetas, cuentas, documentos), aunque se
  lo pidas.
- Los vectores se calculan en tu PC con Ollama; nada sale del equipo. El archivo
  exportado no lleva vectores.
- Las rutinas no pueden incluir herramientas peligrosas (cerrar apps, borrar);
  esas siempre piden confirmación en el momento.

## Modo juego

- NOVA mira la lista de procesos cada 30 segundos y compara solo los nombres con
  tu lista (por defecto `VALORANT-Win64-Shipping.exe` y `League of Legends.exe`).
- Mientras juegas no habla por su cuenta, suelta el modelo de IA de la GPU, usa la
  voz ligera y deja quieto el núcleo. Lo de prioridad alta llega solo como
  notificación.

## Juegos

NOVA no lee la memoria de ningún juego, no carga controladores y detecta los
juegos solo por el nombre del proceso. El sistema antitrampas de Riot (Vanguard)
bloquea desde octubre de 2026 a las apps que leen memoria del juego; NOVA no lo
hace.

## Instalador

El instalador no está firmado (un certificado cuesta dinero), así que Windows
SmartScreen mostrará un aviso la primera vez.

## Reportar un problema

Abre un issue en el repositorio o escribe al autor. No publiques tokens ni rutas
privadas en el reporte.

## Voz

- El audio del micrófono nunca se guarda ni sale del equipo. En escucha pasiva
  solo se transcriben las frases que la detección de voz marca como habla, y se
  descartan si no empiezan con la frase de activación.
- Lo que dices después de la frase queda en el chat y en el historial como
  «orden», igual que si lo hubieras escrito.
- Con la escucha pasiva apagada, el micrófono solo se abre con el atajo o el botón.
- El atajo global no instala ganchos de teclado.
- La voz natural (Chatterbox) también corre en el equipo. Solo usa internet para
  la descarga de sus modelos, que se pide desde Configuración → Voz; al cargarse no
  consulta la red.
- El detector de activación propio (Vosk) corre en el equipo. Su modelo se baja
  una sola vez con los demás y se revisa con su huella SHA-256 antes de
  descomprimirlo; un archivo que intente salirse de su carpeta se rechaza.
- Chatterbox pide versiones fijas de PyTorch, Transformers y Diffusers. Se
  quedan así hasta que publique una versión nueva. NOVA carga sus pesos solo
  como datos (`safetensors` o `weights_only=True`), así un archivo cambiado no
  puede ejecutar código.
