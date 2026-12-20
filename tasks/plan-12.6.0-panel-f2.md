# Plan 12.6.0 — Panel v2, F2: diagnóstico explicado

> Plan canónico de este incremento: fase F2 del [plan del panel v2](plan-panel-v2-rediseno.md).
> Decisión Q1 (remedios en `mr doctor`) aprobada por el operador el 2026-12-20.

## Objetivo

Que cada comprobación diga qué significa, por qué importa y cómo se arregla, y que el panel
lo muestre sin lógica de diagnóstico propia. Sin ejecutar acciones (eso es F3).

## Decisiones cerradas

| #   | Decisión       | Valor                                                                                    |
| --- | -------------- | ---------------------------------------------------------------------------------------- |
| D1  | Fuente         | `runtime/src/doctor/guide.rs`: `title`, `why`, `doc` por id; `fix` solo si no pasa       |
| D2  | Remedios       | Solo reinstalaciones idempotentes con `--verify` y su `--dry-run`; el resto, nota manual |
| D3  | Contrato       | Campos opcionales en `harness-report.schema.json`; los consumidores antiguos no cambian  |
| D4  | Vista          | `#/diagnostico/<piloto>/<check>`; filtros, búsqueda sin acentos, `<details>` por check   |
| D5  | Delta          | Nuevo y resuelto frente a la comprobación completa anterior, calculado en `probe.rs`     |
| D6  | Informe        | Markdown o JSON desde Rust (`report.rs`), `$HOME` → `~`, al portapapeles                 |
| D7  | Enlaces a docs | `#/docs/<ruta>#<ancla>`; la vista Documentación es del paso 4 (otro hilo), no se duplica |

## Tareas

- [x] T1 `guide.rs` con entradas para todos los ids y tests de anclas contra `docs/`.
- [x] T2 `doctor.rs` anota cada check; esquema y test de claves congeladas actualizados.
- [x] T3 Panel Rust: `Finding` con `title/why/doc/fix`, `Lamp.checks`, `Snapshot.delta`, `report.rs`, comando `machineroom_report`.
- [x] T4 Frontend: `store.js`, `clipboard.js`, `views/diagnosis.js`, enlaces desde Estado, comando en la paleta.
- [x] T5 Tests: `ui/src-tauri/tests/diagnosis.rs` y tres casos nuevos en `ui/tests/frontend.test.mjs`.
- [x] T6 `docs/panel.md`, CHANGELOG y versión 12.6.0.

## Validación

```bash
cargo test --manifest-path runtime/Cargo.toml
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
bash run-validation.sh --skip-pytest
```

## Fuera de alcance

Ejecutar remedios desde el panel (F3), historial, notificaciones y Waybar (F4), consejos (F5).
