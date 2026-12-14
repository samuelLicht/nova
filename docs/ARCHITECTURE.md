# Arquitectura

NOVA tiene tres piezas que corren en el mismo equipo.

```
┌──────────────────────────── Ventana (WebView2) ───────────────────────────┐
│  React + TypeScript: páginas, núcleo animado, estado con zustand          │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ IPC de Tauri (comandos y eventos)
┌───────────────────────────────▼────────────────────────────────────────────┐
│  App Tauri (Rust)                                                          │
│  - bandeja, una sola instancia, inicio con Windows                         │
│  - nova-core: config TOML, SQLite, diagnóstico, motor, (luego) herramientas │
└──────────────┬─────────────────────────────────────────┬───────────────────┘
               │ HTTP + WebSocket en 127.0.0.1           │ HTTP en 127.0.0.1
               │ con token de sesión                     │ (desde la fase 2)
┌──────────────▼──────────────┐               ┌──────────▼──────────┐
│  Motor de voz (Python)      │               │  Ollama             │
│  nova_voice                 │               │  Qwen 3.5           │
└─────────────────────────────┘               └─────────────────────┘
```

## Reglas de diseño

1. **La interfaz solo habla con Rust.** No abre conexiones de red; la política de
   contenido (CSP) solo permite el canal IPC de Tauri.
2. **Rust es el único cliente del motor y de Ollama.** Así el token, los permisos
   y el historial quedan en un solo lugar.
3. **Toda acción sobre el equipo pasa por una herramienta.** Cada herramienta
   declara sus parámetros, su nivel de riesgo y si necesita confirmación; Rust la
   valida y la anota en `action_log` (fase 2 en adelante).
4. **El rendimiento es configurable.** El perfil (bajo, equilibrado, rendimiento)
   decide qué modelos se cargan y cuánto tiempo se quedan en memoria.

## nova-core

| Módulo | Qué hace |
| --- | --- |
| `config` | `config.toml` en la carpeta de datos de la app. Valores por defecto para lo que falte, validación (acento hexadecimal, frases, carpetas absolutas, Ollama solo local) y guardado atómico. |
| `db` | `nova.db` en modo WAL con migraciones numeradas. Hoy: `action_log`. |
| `diagnostics` | CPU, RAM y sistema con `sysinfo`; GPU con `nvidia-smi`. Recomienda modelos según VRAM y RAM. |
| `engine` | Lanza `python -m nova_voice`, espera a que responda `/health`, lo reinicia y lo cierra. |

## Motor de voz

- Escucha en `127.0.0.1` en un puerto libre que elige Rust.
- Exige `Authorization: Bearer <token>` en HTTP y WebSocket; el token tiene 256
  bits y cambia en cada arranque.
- Rechaza peticiones con cabecera `Origin` (navegadores) y hosts que no sean
  `127.0.0.1` o `localhost`. No expone documentación interactiva.
- Lee su entrada estándar: si la app muere y la cierra, el motor termina.

## Modelos previstos para el equipo de Samuel

| Pieza | Modelo | Memoria aproximada |
| --- | --- | --- |
| Lenguaje | `qwen3.5:9b` en Ollama | 6,6 GB de VRAM |
| Voz a texto | faster-whisper `large-v3-turbo` en CUDA | 1,5 GB de VRAM |
| Texto a voz | Kokoro-82M | CPU o poca VRAM |
| Detección de voz | Silero VAD | CPU |
| Palabra de activación | Vosk en modo gramática, `vosk-model-small-es-0.42` | 39 MB, CPU |

Con 12 GB de VRAM quedan unos 4 GB libres. El modo juego descarga el modelo de
lenguaje y el de voz a texto.

## Datos

En Windows, todo vive en `%APPDATA%\dev.samuellicht.nova\`:

- `config.toml`
- `nova.db`
- `logs\engine.log`
