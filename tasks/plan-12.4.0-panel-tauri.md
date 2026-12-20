# Plan 12.4.0 — Panel de estado en Tauri 2

> Plan canónico de este incremento (paso 3 del cierre de MachineRoom). Fuente de verdad.

## Objetivo

Una ventana de escritorio que muestre de un vistazo si la instalación única funciona en
Claude Code, Grok Build y OpenCode, con pilotos LED: verde reposo o correcto, azul en
funcionamiento, ámbar avisos, rojo errores. Plataforma de referencia: Omarchy sobre Arch.

## Decisiones cerradas

| #   | Decisión        | Valor                                                                                                         |
| --- | --------------- | ------------------------------------------------------------------------------------------------------------- |
| D1  | Framework       | Tauri 2, frontend HTML/CSS/JS sin bundler (`frontendDist`), build solo con Cargo                              |
| D2  | Fuente de datos | `mr doctor --harness all --user` y `mr doctor --fast` del runtime instalado; sin lógica de diagnóstico propia |
| D3  | Gravedad        | Campo `severity` de doctor: `error` → rojo, `warning` → ámbar                                                 |
| D4  | Actividad       | Procesos en `/proc` (`claude`, `grok`, `opencode`, `mr-mcp`) → azul                                           |
| D5  | Grok Build      | Hereda aviso si el catálogo de `~/.claude` no pasa (ADR-0033)                                                 |
| D6  | Empaquetado     | `packaging/arch/panel-git/PKGBUILD`, separado del runtime                                                     |
| D7  | CI              | Sin job propio en este incremento: compilar Tauri exige WebKitGTK en el runner; se decide aparte              |

## Tareas

- [x] T1 `ui/src-tauri`: `status.rs` (`classify`, `activity`, `snapshot`) y comando `machineroom_status`.
- [x] T2 `ui/src`: pestaña Estado con pilotos, leyenda, modo oscuro, refresco cada 30 s.
- [x] T3 Tests de `classify` y `activity` con salidas reales de doctor.
- [x] T4 PKGBUILD, `.desktop` e icono.
- [x] T5 `docs/panel.md`, enlaces desde README e install.md, CHANGELOG y versión 12.4.0.

## Validación

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
bash run-validation.sh --skip-pytest
```

## Fuera de alcance

Pestaña de documentación con contenido (paso 4), acciones que modifiquen la instalación.
