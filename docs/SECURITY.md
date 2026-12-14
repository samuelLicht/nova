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

## Lo que llega con las herramientas (fase 2)

- Cada herramienta declara un nivel de riesgo: lectura, cambio reversible o
  cambio peligroso.
- Las peligrosas (borrar, apagar, cerrar procesos, enviar mensajes) siempre piden
  confirmación en la interfaz, aunque la orden venga por voz.
- El modelo nunca ejecuta comandos de consola libres: solo herramientas con
  parámetros validados.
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
