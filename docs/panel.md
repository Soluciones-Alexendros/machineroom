# Panel de estado (Tauri 2)

### Propósito de este documento

- **Objetivos:** qué muestra el panel de MachineRoom, de dónde salen sus pilotos y cómo se construye e instala en Arch/Omarchy.
- **Estructura:** Pilotos → Origen de los datos → Construir y probar → Instalar en Arch → Límites.
- **Contenido a integrar según contexto:** si cambian los ids de `mr doctor` o los arneses, actualiza la tabla de pilotos y `ui/src-tauri/src/status.rs` a la vez.

El panel es una ventana de escritorio (`machineroom-panel`, código en `ui/`) que resume
el estado de la instalación única con un piloto por pieza. Se refresca cada 30 segundos
y con el botón «Comprobar ahora». El selector de la cabecera fija el tema (Sistema, Claro u
Oscuro); «Sistema» sigue al tema del escritorio y la elección se guarda entre sesiones. La pestaña «Documentación» se completa en el paso
siguiente del plan.

## Pilotos

| Color | Significado                                                             |
| ----- | ----------------------------------------------------------------------- |
| Verde | Todas las comprobaciones pasan y el agente no está en marcha            |
| Azul  | Todo pasa y el agente (o `mr-mcp`, para el runtime) está en marcha      |
| Ámbar | Hay avisos: comprobaciones no obligatorias que fallan, o falta instalar |
| Rojo  | Hay errores: una comprobación obligatoria falla o no hay runtime        |

| Piloto      | Comprobaciones de `mr doctor`                                                 | Proceso    |
| ----------- | ----------------------------------------------------------------------------- | ---------- |
| Runtime     | Las que no son de ningún agente, más `mr doctor --fast` (integridad y avisos) | `mr-mcp`   |
| Claude Code | `claude-code-*`                                                               | `claude`   |
| Grok Build  | `grok-*`; además avisa si el catálogo de `~/.claude` no pasa, porque lo lee   | `grok`     |
| OpenCode    | `opencode-*`                                                                  | `opencode` |

Cada piloto lista las comprobaciones que no pasan, con su id y el detalle de `mr doctor`.

## Origen de los datos

El panel no tiene lógica de diagnóstico propia. Ejecuta, con el runtime instalado:

```bash
mr doctor --harness all --user --source "$RUNTIME" --json
mr doctor --fast --runtime "$RUNTIME" --json
```

`$RUNTIME` es `$MACHINEROOM_RUNTIME` o `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`.
La gravedad sale del campo `severity` de cada comprobación (`error` si es obligatoria,
`warning` si no). Los procesos en marcha se leen de `/proc` (`comm` y `argv[0]`).

## Construir y probar

Dependencias de sistema: WebKitGTK 4.1, GTK 3 y librsvg (en Arch, `webkit2gtk-4.1`).
El frontend es HTML, CSS y JavaScript sin paso de build, así que basta con Cargo:

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo build --release --manifest-path ui/src-tauri/Cargo.toml
ui/src-tauri/target/release/machineroom-panel
```

Los tests de `ui/src-tauri/tests/classify.rs` clasifican salidas reales de `mr doctor`
guardadas en `tests/fixtures/`.

## Instalar en Arch

```bash
cd packaging/arch/panel-git
makepkg -si
```

El paquete `machineroom-panel-git` instala el binario, la entrada `.desktop` y el icono.
No incluye el runtime: el panel lee el que instala `mr install` (o `machineroom-git`).

## Límites

- El panel solo lee: no instala, repara ni actualiza. Para eso, `mr` ([install.md](install.md)).
- Azul significa que el proceso del agente existe, no que esté usando una skill en ese momento.
- Codex no tiene piloto: queda fuera de la instalación única ([ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md)).
