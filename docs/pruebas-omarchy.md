# Pruebas locales en Omarchy

### Propósito de este documento

- **Objetivos:** validar MachineRoom de punta a punta en una máquina Omarchy (Arch + Hyprland) antes de usarlo a diario: primero todo lo automatizable con un solo comando, después lo que solo se puede comprobar mirando la pantalla.
- **Estructura:** Esta meta-sección → Preparar la máquina → Batería automática → Pruebas manuales (instalación, agentes, panel, escritorio, documentación, autorreparación, coste) → Registro de resultados → Problemas conocidos.
- **Contenido a integrar según contexto:** los comandos de instalación viven en [install.md](install.md) y el comportamiento del panel en [panel.md](panel.md); aquí solo se dice qué probar y qué resultado esperar. Si una etapa nueva entra en `scripts/test-omarchy.sh`, añádela a la tabla de la batería.

Reglas de lectura de resultados, iguales que en la CI: `pass` solo si la prueba se ejecutó y pasó;
una dependencia que falta es `not_run` o `blocked`, nunca `pass`.

## Preparar la máquina

1. Paquetes del sistema (Omarchy ya trae Hyprland, Waybar y mako):

   ```bash
   sudo pacman -S --needed base-devel git make jq rustup uv nodejs npm python \
     webkit2gtk-4.1 gtk3 librsvg libayatana-appindicator xdotool
   rustup default stable
   ```

   Si ya tienes el paquete `rust` en lugar de `rustup`, vale igual.

2. Playwright para los tests del frontend del panel (fuera de pacman):

   ```bash
   npm i -g playwright && npx playwright install chromium
   ```

3. Los tres agentes, si quieres las pruebas de descubrimiento real: `claude`, `grok` y `opencode`
   en el `PATH`. Sin ellos esas etapas salen `not_run`, que es correcto.

4. Clona el repositorio (o actualiza tu copia) y sitúate en la rama que quieras probar.
   La batería instala desde **HEAD**: haz commit de lo que quieras incluir.

## Batería automática

```bash
bash scripts/test-omarchy.sh            # todo (15–30 min la primera vez, por la compilación)
bash scripts/test-omarchy.sh --quick    # sin matriz e2e, convivencia ni agentes reales
bash scripts/test-omarchy.sh --list     # etapas disponibles
bash scripts/test-omarchy.sh --only panel-build,panel-desktop
```

Lánzala desde una terminal de la sesión de Hyprland (no por SSH) para que la etapa del panel
pueda abrir la ventana. Cierra antes el panel si lo tienes abierto (bandeja → «Salir»): la
instancia única haría que la prueba enfocara tu panel en vez de abrir el suyo.

No toca tu `HOME` real ni la configuración de tus agentes: las instalaciones van a directorios
desechables y el panel usa una cache y una configuración aisladas. Sí escribe en el checkout
(`uv sync`, `npm ci`, `target/` de Cargo). La evidencia queda en
`~/.local/state/machineroom/omarchy-tests/<fecha>/`: un log por etapa y `summary.md`.

| Etapa             | Qué demuestra                                                                                      |
| ----------------- | -------------------------------------------------------------------------------------------------- |
| `deps`            | Comandos y paquetes de pacman presentes; si falta algo, imprime el `pacman -S` exacto              |
| `setup`           | `uv sync` y `npm ci` del checkout                                                                  |
| `static`          | Validación canónica (catálogo, enlaces, presupuesto de skills…), prettier y mypy                   |
| `python`          | pytest de `tools/` y de los scripts de skills                                                      |
| `runtime`         | `cargo test` del runtime `mr` (instalar, doctor, repair, update, rollback, MCP…)                   |
| `smoke`           | Runtime temporal construido desde el checkout responde                                             |
| `panel-unit`      | `cargo test` del panel: clasificación de pilotos, planificador, acciones, escritorio               |
| `panel-frontend`  | La interfaz del panel en Chromium con un backend simulado                                          |
| `payload`         | Payloads de release A y B construidos desde HEAD                                                   |
| `single-install`  | Instalación única en `~/.claude` para Claude Code, Grok Build y OpenCode, y su `mr doctor`         |
| `e2e-matrix`      | Por arnés: instalar → corromper → `mr repair` → `mr update` → `mr rollback` → desinstalar          |
| `claude-install`  | Claude Code: instalación, doctor, reparación, servidor MCP y `mr run`                              |
| `coexistence`     | `.claude`, `.grok` y `.cursor` juntos sin duplicados ni settings pisadas                           |
| `native-claude`   | El binario real `claude` carga el catálogo instalado                                               |
| `native-grok`     | El binario real `grok` lista el catálogo instalado                                                 |
| `native-opencode` | El binario real `opencode` descubre el catálogo (la batería da el opt-in)                          |
| `panel-build`     | El panel Tauri 2 compila en release contra WebKitGTK 4.1 de Arch                                   |
| `panel-desktop`   | Panel real: CLI, ventana, `hyprctl` ve la clase `machineroom-panel`, instancia única y piloto rojo |
| `installed`       | Solo lectura: `mr doctor` de la instalación real de esta máquina, si existe                        |

Código de salida: `0` todo pasa, `1` algo falla, `3` nada falla pero alguna etapa no se pudo
ejecutar. Para una etapa suelta, cada script de `scripts/tests/` tiene `--help`.

## Pruebas manuales

Hazlas en orden: cada bloque parte del estado que deja el anterior. Apunta el resultado en la
tabla del final. Lo que no puedas probar se marca `not_run` con el motivo.

### A. Instalación única real

| Id  | Paso                                                                                                                 | Resultado esperado                                                                         |
| --- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| A1  | Instala el runtime y los tres agentes con la [instalación única](install.md#instalación-única-para-los-tres-agentes) | Sale 0; un solo catálogo en `~/.claude/skills`; nada en `~/.cursor` ni `~/.agents`         |
| A2  | Ejecuta la verificación de la misma sección de [install.md](install.md)                                              | `outcome: pass`; los arneses que no tienes salen como motivos informativos, no como fallos |
| A3  | `bash scripts/test-omarchy.sh --only installed`                                                                      | `installed: pass`                                                                          |
| A4  | Repite la instalación                                                                                                | Idempotente: sale 0 y `mr doctor` sigue en `pass`                                          |

### B. Los tres agentes

En un proyecto cualquiera (por ejemplo `~/Work/prueba`), abre cada agente:

| Id  | Paso                                                                                        | Resultado esperado                                                                               |
| --- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| B1  | Claude Code: `claude`, escribe `/skills`                                                    | Aparecen las skills de MachineRoom una sola vez                                                  |
| B2  | Claude Code: «audita el rendimiento de esta web» (o una frase de `mr route`)                | Se activa la skill `web-performance` sin nombrarla                                               |
| B3  | Claude Code: `/mcp`                                                                         | El servidor `machineroom` está conectado                                                         |
| B4  | Grok Build (terminal): `grok`, pide «¿qué skills tienes?»                                   | Lista el catálogo de `~/.claude`, sin duplicados                                                 |
| B5  | Grok Build: invoca `/project-status`                                                        | La skill se carga y responde                                                                     |
| B6  | OpenCode: `opencode`, pide la lista de skills y de servidores MCP                           | Ve el catálogo de `~/.claude` y el MCP `machineroom`; sin skills propias en `~/.config/opencode` |
| B7  | En los tres: una frase en español de [routing.md](routing.md) (`mr route "<frase>" --json`) | Los tres eligen la misma skill que `mr route`                                                    |

### C. Panel: arranque y pilotos

Instala el panel con el paquete de [panel.md](panel.md#instalar-en-arch) (o usa el binario de
`panel-build`: `ui/src-tauri/target/release/machineroom-panel`).

| Id  | Paso                                                                                                                           | Resultado esperado                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| C1  | Ábrelo desde el lanzador de Omarchy (busca «MachineRoom»)                                                                      | Abre en menos de 1 s con icono propio; primero en cursiva «dato guardado, comprobando…» si hubo cache |
| C2  | Espera la primera comprobación                                                                                                 | Cuatro pilotos (Runtime, Claude Code, Grok Build, OpenCode) en verde                                  |
| C3  | Abre `claude` en otra terminal y espera ≤ 5 s                                                                                  | Claude Code pasa a azul; al cerrarlo vuelve a verde. Igual con `grok` y `opencode`                    |
| C4  | Ámbar: mueve un arnés fuera (`mv ~/.config/opencode ~/.config/opencode.bak`) y pulsa `Ctrl+R`                                  | OpenCode en ámbar o rojo según la comprobación; el hallazgo enlaza a su ficha de Diagnóstico          |
| C5  | Restaura (`mv ~/.config/opencode.bak ~/.config/opencode`) y `Ctrl+R`                                                           | Vuelve a verde; la cabecera dice qué se resolvió                                                      |
| C6  | Rojo: añade una línea al final de un `SKILL.md` instalado en `~/.claude/skills/` y pulsa `Ctrl+R`                              | Claude Code en rojo; el detalle nombra la skill y el digest. Borra la línea y `Ctrl+R`: verde         |
| C7  | Sin runtime: `MACHINEROOM_RUNTIME=/tmp/nada machineroom-panel`                                                                 | Runtime en rojo con «No hay runtime en /tmp/nada: instala MachineRoom»                                |
| C8  | Vigilante: mueve una skill fuera (`mv ~/.claude/skills/role-front /tmp/`) sin tocar el panel y espera ≤ 30 s; luego devuélvela | Claude Code pasa a rojo sin `Ctrl+R` y vuelve a verde al restaurarla                                  |
| C9  | Con algo en ámbar o rojo, mira «Qué hacer ahora» en Estado                                                                     | Hasta tres consejos; cada uno abre su acción, ficha o comando y ninguno ejecuta nada solo             |

### D. Panel: escritorio Omarchy

| Id  | Paso                                                                                                                                                             | Resultado esperado                                                                            |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| D1  | Con el panel abierto: `hyprctl clients -j \| jq '.[] \| select(.class \| test("machineroom")) \| {class, initialClass}'`                                         | `class` es `machineroom-panel` (en [panel.md](panel.md) figura como sin verificar en Wayland) |
| D2  | Añade una regla de ventana flotante para esa clase en tu configuración de Hyprland y recarga                                                                     | El panel abre flotante                                                                        |
| D3  | Bandeja: mira el módulo `tray` de Waybar                                                                                                                         | Icono del color del peor piloto, menú «Abrir panel», «Comprobar ahora», «Salir»               |
| D4  | Cierra la ventana (`Super+W` o la X)                                                                                                                             | Se oculta en la bandeja; el proceso sigue vivo                                                |
| D5  | Vuelve a lanzar `machineroom-panel`                                                                                                                              | Enfoca la ventana existente; no hay dos iconos en la bandeja                                  |
| D6  | Módulo de Waybar: copia el bloque `custom/machineroom` y su CSS de [panel.md](panel.md#escritorio-notificaciones-waybar-y-autoarranque) y reinicia Waybar        | Punto del color correcto; tooltip con los cuatro pilotos; clic abre o enfoca el panel         |
| D7  | Deja el panel cerrado más de 30 min y mira el módulo                                                                                                             | Clase `stale`: punto atenuado                                                                 |
| D8  | Notificación: con el panel en verde, repite C8 (sin `Ctrl+R`)                                                                                                    | mako muestra una notificación con el piloto y el primer error, una sola vez                   |
| D9  | Con el piloto aún en rojo, pulsa `Ctrl+R` varias veces                                                                                                           | No llegan más notificaciones                                                                  |
| D10 | Autoarranque: `machineroom-panel autostart enable`; en Omarchy añade además `exec-once = machineroom-panel --hidden` a tu autostart de Hyprland; reinicia sesión | El panel arranca en la bandeja sin abrir ventana                                              |
| D11 | `machineroom-panel autostart disable` y quita la línea `exec-once`                                                                                               | Tras reiniciar sesión no arranca                                                              |

### E. Tema y accesibilidad

| Id  | Paso                                                                                                | Resultado esperado                                                                                        |
| --- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| E1  | Selector de tema en «Sistema»; `gsettings set org.gnome.desktop.interface color-scheme prefer-dark` | El panel pasa a oscuro sin reiniciar                                                                      |
| E2  | `gsettings set org.gnome.desktop.interface color-scheme prefer-light`                               | Pasa a claro                                                                                              |
| E3  | Cambia el tema de Omarchy desde su menú (uno claro y uno oscuro)                                    | Con «Sistema» el panel sigue al tema; con «Claro»/«Oscuro» se queda fijo                                  |
| E4  | Cierra y abre el panel                                                                              | Recuerda la elección de tema                                                                              |
| E5  | Teclado: `Ctrl+K`, `Ctrl+R`, `1`…`5`, `←` `→` en las pestañas, `Esc` en un diálogo                  | Cada atajo hace lo que dice [panel.md](panel.md#teclado); el foco siempre se ve                           |
| E6  | Los cuatro colores en claro y en oscuro                                                             | Se distinguen también por texto («Correcto, en reposo», «En funcionamiento», «Hay avisos», «Hay errores») |

### F. Diagnóstico y autorreparación

| Id  | Paso                                                                       | Resultado esperado                                                                                             |
| --- | -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| F1  | Repite C6 (sin deshacerlo), abre «Diagnóstico» y despliega la comprobación | Qué es, por qué importa, detalle, remedio con `--dry-run`, comando para reproducir y enlace a la documentación |
| F2  | «Arreglar…» → simulación                                                   | Se ve la salida del `--dry-run` en vivo; no cambia nada                                                        |
| F3  | «Arreglar…» → ejecutar y confirmar                                         | «Resuelto» solo tras la verificación; Claude Code vuelve a verde                                               |
| F4  | Durante F3, intenta lanzar otra acción o cerrar el diálogo                 | Se rechaza: una acción a la vez                                                                                |
| F5  | «Copiar informe» y pégalo en un editor                                     | Markdown con estado y remedios; `$HOME` aparece como `~`                                                       |
| F6  | Mantenimiento → «Buscar actualización»                                     | Informa de la versión disponible sin cambiar nada                                                              |
| F7  | Revisa `~/.local/state/machineroom/panel/journal.jsonl`                    | Una línea por ejecución (simulaciones incluidas) con comando, código, duración y verificación                  |

### G. Documentación en el panel

En `main` la pestaña «Documentación» todavía no tiene contenido (llega con el paso del plan que
la completa). Hasta entonces G1–G3 son `not_applicable` con ese motivo.

| Id  | Paso                                                  | Resultado esperado                                     |
| --- | ----------------------------------------------------- | ------------------------------------------------------ |
| G1  | Abre la pestaña «Documentación» (`5`)                 | Índice de `docs/` y del catálogo de skills del runtime |
| G2  | Busca «rollback»                                      | Encuentra [install.md](install.md) y la sección exacta |
| G3  | Desde una ficha de Diagnóstico, sigue «documentación» | Abre `#/docs/<ruta>#<ancla>` en la sección correcta    |

### H. Coste de tokens

| Id  | Paso                                                              | Resultado esperado                                                                           |
| --- | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| H1  | Etapa `static` de la batería                                      | `pass`: incluye el presupuesto de descripciones de skills                                    |
| H2  | Claude Code en un proyecto vacío: `/context`                      | Las skills de MachineRoom ocupan poco (solo nombre y descripción hasta que se usan); anótalo |
| H3  | Pide una tarea que active una skill y vuelve a mirar `/context`   | Solo esa skill carga su cuerpo                                                               |
| H4  | Pestaña «Aprender» (`4`): escribe «audita la seguridad de mi web» | Muestra la skill elegida y su puntuación, la misma que `mr route`                            |

### I. Actualización y vuelta atrás reales

Solo si hay una release más nueva que la instalada. Sigue [install.md](install.md) (actualización
y rollback) y comprueba tras cada paso que el panel recomprueba solo y queda en verde, y que el
historial de Mantenimiento lo registra.

## Registro de resultados

Copia esta tabla en el PR o la incidencia, con `summary.md` de la batería:

| Bloque         | Resultado (pass / fail / not_run / not_applicable) | Notas |
| -------------- | -------------------------------------------------- | ----- |
| Batería        |                                                    |       |
| A. Instalación |                                                    |       |
| B. Agentes     |                                                    |       |
| C. Pilotos     |                                                    |       |
| D. Escritorio  |                                                    |       |
| E. Tema y a11y |                                                    |       |
| F. Reparación  |                                                    |       |
| G. Docs        |                                                    |       |
| H. Coste       |                                                    |       |
| I. Update      |                                                    |       |

## Problemas conocidos

- **Ventana en blanco en Wayland** (frecuente con NVIDIA): lanza con
  `WEBKIT_DISABLE_DMABUF_RENDERER=1 machineroom-panel`. Si así funciona, anótalo en el registro.
- **Sin icono en la bandeja:** comprueba que tu Waybar tiene el módulo `tray`; sin bandeja,
  cerrar la ventana cierra el panel (es lo esperado).
- **`panel-desktop` sale `not_run`:** no hay `WAYLAND_DISPLAY` (lanzaste por SSH) o ya había un
  panel abierto.
- **`native-*` salen `not_run`:** falta el agente en el `PATH`, o OpenCode no es V2.
