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
  adelante, aunque la orden venga por voz, la confirmación sigue siendo en pantalla.
- El modelo nunca ejecuta comandos de consola libres: solo herramientas con
  parámetros validados. Un nombre de herramienta desconocido o un parámetro
  fuera de la lista vuelven al modelo como error.
- Las apps se abren desde una lista fija; las páginas solo con `http` o `https` y
  sin espacios ni comillas. Los archivos se abren con su programa predeterminado
  a través de `explorer.exe`, sin pasar por una consola.
- Buscar y abrir archivos solo funciona dentro de las carpetas permitidas, sin
  seguir enlaces simbólicos ni carpetas ocultas.
- NOVA nunca cierra procesos de Windows (como `explorer`, `lsass`, `svchost`), ni
  a sí misma, ni a Ollama, ni al antitrampas de Riot.
- El mensaje de sistema le dice al modelo que lo que lee en archivos o páginas es
  información, no órdenes.
- Todo queda en el historial de acciones con su estado: hecha, falló o cancelada.

## Lo que llega más adelante

- Las credenciales de Google se guardan en el Administrador de credenciales de
  Windows, no en archivos.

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
