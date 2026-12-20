# Plan 12.5.0 — Panel v2, F1: base ágil

> Plan canónico de este incremento: fase F1 del [plan del panel v2](plan-panel-v2-rediseno.md).
> Decisiones Q1–Q5 aprobadas por el operador el 2026-12-20.

## Objetivo

Que el panel abra al instante, gaste casi nada en reposo y se maneje con el teclado, sin
cambiar qué muestra ni añadir acciones (eso es F2 y F3).

## Decisiones cerradas

| #   | Decisión          | Valor                                                                                                  |
| --- | ----------------- | ------------------------------------------------------------------------------------------------------ |
| D1  | Refresco          | `/proc` cada 5 s, `doctor --fast` cada 60 s, completo al arrancar, cada 10 min, a demanda o por evento |
| D2  | Eventos           | inotify sin recursión sobre rutas exactas; ráfagas agrupadas 500 ms; como mucho una petición cada 30 s |
| D3  | Cache             | `${XDG_CACHE_HOME:-~/.cache}/machineroom/panel/snapshot.json`, escritura atómica, marcada al abrir     |
| D4  | Bandeja           | Icono del peor piloto; cerrar oculta solo si hay bandeja (Q4)                                          |
| D5  | Instancia única   | `tauri-plugin-single-instance` (D-Bus)                                                                 |
| D6  | Frontend          | Módulos ES sin bundler (Q5); rutas por hash con el contrato `#/docs/<ruta>#<ancla>`                    |
| D7  | Tests de frontend | `node --test` + Playwright con `window.__TAURI__` simulado; el job de CI llega en F6                   |

## Tareas

- [x] T1 `status.rs`: `Snapshot` serializable con `checked_at`, `cached` y `overall()`; lectura por partes.
- [x] T2 `probe.rs` (planificador con fuente sustituible), `cache.rs`, `watch.rs`.
- [x] T3 `tray.rs`, instancia única y cierre a la bandeja en `lib.rs`; comandos `machineroom_status` (cache, sin doctor) y `machineroom_refresh`.
- [x] T4 Frontend en módulos: `api`, `router`, `palette`, `keys`, `views/status`; antigüedad del dato.
- [x] T5 Tests: `tests/scheduling.rs` y `ui/tests/frontend.test.mjs`.
- [x] T6 `docs/panel.md`, CHANGELOG, PKGBUILD (`libayatana-appindicator`) y versión 12.5.0.

## Validación

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
bash run-validation.sh --skip-pytest
```

Prueba manual en Xvfb con un `mr` falso: una comprobación completa al arrancar, otra al
tocar `~/.claude/skills/`, ninguna más en reposo; la segunda instancia sale con 0 y la
primera sigue viva; la cache queda escrita.

Pendiente en Omarchy (no verificable en el contenedor): bandeja en Waybar, tiempos reales de
`mr doctor` y CPU en reposo frente a los objetivos del §8 del plan v2.

## Fuera de alcance

Explicaciones y remedios por check (F2), acciones (F3), notificaciones y Waybar (F4).
