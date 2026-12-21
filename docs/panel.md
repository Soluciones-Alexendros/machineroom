# Panel de estado (Tauri 2)

### Propósito de este documento

- **Objetivos:** qué muestra el panel de MachineRoom, de dónde salen sus pilotos y cómo se construye e instala en Arch/Omarchy.
- **Estructura:** Pilotos → Qué hacer ahora → Diagnóstico → Mantenimiento → Aprender → Origen de los datos → Refresco y coste → Bandeja y ventana → Escritorio → Teclado → Construir y probar → Instalar en Arch → Límites.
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

## Qué hacer ahora

Encima de los pilotos, la vista Estado enseña los tres consejos más urgentes
(`ui/src-tauri/src/advice.rs`). Son reglas que solo leen el estado, el historial y si el
autoarranque está activo, en este orden:

1. cada piloto en rojo y luego en ámbar, con su primer error o aviso: «Arreglar…» si el remedio
   es una acción del catálogo y «Ver detalle» para su ficha de Diagnóstico;
2. la última acción real (no simulación) que falló o no se pudo verificar;
3. el dato tiene más de 30 minutos: «Comprobar ahora»;
4. no se ha buscado actualización en 7 días: «Hacerlo» lanza `mr update --check`;
5. el autoarranque no está activo: «Activar» escribe la entrada XDG (ver «Escritorio»);
6. probar frases en la pestaña Aprender.

Ningún consejo ejecuta nada por sí solo: cada botón abre el diálogo de la acción o hace lo que
dice.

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

Si el remedio es una acción del catálogo (abajo), la ficha tiene además «Arreglar…», que abre
el diálogo de esa acción.

## Mantenimiento

La pestaña «Mantenimiento» ejecuta acciones de una lista cerrada de comandos `mr`
(`ui/src-tauri/src/actions.rs`). El frontend solo envía el id de la acción y, como mucho, un
agente o una versión `X.Y.Z`; el comando lo arma el backend. Un `fix` de `mr doctor` solo se
puede ejecutar si tiene una de estas dos formas: `mr install --version X.Y.Z` o
`mr install --harness <agente> --user --verify`. Lo demás se queda en «copiar el comando».

| Acción                       | Comando                                              | Simulación          | Confirmación          | Verificación                   |
| ---------------------------- | ---------------------------------------------------- | ------------------- | --------------------- | ------------------------------ |
| Diagnosticar el runtime      | `mr diagnose --runtime R`                            | — (solo lee)        | No                    | —                              |
| Buscar actualización         | `mr update --check --runtime R`                      | — (solo lee)        | No                    | —                              |
| Reinstalar un agente o todos | `mr install --harness H --user --runtime R --verify` | `--dry-run`         | Sí                    | `mr doctor --harness H --user` |
| Reinstalar el runtime        | `mr install --version V --runtime R`                 | `--dry-run`         | Sí                    | `mr doctor --fast`             |
| Sincronizar el runtime       | `mr runtime-sync --latest --runtime R`               | `--dry-run`         | Sí                    | `mr doctor --fast`             |
| Actualizar MachineRoom       | `mr update --apply --runtime R`                      | `mr update --check` | Escribir «actualizar» | `mr doctor --fast`             |
| Volver a la versión anterior | `mr rollback --runtime R`                            | —                   | Escribir «revertir»   | `mr doctor --fast`             |

Reglas:

- **Una acción a la vez.** Mientras una corre, el diálogo no se puede cerrar y cualquier otra
  se rechaza sin ejecutar nada.
- **Sin shell ni `sudo`.** Se lanza el `mr` del runtime con stdin cerrado; la salida se ve en vivo.
- **Resuelto solo si la verificación pasa.** Si el comando termina bien pero la verificación no,
  el resultado es «No resuelto». Tras cualquier acción que cambia algo, el panel recomprueba.
- **`mr repair` no está**: necesita un payload verificado (`--source`, ver
  [repair-contract.md](repair-contract.md)) que el panel no tiene; reinstalar el runtime cubre
  ese caso. Desinstalar tampoco está.

El historial guarda las últimas 200 ejecuciones, simulaciones incluidas, con el comando, el
código de salida, la duración, las últimas líneas de salida y la verificación, en
`${XDG_STATE_HOME:-~/.local/state}/machineroom/panel/journal.jsonl`.

## Aprender

La pestaña «Aprender» prueba qué skill respondería a una frase: escribe lo que le pedirías a un
agente y el panel ejecuta `mr route "<frase>" --catalog <runtime> --top 3 --json` contra el
catálogo instalado. Enseña las tres skills con su puntuación (léxica: compara palabras, no es una
probabilidad) o dice que ninguna responde. Sirve para aprender a pedir las cosas y para encontrar
frases que el `intent-map` no cubre. La frase se limpia antes (sin controles, sin guiones al
principio para que `mr` no la lea como opción, 400 caracteres como mucho) y se pasa sin shell.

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
- `machineroom-panel --hidden` arranca directamente en la bandeja (si no hay bandeja, abre la ventana).

## Escritorio: notificaciones, Waybar y autoarranque

**Notificaciones.** Cuando una comprobación nueva deja un piloto en rojo y antes no lo estaba,
el panel manda una notificación de escritorio (en Omarchy la muestra mako) con el piloto y el
primer error. No avisa por ámbar, ni al arrancar, ni con el dato guardado, ni mientras el piloto
siga en rojo.

**Waybar.** `machineroom-panel status --format waybar` lee el último estado guardado y no lanza
`mr doctor` (unos 18 ms, casi todo carga de bibliotecas). Devuelve `text`, `alt` (el color del
peor piloto), `class` (el color, más `stale` si el dato tiene más de 30 minutos) y un `tooltip`
con cada piloto. Módulo de ejemplo para `~/.config/waybar/config.jsonc`:

```jsonc
"custom/machineroom": {
  "exec": "machineroom-panel status --format waybar",
  "return-type": "json",
  "interval": 15,
  "on-click": "machineroom-panel",
  "tooltip": true
}
```

Y en `~/.config/waybar/style.css`:

```css
#custom-machineroom.green {
  color: #22a447;
}
#custom-machineroom.blue {
  color: #1677ff;
}
#custom-machineroom.amber {
  color: #e69a00;
}
#custom-machineroom.red {
  color: #e0352b;
}
#custom-machineroom.stale {
  opacity: 0.5;
}
```

Clic en el módulo abre el panel, o enfoca el que ya está abierto. `status` sin `--format` da una
línea para la terminal y `--format json` el estado completo.

**Autoarranque.** `machineroom-panel autostart enable` escribe
`${XDG_CONFIG_HOME:-~/.config}/autostart/machineroom-panel.desktop`, que arranca el panel en la
bandeja con la sesión (en Hyprland/Omarchy hace falta un lanzador de autostart XDG, o añadir
`exec-once = machineroom-panel --hidden` a la configuración). `autostart disable` lo borra y
`autostart status` dice si está.

**Hyprland.** La clase de la ventana es `machineroom-panel` (comprobado en X11; en Wayland debería ser el mismo `app_id`, sin verificar). Para que flote, añade una regla de
ventana con esa clase en la sintaxis de tu versión de Hyprland
([reglas de ventana](https://wiki.hypr.land/configuring/core/rules/window-rules/)), que ha cambiado
varias veces.

## Teclado

| Atajo     | Acción                                                 |
| --------- | ------------------------------------------------------ |
| `Ctrl+K`  | Paleta de comandos: vistas, comprobar, acciones y tema |
| `Ctrl+R`  | Comprobar ahora (no recarga la ventana)                |
| `1` … `5` | Ir a la vista de ese número (fuera de campos de texto) |
| `←` `→`   | Cambiar de pestaña con el foco en las pestañas         |
| `Esc`     | Cerrar el diálogo (no mientras corre una acción)       |

Cada vista tiene su dirección: `#/estado`, `#/diagnostico`, `#/mantenimiento`, `#/aprender`, `#/docs`. La pestaña de documentación acepta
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
cache, el vigilante y el icono de la bandeja; los de `tests/actions.rs`, el catálogo cerrado,
el cerrojo, la verificación y el historial con un `mr` falso que registra cada argv; los de
`tests/desktop.rs`, las notificaciones, el módulo de Waybar y el autoarranque; los de
`tests/learn.rs`, los consejos y el probador de enrutado.

El frontend se prueba sin WebKitGTK: `ui/tests/frontend.test.mjs` sirve `ui/src` y sustituye
`window.__TAURI__` por un simulacro. Necesita Playwright con Chromium:

```bash
npm i -g playwright && npx playwright install chromium
NODE_PATH="$(npm root -g)" node --test ui/tests/*.test.mjs
```

En Omarchy, `bash scripts/test-omarchy.sh` lanza todo lo anterior y además el panel real
(`scripts/tests/test_panel_desktop.sh`); las pruebas manuales del escritorio están en
[pruebas-omarchy.md](pruebas-omarchy.md).

## Instalar en Arch

```bash
cd packaging/arch/panel-git
makepkg -si
```

El paquete `machineroom-panel-git` instala el binario, la entrada `.desktop` y el icono.
No incluye el runtime: el panel lee el que instala `mr install` (o `machineroom-git`).

## Límites

- El panel solo ejecuta las acciones de «Mantenimiento». Desinstalar, `mr repair` con payload y
  lo que pida `sudo` siguen en la terminal ([install.md](install.md)).
- Azul significa que el proceso del agente existe, no que esté usando una skill en ese momento.
- Codex no tiene piloto: queda fuera de la instalación única ([ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md)).
