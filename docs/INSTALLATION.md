# Instalación

NOVA se ejecuta desde el código con `pnpm dev`, o como app instalada con el
instalador que generas en tu PC (ver «Instalador» más abajo).

## Requisitos (Windows 11)

| Herramienta | Versión | Para qué |
| --- | --- | --- |
| Rust | estable actual (`rustup update`) | App de escritorio |
| Visual Studio Build Tools 2022 | con «Desarrollo para el escritorio con C++» | Compilar Rust en Windows |
| Node.js | 20 o más nueva | Interfaz |
| pnpm | 10 | Dependencias de la interfaz |
| Python | 3.11, 3.12 o 3.13 | Motor de voz |
| uv (opcional) | cualquiera | Entorno de Python más rápido |
| WebView2 | viene con Windows 11 | Ventana |
| Ollama | actual | Modelo de lenguaje del chat (ver más abajo) |

## Pasos

1. Clona el repositorio y entra a la carpeta.

   ```powershell
   git clone https://github.com/samuelLicht/nova.git
   cd nova
   ```

2. Instala pnpm si no lo tienes (Node 25 en adelante ya no trae corepack).

   ```powershell
   npm install -g pnpm@10
   ```

3. Instala las dependencias de la interfaz.

   ```powershell
   pnpm install
   ```

4. Prepara el entorno de Python del motor. Con uv (`--extra cuda` agrega las
   bibliotecas de CUDA para que Whisper use tu GPU NVIDIA):

   ```powershell
   cd services\voice
   uv sync --extra cuda
   cd ..\..
   ```

   Sin uv:

   ```powershell
   cd services\voice
   py -3.13 -m venv .venv
   .venv\Scripts\python -m pip install -e ".[cuda]" --group dev
   cd ..\..
   ```

5. Abre NOVA.

   ```powershell
   pnpm dev
   ```

   La primera compilación de Rust tarda varios minutos; las siguientes son rápidas.

## Instalador

Con los pasos de arriba hechos, genera el instalador en tu PC desde la carpeta
raíz del proyecto (la que tiene `services` y `apps`, no `apps\desktop`):

```powershell
pnpm build
```

Queda en `target\release\bundle\nsis\NOVA_0.1.0_x64-setup.exe`. Se instala para tu
usuario (no pide administrador) y aparece en el menú Inicio. No está firmado,
porque un certificado cuesta dinero: la primera vez Windows SmartScreen muestra
«Windows protegió su PC». Toca **Más información** y luego **Ejecutar de todas
formas**.

La app instalada usa el motor de voz de tu carpeta `services\voice` (con su
`.venv`), así que no hay que preparar nada más. Si instalas NOVA en otro PC sin
el código, el instalador trae una copia del motor en
`%LOCALAPPDATA%\NOVA\voice`: entra a esa carpeta y corre `uv sync --extra cuda`
una vez.

También se puede generar en GitHub: Actions → CI → Run workflow con «bundle»
marcado, y descargar el instalador de los artefactos.

### Actualizar

En Configuración → Actualizaciones, **Buscar actualización** revisa tu repo en
GitHub. Si hay cambios, **Actualizar** hace `git pull` en tu carpeta, instala lo
que haya cambiado (interfaz o motor de voz), compila con `pnpm build` y abre el
instalador nuevo; NOVA se cierra para que la reemplace. Usa tu git, así que
funciona igual que `git pull` en la terminal. Si tu carpeta tiene cambios sin
guardar en git, no actualiza encima. El detalle queda en `actualizacion.log`,
en la carpeta de datos de NOVA.

## Ollama y el modelo (para el chat)

NOVA piensa con [Ollama](https://ollama.com), que es gratis y corre el modelo en
tu GPU sin internet.

```powershell
winget install Ollama.Ollama
```

Cierra y vuelve a abrir PowerShell, y descarga el modelo recomendado para tu
equipo (con 12 GB de VRAM es `qwen3.5:9b`, unos 6,6 GB):

```powershell
ollama pull qwen3.5:9b
ollama run qwen3.5:9b "hola, responde en una frase"
```

Ollama queda en la bandeja y arranca con Windows. Si eliges otro modelo en
Configuración → Modelo de IA, descárgalo antes con `ollama pull`.

### Modelo para la memoria (opcional)

Para que NOVA busque tus recuerdos por significado (y no solo por palabras),
descarga el modelo de embeddings, de 639 MB y gratis:

```powershell
ollama pull qwen3-embedding:0.6b
```

## Modelos de voz

La primera vez, abre Configuración → Voz y pulsa «Descargar modelos». Son unos
2,1 GB (Whisper `large-v3-turbo`, Whisper `base` y Kokoro) y se bajan una sola vez
a `%LOCALAPPDATA%\NOVA\modelos`. Después NOVA funciona sin internet.

Si Configuración → Voz dice que Whisper usa el procesador, falta CUDA: repite el
paso 4 con `--extra cuda`.

## Voz natural (opcional)

La voz natural usa Chatterbox (licencia MIT) con su modelo de español
latinoamericano. Suena mucho más humana que Kokoro, pero corre en la GPU: ocupa unos
3 GB de VRAM y necesita PyTorch con CUDA. Sin ella, NOVA usa la voz ligera (Kokoro).
Requiere Python 3.13 en el entorno del motor.

1. Cierra NOVA. En `services\voice`, instala PyTorch con CUDA y luego la voz natural
   (bajan unos 2,5 GB):

   ```powershell
   cd services\voice
   .venv\Scripts\python -m pip install torch==2.6.0 torchaudio==2.6.0 --index-url https://download.pytorch.org/whl/cu124
   .venv\Scripts\python -m pip install -e ".[cuda,natural]" --group dev
   cd ..\..
   ```

   Con uv: `uv sync --extra cuda --extra natural`, y después el primer comando de
   arriba con `uv pip install` en vez de `python -m pip install`.

2. Abre NOVA, ve a Configuración → Voz, elige el motor «Natural» y guarda.
3. Pulsa «Descargar modelos». La voz natural agrega unos 3,2 GB, que se bajan una
   sola vez a `%LOCALAPPDATA%\NOVA\modelos\chatterbox`.

La primera frase tarda unos segundos más mientras se carga el modelo. El timbre
sale de la voz de Kokoro que elijas (Dora, Alex o Santa). Si la GPU se queda sin
memoria (por ejemplo, con un juego abierto), NOVA avisa y sigue con la voz ligera;
para jugar conviene dejar el motor en «Ligera».

## Google Calendar (opcional, gratis)

Google Calendar no cobra por esto. Se necesita un cliente OAuth propio, una vez:

1. En [console.cloud.google.com](https://console.cloud.google.com) crea un proyecto
   (por ejemplo «NOVA»). No hace falta activar facturación.
2. APIs y servicios → Biblioteca → activa **Google Calendar API**.
3. Pantalla de consentimiento de OAuth: tipo **Externo**, pon tu nombre y correo, y
   añade tu cuenta como usuario de prueba.
4. Credenciales → Crear credenciales → ID de cliente de OAuth → tipo **App de
   escritorio**. Copia el ID y el secreto.
5. En NOVA, Integraciones → Google Calendar, pégalos y pulsa «Conectar con Google».
   Se abre el navegador; elige tu cuenta y acepta. Google avisa que la app no está
   verificada: es tu propia app, pulsa «Continuar».

Mientras la pantalla de consentimiento esté «En pruebas», Google pide volver a
conectar cada 7 días. Para evitarlo, en la pantalla de consentimiento pulsa
**Publicar app**; con el permiso de calendario no hace falta verificación para uso
personal.

## Spotify (opcional)

Para que NOVA ponga música cuando se la pides. Controlar la reproducción pide
una cuenta Spotify Premium; la app de desarrollador es gratis.

1. Entra a <https://developer.spotify.com/dashboard> con tu cuenta y crea una
   app. Marca «Web API».
2. En «Redirect URIs» agrega exactamente `http://127.0.0.1:43821/callback`.
3. Copia el «Client ID» (32 letras y números).
4. En NOVA, abre Integraciones → Spotify, pega el Client ID y pulsa «Conectar
   con Spotify». Acepta en el navegador.

Si Spotify responde que tu cuenta no puede usar la app, agrega tu correo en
«User Management» de la app. Sin conectar, NOVA igual abre Spotify con la
búsqueda y tú le das play. El permiso se guarda en el Administrador de
credenciales; para quitarlo del todo, usa «Desconectar» y luego quita la app
en la página de tu cuenta de Spotify (Apps).

## Dónde quedan los datos

`%APPDATA%\dev.samuellicht.nova\` guarda `config.toml`, `nova.db` y los registros.
Para empezar de cero, cierra NOVA desde la bandeja y borra esa carpeta.
