# Pruebas

## Automáticas

| Parte | Comando | Qué cubre |
| --- | --- | --- |
| Rust | `cargo test --workspace` | Configuración (carga, guardado, validación, carpetas permitidas), base de datos (migraciones, historial, conversaciones), diagnóstico (lectura de `nvidia-smi`, recomendaciones), motor (token, puertos, búsqueda de Python), lectura del streaming de Ollama, herramientas (validación, carpetas permitidas, procesos protegidos), turnos de chat con un modelo falso (rondas de herramientas, confirmación, límite de rondas, errores) y la espera de confirmaciones |
| Python | `uv run pytest` en `services/voice` | Token obligatorio, rechazo de navegadores y hosts ajenos, WebSocket, arranque y cierre del proceso |
| Interfaz | `pnpm test` | Contraste y paleta del acento, saludos y fechas en la zona horaria, markdown de las respuestas, armado de la conversación a partir de eventos y de lo guardado |

La CI corre todo en cada push a `main` y además compila la app en Windows.

## Manual (Windows 11)

Después de `pnpm dev`:

1. La ventana abre en Inicio con el saludo según la hora de Bogotá y el núcleo
   girando despacio.
2. «Motor local» pasa de «Iniciando» a «Activo». «Reiniciar» lo vuelve a levantar.
3. «Tu equipo» muestra el Ryzen 5 7600X, la RTX 4070 SUPER con 12 GB y unos 32 GB
   de RAM. «Lo que voy a usar» recomienda `qwen3.5:9b`.
4. Rendimiento muestra CPU, RAM, GPU y VRAM actualizándose cada 2 segundos.
5. En Configuración, cambia el acento a Vino y guarda: toda la app cambia de
   color y aparece «Guardado».
6. Activa «Iniciar con Windows», guarda, y confirma que NOVA aparece en
   Administrador de tareas → Aplicaciones de arranque.
7. Cerrar la ventana la oculta; NOVA sigue en la bandeja. «Salir» en la bandeja
   cierra la app y el motor (ya no hay `python.exe` de NOVA en el Administrador
   de tareas).
8. Abrir NOVA de nuevo mientras está en la bandeja muestra la misma ventana.
9. Historial muestra «NOVA se inició», «Arranque del motor local» y los cambios de
   configuración.

### Chat (fase 2)

Antes: instala Ollama y el modelo (ver INSTALLATION.md).

1. Con Ollama cerrado, abre Chat: aparece «Ollama no está abierto» con los
   comandos para copiar. Abre Ollama y pulsa «Ya lo hice, revisar otra vez»: el
   punto junto al modelo se pone verde.
2. Escribe «hola»: la respuesta aparece por partes y la conversación sale en
   «Conversaciones» con su título.
3. «¿Qué hora es?»: sale el aviso «Fecha y hora» con la hora de Bogotá.
4. «Abre la calculadora»: se abre la Calculadora de Windows.
5. «Busca PDF en mis Descargas»: lista archivos reales de tu carpeta Descargas.
6. Abre el Bloc de notas y pide «cierra el bloc de notas»: aparece la tarjeta
   «¿Permito Cerrar app?». «Cancelar» no lo cierra; repítelo y «Permitir» sí.
7. Pide algo largo («explícame qué es Rust con detalle») y pulsa el botón de
   detener: se corta y queda «Detuviste esta respuesta».
8. Cierra y abre NOVA: la conversación sigue en «Conversaciones» con sus avisos.
9. Historial muestra cada herramienta con su estado.
10. Mientras el modelo responde, el Administrador de tareas muestra unos 6-7 GB
    de VRAM en uso; a los 5 minutos sin usarlo, Ollama lo descarga.
