# Panel de estado (Tauri 2)

### Propósito de este documento

- **Objetivos:** qué muestra el panel de MachineRoom, de dónde salen sus pilotos y cómo se construye e instala en Arch/Omarchy.
- **Estructura:** Pilotos → Diagnóstico → Origen de los datos → Refresco y coste → Bandeja y ventana → Teclado → Construir y probar → Instalar en Arch → Límites.
- **Contenido a integrar según contexto:** si cambian los ids de `mr doctor` o los arneses, actualiza la tabla de pilotos y `ui/src-tauri/src/status.rs` a la vez.

El panel es una ventana de escritorio (`machineroom-panel`, código en `ui/`) que resume
el estado de la instalación única con un piloto por pieza. Abre al instante con el último
estado guardado y se actualiza solo cuando algo cambia (ver «Refresco y coste»). El selector
de la cabecera fija el tema (Sistema, Claro u Oscuro); «Sistema» sigue al tema del escritorio
y la elección se guarda entre sesiones. La pestaña «Documentación» se completa en el paso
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

## Diagnóstico

La pestaña «Diagnóstico» enseña todas las comprobaciones de `mr doctor`, agrupadas por piloto.
Por defecto solo las que no pasan; los filtros cambian a errores, avisos o todo, y el buscador
encuentra por id, título o detalle (sin importar los acentos). Cada comprobación se despliega con:

- **qué es y por qué importa** (`title` y `why` de `mr doctor`);
- **el detalle** tal como lo da `mr doctor`;
- **el remedio** (`fix`): la vista previa sin cambios (`--dry-run`) y el arreglo, listos para
  copiar. Los remedios `manual` (desinstalar un arnés, editar un proyecto) solo se describen;
- **el comando para reproducirla** en la terminal con `jq`;
- **el enlace a la documentación** (`#/docs/<ruta>#<ancla>`).

Lo nuevo desde la comprobación completa anterior lleva la marca «nuevo», y la cabecera dice qué
se resolvió. «Copiar informe» deja en el portapapeles un Markdown con el estado y los remedios, y
«Copiar JSON» el estado completo; en los dos `$HOME` aparece como `~`. Un hallazgo de la pestaña
Estado enlaza a su ficha (`#/diagnostico/<piloto>/<check>`).

El panel todavía no ejecuta los arreglos: eso llega en la fase F3, con confirmación y verificación.

## Origen de los datos

El panel no tiene lógica de diagnóstico propia. Ejecuta, con el runtime instalado:

```bash
mr doctor --harness all --user --source "$RUNTIME" --json
mr doctor --fast --runtime "$RUNTIME" --json
```

`$RUNTIME` es `$MACHINEROOM_RUNTIME` o `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`.
La gravedad sale del campo `severity` de cada comprobación (`error` si es obligatoria,
`warning` si no). Los procesos en marcha se leen de `/proc` (`comm` y `argv[0]`).

## Refresco y coste

El panel no lanza `mr doctor` en bucle. Un planificador (`ui/src-tauri/src/probe.rs`) decide:

| Cuándo                                                      | Qué se ejecuta                              |
| ----------------------------------------------------------- | ------------------------------------------- |
| Cada 5 s                                                    | Barrido de `/proc` (azul o verde)           |
| Cada 60 s                                                   | `mr doctor --fast`                          |
| Al arrancar, cada 10 min, con «Comprobar ahora» o un cambio | `mr doctor --harness all --user` y `--fast` |

En reposo son 6 comprobaciones completas por hora (antes, 120). «Un cambio» lo detecta
`watch.rs` con inotify, sin recorrer árboles: el enlace `current` y `bin/mr` del runtime, su
`.runtime-manifest.json`, `~/.claude/skills/`, `~/.claude/settings.json`, `~/.grok/skills/`,
la configuración y las skills de OpenCode y `/run/machineroom-pacman-updated` (lo escribe el
hook de pacman tras actualizar un agente). Los cambios se agrupan 500 ms y el vigilante pide
como mucho una comprobación cada 30 s.

El último estado se guarda en `${XDG_CACHE_HOME:-~/.cache}/machineroom/panel/snapshot.json`.
Al abrir, el panel lo enseña en cursiva con «dato guardado, comprobando…» hasta que llega la
primera comprobación real. La cabecera dice siempre cuánto hace de la última comprobación
completa.

## Bandeja y ventana

- Si el escritorio tiene bandeja (en Omarchy, el módulo `tray` de Waybar), el panel pone un
  icono del color del peor piloto con el menú «Abrir panel», «Comprobar ahora» y «Salir».
  Cerrar la ventana la oculta en la bandeja; «Salir» cierra el panel.
- Sin bandeja, cerrar la ventana cierra el panel.
- Instancia única: volver a lanzar `machineroom-panel` enfoca la ventana abierta (usa D-Bus).

## Teclado

| Atajo         | Acción                                                 |
| ------------- | ------------------------------------------------------ |
| `Ctrl+K`      | Paleta de comandos: vistas, comprobar y tema           |
| `Ctrl+R`      | Comprobar ahora (no recarga la ventana)                |
| `1`, `2`, `3` | Ir a la vista de ese número (fuera de campos de texto) |
| `←` `→`       | Cambiar de pestaña con el foco en las pestañas         |

Cada vista tiene su dirección: `#/estado`, `#/diagnostico`, `#/docs`. La pestaña de documentación acepta
`#/docs/<ruta>#<ancla>` para enlazar una página concreta.

## Construir y probar

Dependencias de sistema: WebKitGTK 4.1, GTK 3, librsvg y libayatana-appindicator para la
bandeja (en Arch, `webkit2gtk-4.1` y `libayatana-appindicator`).
El frontend es HTML, CSS y JavaScript sin paso de build, así que basta con Cargo:

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo build --release --manifest-path ui/src-tauri/Cargo.toml
ui/src-tauri/target/release/machineroom-panel
```

Los tests de `ui/src-tauri/tests/classify.rs` clasifican salidas reales de `mr doctor`
guardadas en `tests/fixtures/`; los de `tests/scheduling.rs` cubren el planificador, la
cache, el vigilante y el icono de la bandeja.

El frontend se prueba sin WebKitGTK: `ui/tests/frontend.test.mjs` sirve `ui/src` y sustituye
`window.__TAURI__` por un simulacro. Necesita Playwright con Chromium:

```bash
npm i -g playwright && npx playwright install chromium
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
```

## Instalar en Arch

```bash
cd packaging/arch/panel-git
makepkg -si
```

El paquete `machineroom-panel-git` instala el binario, la entrada `.desktop` y el icono.
No incluye el runtime: el panel lee el que instala `mr install` (o `machineroom-git`).

## Límites

- El panel solo lee: no instala, repara ni actualiza. Para eso, `mr` ([install.md](install.md)).
  Las acciones de reparación llegan en la fase F3 del [plan del panel v2](../tasks/plan-panel-v2-rediseno.md).
- Azul significa que el proceso del agente existe, no que esté usando una skill en ese momento.
- Codex no tiene piloto: queda fuera de la instalación única ([ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md)).
