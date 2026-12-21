# Plan 12.8.0 — Panel v2, F4: siempre a la vista

> Plan canónico de este incremento: fase F4 del [plan del panel v2](plan-panel-v2-rediseno.md).
> Decisión Q3 (notificaciones solo al empeorar y solo para rojo) aprobada por el operador el 2026-12-20.

## Objetivo

Que el estado se vea sin abrir la ventana: notificación cuando algo se rompe, módulo de Waybar y
arranque con la sesión en la bandeja.

## Decisiones cerradas

| #   | Decisión       | Valor                                                                                       |
| --- | -------------- | ------------------------------------------------------------------------------------------- |
| D1  | Notificaciones | `tauri-plugin-notification` desde Rust; solo transición a rojo con dato nuevo (`alerts.rs`) |
| D2  | Waybar         | `machineroom-panel status --format waybar`: solo lee la cache; `class` = color (+ `stale`)  |
| D3  | Dato viejo     | Más de 30 min sin comprobación completa → clase `stale`                                     |
| D4  | Autoarranque   | Entrada XDG propia (`autostart enable`), sin plugin; arranca con `--hidden`                 |
| D5  | Ventana        | Nace oculta (`visible: false`) y se muestra en `setup` salvo `--hidden` con bandeja         |
| D6  | Hyprland       | Solo se documenta la clase de ventana: la sintaxis de reglas cambia entre versiones         |
| D7  | Clic en aviso  | Fuera: el plugin no expone acciones de notificación en Linux; el aviso dice «abre el panel» |

## Tareas

- [x] T1 `alerts.rs` y envío en el callback del sondeo (`lib.rs`).
- [x] T2 `cli.rs`: `status`, `autostart`, `--hidden`, `--help`; `main.rs` despacha antes de abrir Tauri.
- [x] T3 `tauri.conf.json` con la ventana oculta al nacer.
- [x] T4 Tests: `ui/src-tauri/tests/desktop.rs` (4).
- [x] T5 `docs/panel.md` (Waybar, estilos, autoarranque, Hyprland), CHANGELOG y versión 12.8.0.

## Validación

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
bash run-validation.sh --skip-pytest
```

Comprobado en el contenedor: `status --format waybar` con la build release tarda 18 ms de
mediana (30 ejecuciones); `autostart enable/status/disable` escribe y borra la entrada; la
clase de la ventana en X11 es `machineroom-panel`.

Pendiente en Omarchy: el módulo en Waybar, la notificación en mako y el `app_id` en Wayland.

## Fuera de alcance

Consejos y probador de `mr route` (F5); ajustes en la interfaz (intervalos, notificaciones sí/no).
