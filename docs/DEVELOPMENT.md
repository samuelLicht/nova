# Desarrollo

## Estructura

```
nova/
├── apps/desktop/          interfaz React y app Tauri
│   ├── src/               páginas, componentes, estado
│   └── src-tauri/         comandos, bandeja, arranque
├── crates/nova-core/      lógica de Rust sin interfaz (se prueba aparte)
├── services/voice/        motor local en Python
└── docs/
```

## Comandos

| Comando | Qué hace |
| --- | --- |
| `pnpm dev` | Abre la app con recarga en caliente |
| `pnpm build` | Genera el instalador NSIS |
| `pnpm check` | Revisa los tipos de TypeScript |
| `pnpm test` | Pruebas de la interfaz |
| `cargo test --workspace` | Pruebas de Rust |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lint de Rust |
| `cargo fmt --all` | Formato de Rust |
| `uv run pytest` (en `services/voice`) | Pruebas del motor |
| `uv run ruff check` y `uv run ruff format` | Lint y formato de Python |

## Convenciones

- Commits con [Conventional Commits](https://www.conventionalcommits.org/es/v1.0.0/)
  en inglés: `feat(core): ...`, `fix(ui): ...`, `docs: ...`.
- La interfaz y los mensajes al usuario van en español.
- Nada nuevo sin pruebas cuando la lógica se puede probar sin hardware.
- Cada dependencia o servicio nuevo debe ser gratuito de forma permanente.

## Añadir un comando de Tauri

1. Escribe la lógica en `nova-core` con sus pruebas.
2. Expón el comando en `apps/desktop/src-tauri/src/commands.rs` y regístralo en
   `lib.rs`.
3. Añade el tipo en `src/lib/types.ts` y la llamada en `src/lib/api.ts`.

## Color de acento

`src/lib/color.ts` deriva cuatro tonos del acento elegido (base, texto, profundo,
suave) y comprueba el contraste contra el fondo `#08080A`. `App.tsx` los aplica
como variables CSS, así que cambiar el acento recolorea toda la app al instante.

## Ícono

`apps/desktop/src-tauri/icons/source/make_icon.py` dibuja el ícono con Pillow.
Para regenerarlo:

```powershell
python apps\desktop\src-tauri\icons\source\make_icon.py nova.png
pnpm --filter nova-desktop tauri icon nova.png -o src-tauri/icons
```
