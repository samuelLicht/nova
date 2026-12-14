# Instalación

Por ahora NOVA se ejecuta desde el código. El instalador llega en la fase 6.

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

## Modelos de voz

La primera vez, abre Configuración → Voz y pulsa «Descargar modelos». Son unos
2,1 GB (Whisper `large-v3-turbo`, Whisper `base` y Kokoro) y se bajan una sola vez
a `%LOCALAPPDATA%\NOVA\modelos`. Después NOVA funciona sin internet.

Si Configuración → Voz dice que Whisper usa el procesador, falta CUDA: repite el
paso 4 con `--extra cuda`.

## Dónde quedan los datos

`%APPDATA%\dev.samuellicht.nova\` guarda `config.toml`, `nova.db` y los registros.
Para empezar de cero, cierra NOVA desde la bandeja y borra esa carpeta.
