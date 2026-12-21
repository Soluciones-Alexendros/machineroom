# Plan: pruebas locales en Omarchy

Encargo del operador (2026-12-21): «Escribe todos los tests y pruebas a realizar en Omarchy para
lanzarlo localmente».

## Alcance

1. `scripts/test-omarchy.sh`: una sola orden que ejecuta todas las etapas automáticas
   (estática, pytest, runtime, panel, instalación única, matriz e2e, convivencia, agentes reales,
   panel de escritorio, instalación real en solo lectura) con resultado `pass` / `fail` /
   `not_run` por etapa y evidencia en `~/.local/state/machineroom/omarchy-tests/`.
2. Tests nuevos:
   - `scripts/tests/test_panel_desktop.sh`: binario real del panel con runtime falso (CLI,
     ventana, `hyprctl`, instancia única, paso a rojo).
   - `scripts/tests/test_claude_native.sh`: descubrimiento real de Claude Code, estricto
     (`not_run` sale 3, no pasa).
   - `scripts/tests/build_local_payloads.sh`: payloads A/B desde HEAD, como la CI.
3. `docs/pruebas-omarchy.md`: preparación, tabla de etapas y pruebas manuales A–I con
   resultado esperado y hoja de registro.

## Fuera de alcance

- `.github/workflows/**` (lo lleva otro hilo): la CI no ejecuta aún los scripts nuevos.
- Pestaña de documentación del panel: sus pruebas (G1–G3) quedan `not_applicable` en `main`.

## Validación

- `test_panel_desktop.sh` en contenedor Ubuntu con `xvfb-run` y `dbus-run-session`: pass
  (sin Hyprland: parte 3 `not_applicable`).
- Batería completa en el contenedor: ver el PR.
- En Omarchy: pendiente de que el operador la lance.
