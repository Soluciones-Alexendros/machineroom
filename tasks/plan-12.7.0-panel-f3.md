# Plan 12.7.0 — Panel v2, F3: autorreparación segura

> Plan canónico de este incremento: fase F3 del [plan del panel v2](plan-panel-v2-rediseno.md).
> Decisión Q2 (`update-apply` y `rollback` con confirmación reforzada) aprobada por el operador el 2026-12-20.

## Objetivo

Que el panel arregle lo que `mr doctor` sabe arreglar, sin abrir la puerta a comandos
arbitrarios: catálogo cerrado, simulación, confirmación, verificación e historial.

## Decisiones cerradas

| #   | Decisión         | Valor                                                                                                   |
| --- | ---------------- | ------------------------------------------------------------------------------------------------------- |
| D1  | Catálogo         | `enum Action` en `actions.rs`; el frontend envía `{id, harness?, version?}` y serde rechaza lo demás    |
| D2  | `fix` de doctor  | Solo `mr install --version X.Y.Z` y `mr install --harness H --user --verify` se convierten en acción    |
| D3  | `repair-runtime` | Fuera: `mr repair` exige un payload verificado (`--source`); lo cubre `reinstall-runtime`               |
| D4  | `update-apply`   | `mr update --apply` no admite `--dry-run`: la simulación es `mr update --check`                         |
| D5  | Confirmación     | Normal: botón. Reforzada (`update-apply`, `rollback`): escribir «actualizar» o «revertir»               |
| D6  | Cerrojo          | Una acción a la vez en todo el panel; el diálogo no se cierra mientras corre                            |
| D7  | Resultado        | `resolved` solo si la verificación sale con 0; si no, `unresolved` aunque el comando terminara bien     |
| D8  | Historial        | JSON Lines en `${XDG_STATE_HOME:-~/.local/state}/machineroom/panel/journal.jsonl`, últimas 200 entradas |

## Tareas

- [x] T1 `actions.rs`: catálogo, `plan`, `from_fix`, `execute` (sin shell, stdin cerrado, salida en vivo), `Runner` con cerrojo.
- [x] T2 `journal.rs` y comandos `machineroom_actions`, `machineroom_action_plan`, `machineroom_action_run`, `machineroom_journal`; eventos `action://line` y `action://done`.
- [x] T3 `Fix.action` en `status.rs` (el panel nunca ejecuta el `argv` de doctor).
- [x] T4 Frontend: `action-dialog.js`, `views/maintenance.js`, `dom.js`; «Arreglar…» en Diagnóstico; acciones en la paleta.
- [x] T5 Tests: `ui/src-tauri/tests/actions.rs` con un `mr` falso; dos casos nuevos en `ui/tests/frontend.test.mjs`.
- [x] T6 `docs/panel.md`, CHANGELOG y versión 12.7.0.

## Validación

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
bash run-validation.sh --skip-pytest
```

Pendiente en Omarchy: reparar de verdad un enlace roto en una instalación de prueba desde el panel.

## Fuera de alcance

Notificaciones, Waybar y autoarranque (F4); consejos (F5).
