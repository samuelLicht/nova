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

Ollama se instala en la fase 2.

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

4. Prepara el entorno de Python del motor. Con uv:

   ```powershell
   cd services\voice
   uv sync
   cd ..\..
   ```

   Sin uv:

   ```powershell
   cd services\voice
   py -3.13 -m venv .venv
   .venv\Scripts\python -m pip install -e . --group dev
   cd ..\..
   ```

5. Abre NOVA.

   ```powershell
   pnpm dev
   ```

   La primera compilación de Rust tarda varios minutos; las siguientes son rápidas.

## Dónde quedan los datos

`%APPDATA%\dev.samuellicht.nova\` guarda `config.toml`, `nova.db` y los registros.
Para empezar de cero, cierra NOVA desde la bandeja y borra esa carpeta.
