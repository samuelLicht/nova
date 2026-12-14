# Pruebas

## Automáticas

| Parte | Comando | Qué cubre |
| --- | --- | --- |
| Rust | `cargo test --workspace` | Configuración (carga, guardado, validación, carpetas permitidas), base de datos (migraciones, historial), diagnóstico (lectura de `nvidia-smi`, recomendaciones), motor (token, puertos, búsqueda de Python) |
| Python | `uv run pytest` en `services/voice` | Token obligatorio, rechazo de navegadores y hosts ajenos, WebSocket, arranque y cierre del proceso |
| Interfaz | `pnpm test` | Contraste y paleta del acento, saludos y fechas en la zona horaria |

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
