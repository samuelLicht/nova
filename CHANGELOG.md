# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el
proyecto usa [versionado semántico](https://semver.org/lang/es/).

## [Sin publicar]

### Añadido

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

### Cambiado

- El historial muestra los nombres de las herramientas y sus parámetros.
