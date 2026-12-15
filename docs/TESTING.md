# Pruebas

## Automáticas

| Parte | Comando | Qué cubre |
| --- | --- | --- |
| Rust | `cargo test --workspace` | Configuración (carga, guardado, validación, carpetas permitidas), base de datos (migraciones, historial, conversaciones), diagnóstico (lectura de `nvidia-smi`, recomendaciones), motor (token, puertos, búsqueda de Python), lectura del streaming de Ollama, herramientas (validación, carpetas permitidas, procesos protegidos), memoria (filtro de datos sensibles, búsqueda híbrida, exportar), rutinas, reglas de iniciativa y su filtro, turnos de chat con un modelo falso (rondas de herramientas, confirmación, acciones que nadie pidió, límite de rondas, errores), la espera de confirmaciones, el canal con el motor de voz contra un servidor falso, el volumen y el atajo |
| Python | `uv run pytest` en `services/voice` | Token obligatorio, rechazo de navegadores y hosts ajenos, WebSocket por uvicorn real, frase de activación con variantes, cortes de voz, texto para hablar, descarga de modelos, ciclo completo de escucha y habla con componentes falsos, audio de prueba |
| Interfaz | `pnpm test` | Contraste y paleta del acento, esfera de partículas (dentro del lienzo y con tope de cantidad), saludos y fechas en la zona horaria, markdown de las respuestas, armado de la conversación a partir de eventos y de lo guardado, estados del núcleo |

La CI corre todo en cada push a `main` y además compila la app en Windows.

## Manual (Windows 11)

Después de `pnpm dev`:

1. La ventana abre en Inicio con el saludo según la hora de Bogotá y el núcleo:
   una esfera de partículas rojas que gira despacio. Con la ventana minimizada, el
   Administrador de tareas no muestra uso de GPU de NOVA.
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
11. Pregunta «¿cuál es la clave para aprender inglés?»: responde con texto y no
    abre el navegador ni ninguna app.

### Voz (fase 3)

Antes: descarga los modelos en Configuración → Voz y ponte los audífonos.

1. Configuración → Voz dice «Modelos de voz listos» y «Whisper usa la GPU».
2. Pulsa ▶ junto a Dora, Alex y Santa: suena cada voz. Elige una y guarda.
3. Di «Activación Nova, ¿qué hora es?» de un tirón: suena el aviso, aparece el núcleo
   flotante abajo a la derecha, la pregunta sale en el chat y NOVA responde
   hablando en una o dos frases.
4. Di «Activación Nova», espera el aviso y luego «abre la calculadora».
5. Habla de otra cosa sin decir la frase («el proyecto Nova va bien»): NOVA no
   reacciona.
6. Pulsa Ctrl+Shift+Space con NOVA minimizada y di «sube el volumen»: sube 10.
   «Pon el volumen en 30» lo deja en 30.
7. Mientras NOVA habla, pulsa el atajo: se calla.
8. «Activación Nova, cierra el bloc de notas»: NOVA dice que lo confirmes en la pantalla
   y abre el chat con la tarjeta de permiso.
9. En el chat, «Leer en voz alta» bajo una respuesta la lee.
10. Apaga la escucha pasiva y guarda: NOVA ya no responde a la frase, pero el
    atajo sigue funcionando.
11. Con Ollama, Whisper y Kokoro cargados, el Administrador de tareas muestra unos
    8-9 GB de VRAM en uso.
12. Con la voz natural instalada (ver INSTALLATION.md), elige el motor «Natural»,
    guarda y descarga sus modelos. Mientras dice «Cargando la voz natural», ▶ suena
    con Kokoro y nada se queda esperando. Cuando dice «La voz natural está lista»,
    ▶ junto a Alex suena con la voz natural en español latino. La VRAM sube unos 3 GB.
13. Cambia a «Ligera» y guarda: la siguiente muestra suena con Kokoro al instante y
    la VRAM de Chatterbox se libera.
14. Modo conversación: di «activación Nova, agenda gimnasio mañana». Cuando NOVA pregunte
    la hora, responde «a las seis» sin decir la frase. Después di «gracias»: el
    núcleo vuelve a esperar la frase. Si callas, a los 8 segundos vuelve solo.

### Agenda (fase 4)

1. Di o escribe «agenda gimnasio mañana a las 6». Aparece en Agenda mañana a las
   6:00 p. m.
2. Di «mejor a las siete»: el mismo evento pasa a las 7:00, sin duplicarse.
3. Crea «reunión mañana a las 7 de la noche»: NOVA avisa que se cruza con el gimnasio
   y Agenda lo marca con «Se cruza».
4. «Recuérdame tomar agua en 2 minutos»: a los 2 minutos llega la notificación de
   Windows y NOVA lo dice. «Posponlo 5 minutos» lo mueve.
5. Pon horas de silencio que incluyan la hora actual y repite: llega la
   notificación, pero NOVA no habla.
6. «Anota la tarea pagar el internet para el viernes, prioridad alta», luego
   «ya pagué el internet»: la tarea sale de la lista.
7. «Ordena mis descargas por tipo»: primero muestra cuántos archivos van a cada
   carpeta y pide confirmación.
8. «Pausa la música» y «siguiente canción» con Spotify abierto.
9. Integraciones → Google Calendar: pega el ID y el secreto, conecta, autoriza en
   el navegador. Un evento nuevo aparece en Google Calendar en menos de un minuto
   y el celular avisa a su hora. Sin internet, crea otro: queda «Esperando 1
   cambio» y sube solo al volver la conexión.

### Memoria y automatizaciones (fase 5)

1. Di «recuerda que estoy aprendiendo guitarra eléctrica». Aparece en Memoria.
2. En otro chat pregunta «¿qué sabes sobre mí?»: lo menciona.
3. «Recuerda que mi clave del wifi es…»: NOVA se niega a guardarlo.
4. Guarda «Mi horario es de 8 a 5» y luego di «olvida mi horario anterior»: sale
   de la lista.
5. Con `qwen3-embedding:0.6b` descargado, guarda más de 12 recuerdos y pregunta
   por «música»: encuentra el de la guitarra aunque no diga «música».
6. Exporta, borra uno e importa el archivo: vuelve sin duplicar los demás.
7. Automatizaciones → crea la rutina «Estudio» (pausar música y temporizador de
   25 minutos). Di «inicia mi rutina de estudio»: hace los dos pasos.
8. Ponle una hora dentro de 2 minutos: corre sola y avisa.
9. Agenda un evento para dentro de 30 minutos: unos minutos después llega
   «Sam, son las…, tienes … ¿Quieres que te recuerde algo antes de salir?».
10. Activa el modo concentración y repite: queda en el historial como omitida.
11. Programa un mensaje para dentro de 1 minuto y revisa que llegue una sola vez.

### Modo juego e instalador (fase 6)

1. Automatizaciones → Modo juego: agrega `notepad.exe` y abre el Bloc de notas.
   En menos de un minuto aparece «Jugando Notepad», el núcleo queda quieto y
   `ollama ps` ya no muestra modelos cargados.
2. Pregúntale la hora con la voz: responde con la voz ligera (Kokoro) y la VRAM
   de Chatterbox queda libre en el Administrador de tareas.
3. Cierra el Bloc de notas: se apaga el modo juego y la voz natural vuelve a
   cargar sola.
4. Pestaña Rendimiento: el consumo de NOVA se parece a la suma de sus
   procesos en el Administrador de tareas (incluye WebView2 y la voz).
5. `pnpm build` en la carpeta raíz del proyecto (no en `apps/desktop`, que solo
   arma la interfaz) genera
   `target\release\bundle\nsis\NOVA_0.1.0_x64-setup.exe`; instálalo, ábrelo
   desde el menú Inicio y revisa que la voz arranque.

Sin micrófono (en CI o en un equipo sin audio) se puede probar con archivos:
`NOVA_FAKE_MIC=orden.wav` usa un WAV de 16 bits como micrófono y
`NOVA_FAKE_SPEAKER=salida.wav` guarda ahí lo que NOVA dice.
