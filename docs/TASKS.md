# Tareas

## Fase 1

- [x] Workspace de Cargo, pnpm y servicio Python
- [x] Configuración TOML con validación y guardado atómico
- [x] SQLite con migraciones e historial de acciones
- [x] Diagnóstico de hardware y recomendación de modelos
- [x] Motor local con token, salud y cierre seguro
- [x] Bandeja, una sola instancia, inicio con Windows
- [x] Interfaz: inicio, rendimiento, historial, configuración
- [x] Ícono
- [x] Documentación y CI
- [x] Probar en Windows 11 (lo hizo Samuel el 14 de diciembre de 2026)

## Fase 2

- [x] Cliente de Ollama en Rust con streaming
- [x] Conversaciones guardadas en SQLite
- [x] Personalidad de NOVA (mensaje de sistema)
- [x] Registro de herramientas: definición, validación de parámetros, niveles de riesgo
- [x] Confirmación en la interfaz para acciones peligrosas
- [x] Primeras herramientas: hora y fecha, estado del equipo, buscar y abrir archivos, abrir apps, abrir páginas, buscar en Google, cerrar apps
- [x] Página de chat
- [x] Probar con Ollama y `qwen3.5:9b` en Windows 11 (lo hizo Samuel el 14 de diciembre de 2026)
- [x] No ejecutar acciones que nadie pidió (lo encontró Samuel al probar)

## Fase 3

- [x] Detección de voz (Silero) y cortes de frases
- [x] Frase de activación con Whisper `base` y variantes de escritura
- [x] Voz a texto con Whisper `large-v3-turbo` en GPU, con respaldo en CPU
- [x] Texto a voz con Kokoro y muestras de Dora, Alex y Santa
- [x] Descarga de modelos con verificación de sha256
- [x] Canal WebSocket entre la app y el motor
- [x] Turnos de chat por voz y respuesta hablada
- [x] Atajo global y núcleo flotante
- [x] Estados del núcleo
- [x] Volumen del sistema
- [x] Configuración → Voz
- [x] Abrir audífonos USB por WASAPI, MME o DirectSound, con cambio de frecuencia
- [x] Voz natural con Chatterbox (español latinoamericano) y Kokoro de respaldo
- [ ] Probar la voz natural en la GPU de Samuel
- [ ] Probar en Windows 11 con micrófono y audífonos (lo hace Samuel)

## Fase 4

- [x] Agenda local: crear, cambiar y borrar eventos, repeticiones, prioridades y choques de horario
- [x] Fechas dichas en español («mañana a las 6», «el jueves en la tarde», «en 20 minutos»)
- [x] «Mejor a las siete» cambia el último evento en vez de crear otro
- [x] Recordatorios únicos y recurrentes, con posponer
- [x] Tareas con prioridad y fecha límite
- [x] Avisos con notificación de Windows y voz, horas de silencio y resumen del día
- [x] Herramientas: multimedia, abrir carpetas y proyectos, notas, temporizador, ordenar archivos con vista previa
- [x] Google Calendar: OAuth de escritorio con PKCE, cola sin conexión y avisos al celular
- [x] Páginas de Agenda, Recordatorios e Integraciones
- [ ] Conectar Google Calendar con su cuenta (necesita su cliente OAuth)
- [ ] Probar en Windows 11 (lo hace Samuel)

## Fase 5

- [x] Memoria de largo plazo: guardar, buscar, editar, exportar, importar y olvidar, por chat o en la página
- [x] Búsqueda por significado con embeddings locales (`qwen3-embedding:0.6b` en Ollama) y por palabras si no está
- [x] Nunca guarda contraseñas, claves, PIN ni números de tarjetas o documentos
- [x] Rutinas con varios pasos, por voz («inicia mi rutina de estudio») o a una hora fija
- [x] Iniciativa propia con reglas: antes de un evento, descanso, pendientes, retomar tareas, choques de mañana y mensajes programados
- [x] Filtros: nivel de iniciativa, modo concentración, modo juego manual, horas de silencio, máximo por hora y sin repetir avisos
- [x] Historial de lo que dijo, solo notificó u omitió, y por qué
- [x] Páginas de Memoria y Automatizaciones
- [ ] Probar en Windows 11 (lo hace Samuel)

## Fase 6

- [x] Modo juego: detecta juegos configurables por el nombre del proceso, sin tocar el antitrampas
- [x] Al jugar: suelta el modelo de IA y la voz natural de la GPU, núcleo quieto y solo avisos de prioridad alta
- [x] Consumo real de NOVA: cuenta también la vista web (WebView2) y el proceso de la voz natural
- [x] Exportar la memoria a `Documentos\NOVA`
- [x] Prueba de rendimiento: buscar entre 1000 recuerdos con vectores reales
- [x] Instalador NSIS para el usuario, con copia del motor de voz
- [ ] Probar el instalador y el modo juego en Windows 11 (lo hace Samuel)

## Más adelante

- [ ] Elegir licencia del proyecto
- [ ] Datos que faltan: juegos para el modo juego, horario de silencio, hora del resumen de la mañana, rutinas
