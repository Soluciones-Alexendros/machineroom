# Plan 12.9.0 — Panel v2, F5: aprender y consejos

> Plan canónico de este incremento: fase F5 del [plan del panel v2](plan-panel-v2-rediseno.md).

## Objetivo

Que el panel diga qué hacer a continuación y enseñe a pedir las cosas a los agentes.

## Decisiones cerradas

| #   | Decisión          | Valor                                                                                          |
| --- | ----------------- | ---------------------------------------------------------------------------------------------- |
| D1  | Consejos          | Reglas en `advice.rs` que solo leen estado, historial y autoarranque; el frontend enseña 3     |
| D2  | Orden             | Rojo, ámbar, acción no resuelta, dato viejo, actualización, autoarranque, aprender             |
| D3  | Ejecución         | Ningún consejo ejecuta solo: abre la acción del catálogo, la ficha o el comando del panel      |
| D4  | Probador          | `mr route TEXT --catalog <runtime> --top 3 --json`, sin shell, frase limpiada (400 caracteres) |
| D5  | Atajos por agente | Fuera: el plan pide generarlos desde la documentación y `docs/` aún no los recoge              |
| D6  | Primera ejecución | Fuera de este incremento                                                                       |

## Tareas

- [x] T1 `advice.rs`, `learn.rs`; comandos `machineroom_advice`, `machineroom_autostart`, `machineroom_route`.
- [x] T2 Frontend: `views/advice.js` (bloque en Estado), `views/learn.js` (pestaña Aprender), cabecera a 980 px.
- [x] T3 Tests: `ui/src-tauri/tests/learn.rs` (5) y dos casos en `ui/tests/frontend.test.mjs`.
- [x] T4 `docs/panel.md`, CHANGELOG y versión 12.9.0.
- [x] T5 Accesibilidad (adelanto de F6): contraste AA, `pre` enfocables, orden de encabezados. axe-core 4 sin infracciones en las 4 vistas y el diálogo, en los dos temas (comprobación manual con el simulacro de los tests; axe no es dependencia del repo).

## Validación

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
bash run-validation.sh --skip-pytest
```

## Fuera de alcance

Atajos por agente, primera ejecución y ajustes en la interfaz; F6 (CI de `ui/`, a11y, PKGBUILD de release).
