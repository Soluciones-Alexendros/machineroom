# Changelog

Todas las versiones notables de este repositorio se documentan aquí. Formato: [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/). Versionado: [SemVer 2.0.0](https://semver.org/spec/v2.0.0.html).

La versión `2.1.0` de `package.json` no se publicó (no hubo tag ni sección de changelog). Su contenido queda absorbido en 2.2.0.

## [Unreleased]

## [12.10.8] - 2027-01-02

### Changed

- CI: el job `gates` instala `bats` con `npm ci`, y `run-validation.sh` lanza ahí los tests de los scripts de shell, que antes salían `not_run`. Los tests ya no dependen de las variables de entorno de quien los lanza.

## [12.10.7] - 2026-12-28

### Fixed

- La referencia viva de harnesses describe el gancho actual de Cursor como `mr hook shell-gate --protocol cursor`, no como `shell_gate.py`. `project-machineroom` 4.0.3 -> 4.0.4.

## [12.10.6] - 2026-12-22

### Fixed

- `postura_seguridad.sh`: `lockdown` daba todos los modos del kernel y no el activo; `sshd` salía `inactivo` siempre en Arch, donde la unidad no se llama `ssh`; una unidad parada o fallida salía como `?`; «No rules» de auditd contaba como una regla; `ufw` sin instalar salía `sin sudo`, y `--json` perdía líneas de `aa-status`. Landlock se lee ahora de la lista de módulos activos.
- `gate-husky.sh`: el `pre-commit` que instala solo llama a los scripts que declara `package.json`; antes llamaba siempre a `typecheck` y `test`, y sin ellos fallaban todos los commits. Reconoce `bun.lock`.
- `dep-health.sh` y `complexity-and-dup.sh`: si falta la herramienta o `npm audit` devuelve un error, sale `not_run`; antes, sección vacía o «High/Critical: 0». Ya no se descarga ESLint si el proyecto no lo tiene.
- `scripts/coverage.sh`: si los tests de Python fallan, ya no queda informe de cobertura y el carril sale `not_run`.
- `scripts/smoke.sh`: un manifiesto ilegible o sin versión ya no da `OK`.
- `scripts/diagrams.sh`: no borra el clon que se indique en `ARCHIFY_DIR` si está en otro commit; para con un error. Un catálogo ilegible también para antes de clonar.
- `scripts/package-standalone-skill.sh`: una opción sin valor da un error claro y se copian los documentos citados con comillas en el nombre.

### Changed

- Tests de F5, tercera parte ([plan](tasks/plan-tests-unitarios.md)): 50 tests de los scripts de shell con `bats` (`make test-shell`, dependencia de desarrollo nueva) y 6 del invitado del sandbox con bubblewrap real. `run-validation.sh` lanza ambos y dice `not_run` si falta la herramienta.

## [12.10.5] - 2026-12-22

### Security

- `clean_routine.py`: las rutas y los parámetros van citados. Con un espacio en la ruta de `HOME`, la limpieza de `~/.cache` podía borrar fuera de ella.
- `snapshot_state.py` y `forense_collector.py`: el identificador, `--since`, `--key` y `--pid` ya no pueden colar una orden en el shell. `apparmor_lifecycle.py` valida el nombre del perfil.
- `session_logger.py`: un salto de línea ya no puede falsificar una entrada, `--session-id` no sale de su directorio y el respaldo deja de ser una ruta fija en `/tmp`.
- `audit_page.py`: solo descarga por `http(s)`; antes aceptaba `file://`.
- `scan_orchestrator.py`: ya no llama a `freshclam`, que descargaba firmas en una orden de solo lectura.

### Fixed

- Auditorías de `local-maintenance`: si la orden falta o falla, el control sale `SKIP` y no `PASS` (actualizaciones, huérfanos, caché, kernel, journal, servicios, SSH). Las órdenes se ejecutan en inglés, porque varios controles leían texto traducido.
- `PKG-01` en Arch cuenta las actualizaciones pendientes como `WARN`. Antes las comparaba con los titulares de Arch News y siempre daba `PASS`.
- `NET-04` reconoce `[::]:22` y `*:22` como SSH abierto a todas las interfaces. `ARC-07` y `PKG-04` buscaban un texto que `pacman` y `fwupdmgr` no escriben. `LOG-06` y `LOG-08` contaban varias veces el mismo error.
- `clean_routine.py`: si no se pueden quitar los huérfanos, la acción falla en vez de darse por buena. Que no haya firmware que actualizar deja de ser un fallo, y un bloqueo por falta de aprobación sale con 3. En Arch con `apt` instalado se usa `pacman`.
- `snapshot_state.py`: la copia de `/etc` ya no falla si no existe alguno de los ficheros previstos o el anillo de `pacman` no es legible, y un snapshot existente no se sobrescribe.
- `report_render.py`: el informe ya no se rompe cuando no hay nota, incluye Estabilidad, escapa los datos y respeta `-o ./informe`.
- `scan_orchestrator.py` y `vulns_check.py`: un escáner que falla sale como `error` y, sin escáneres, no se concluye «sin candidatos». `debsums` ya informa de los ficheros cambiados.
- `forense_collector.py` recoge los intentos de acceso de OpenSSH 9.8 y posteriores, con fecha ISO y avisando si recorta. `harden_plan.py` incluye la falta de firewall.
- `project-status`: un `.env` ignorado por git ya no pone el semáforo en rojo, solo cuenta la última ejecución de cada workflow, y los `*.pyc`, `*.so` y similares versionados se detectan. Una tubería o un manifiesto que no es UTF-8 ya no detienen el escaneo.
- `web-compliance`: `Disallow: /` para un bot concreto no cuenta como bloqueo total; un `<label>` que envuelve su campo vale; el texto de `<script>` y `<style>` no cuenta como contenido; se lee `@graph` en JSON-LD.

### Changed

- Tests de F5, segunda parte ([plan](tasks/plan-tests-unitarios.md)): scripts de `local-maintenance`, `local-security`, `project-status` y `web-compliance`.

## [12.10.4] - 2026-12-22

### Security

- `release_coherence.py`: la regla de acciones fijadas por SHA no miraba los pasos escritos como `- uses: …`, la forma habitual. Ahora `- uses: actions/checkout@v4` falla.
- `private_denylist.py`: una variable vacía (`MACHINEROOM_PRIVATE_PATTERNS=""`) tapaba a `HYGIENE_DENYLIST` y el control salía como `not_run`. La coma de un cuantificador (`x{2,4}`) ya no parte el patrón en dos que nunca coinciden.
- `skill_spec.py`: el error de patrón privado ya no imprime el patrón; un patrón inválido es un error y no una traza.
- `readiness audit`: si detecta un token de GitHub sin tachar, ya no lo deja escrito en `evidence.json`.

### Fixed

- `hygiene.py`, `naming_gate.py` y `skill_spec.py` daban OK sin revisar nada si el repo estaba dentro de una carpeta excluida (`venv`, `plans`, `.worktrees`…).
- `hygiene.py`: detecta los ficheros dentro de `.pytest_cache/` y `.archivado*/`. Los enlaces con título, `<…>` o `%20` ya no salen como rotos, y `/ruta` se busca en el repo y no en la raíz del sistema.
- `readiness verify-release`: reconoce el bundle que escribe cosign v3 y comprueba su digest (antes rechazaba los de este repo); lee `SHA256SUMS` en modo binario y nombres con espacios; sin artefacto da `FAIL` y no una traza.
- `skill-index`: un `---` dentro de la descripción ya no corta el frontmatter, y un fallo de `mr validate` se muestra como error.
- `agents.py` y `project_stack.py` salían con 1 sin decir el motivo si faltaba el registro o `project.yaml`.
- `skill-router --interactive` dice que se abstiene en vez de callar. YAML o JSON mal formados en `release_coherence.py`, `skill_spec.py` y `readiness` dan un error claro.

### Changed

- Tests de F5, primera parte ([plan](tasks/plan-tests-unitarios.md)): validadores, `skill-index`, `skill-router`, `readiness` y `native_hook.py`.

## [12.10.3] - 2026-12-22

### Fixed

- `mr doctor --native`: un cliente que se cierra a mitad de la consulta (por ejemplo, un Codex sin `app-server`) ya no mata a `mr` sin informe; sale como `blocked`.
- `mr doctor --harness cursor --native`: si `.cursor/hooks.json` era un enlace, la sonda lo deja como enlace y no como copia. Un `agent` que no responde a `--version` ya no se describe como ausente del `PATH`.
- Panel: si `mr doctor` no devuelve un informe, los agentes salen en ámbar («Sin comprobar») y el runtime en rojo. Antes salían en verde.
- Panel: una acción cuya salida no es UTF-8 ya no se corta a medias, y «Comprobar ahora» espera a una comprobación nueva aunque hubiera otra en marcha.
- Panel: al llegar a Diagnóstico desde un enlace se puede escribir en el buscador; antes cada pulsación devolvía el foco a la ficha. Los filtros se mueven con las flechas.
- Panel: con un diálogo abierto no se abre otra acción ni la paleta, ni se cambia de vista. Un error al comprobar o al activar el autoarranque se queda a la vista.
- Panel: el informe exportado solo abrevia tu `$HOME`, no rutas que empiezan igual (`/home/ana` y `/home/anabel`); los comandos copiados llevan comillas si hacen falta; el autoarranque escapa `%` y las rutas XDG relativas se ignoran.

### Changed

- Tests del grupo D del [plan](tasks/plan-tests-unitarios.md) (F4): `mr doctor` y panel. La lógica de los comandos del panel vive en `ui/src-tauri/src/commands.rs`, sin ventana.

## [12.10.2] - 2026-12-22

### Fixed

- El servidor MCP de MachineRoom no arrancaba en Claude Code ni en Grok: el comando `${MACHINEROOM_RUNTIME:-$HOME/...}` no lo expande ninguno de los dos. Los snippets usan ahora `${HOME}/...`, la instalación de usuario escribe la ruta absoluta del runtime en `~/.claude.json` y la reinstalación migra la entrada antigua sin conflicto.
- `mr doctor --user --native` de Claude Code fallaba siempre: arrancado desde HOME, Claude carga `~/.claude/skills` como skills de usuario (`user=`), no de proyecto.
- `mr doctor --user` marcaba `claude-code-settings` en fallo en cuanto Claude Code reescribía `~/.claude.json`, su fichero de estado; ahí solo se comprueba la clave de MachineRoom.
- `mr uninstall --harness claude-code --user` dejaba `~/.claude.json` vacío (0 bytes, JSON inválido) cuando solo contenía la entrada de MachineRoom; ahora queda `{}`.
- Dos tests (`promote`, `bump.py`) comparaban mensajes de git en inglés y fallaban con git en otro idioma; fijan `LC_ALL=C`.

## [12.10.1] - 2026-12-21

### Security

- `risk_gate.py` (`local-maintenance` 9.0.6): daba R0 (permitir) a comandos peligrosos escritos de otra forma. Ahora reconoce `env` y las opciones de `sudo`/`doas` (`env X=1 rm -rf /`, `sudo -n pacman -Syu`), cualquier forma de `rm` recursivo (`-fr`, `-r -f`, `--recursive`, `--`) y las redirecciones o `tee` a una ruta protegida desde un comando de solo lectura (`cat x > /etc/fstab`). También clasifica cada orden encadenada con `;`, `&`, `&&`, `||`, `|` o salto de línea y se queda con el riesgo más alto (`true; mkfs.ext4 /dev/sda` es R3), y bloquea `curl … | bash` y `| sudo sh`.

### Fixed

- Shell gate de Rust: divide las palabras y normaliza `//` igual que la implementación de Python; tres formas raras de `rm -rf` recibían un veredicto distinto en cada una.
- `create_snapshot`: una lista de orígenes inválida ya no deja un directorio vacío que impedía reutilizar ese `snapshot_id`.

### Added

- Tests de F1 (seguridad y ejecución, [plan](tasks/plan-tests-unitarios.md)): `tools/execution`, `risk_gate.py` y, en el runtime, `deny_list`, `hook`, `release_lock`, `sandbox`, `activation`, `registered`, `toolchain` y los manejadores de operador.
- `runtime/tests/deny_list_parity.rs`: la misma tabla de comandos pasa por el gate de Rust y por `tools/execution/deny_list.py` y exige el mismo veredicto y mensajes.

### Changed

- `sandbox::check_scope` separa la lectura de `/proc` y `/sys` de la comprobación, para probar cada límite sin cgroup real.

### Removed

- `tools/execution/evidence.py`: funciones privadas `_lstat_type` y `_path_confined`, sin uso.

## [12.10.0] - 2026-12-21

### Added

- `mr plan close [--repo DIR] [--force]`: cierra el plan activo para que el proyecto admita otro. Si quedan tareas sin completar exige `--force`; con una ejecución en curso no cierra. Conserva evidencia, recibos y parches, y anota el plan en `closed_plans` de `status.yaml` (los 50 últimos). Antes un segundo plan en el mismo proyecto se rechazaba sin ninguna orden que lo desbloqueara.

### Fixed

- `mr promote` admite por fin lo que genera `mr run`: el manifiesto de integración se guardaba sin `schema_version` y la promoción lo rechazaba siempre. También acepta las ejecuciones ya guardadas.
- `mr run` con `on_failure: continue-independent`: si una tarea falla, las que dependen de ella salen como `blocked` y las independientes siguen. Antes el plan entero se cortaba con un error.
- `mr run`: una tarea que no se puede registrar como completada ya no aparece en `integrated.manifest.json` ni pasa su parche a las siguientes, y un error al reanudar no deja un worktree de Git registrado en el proyecto.
- `mr plan --harness` con un agente no admitido lo dice y enumera los válidos, en vez de avisar de que «el plan guardado ha cambiado».
- `mr route --context` lee la fase de `status.yaml` también con comentarios (como en la plantilla), comillas o en el JSON que escribe el runtime, y reconoce ficheros modificados con espacios o acentos.
- `workspace-router/run.py`: una fase marcada con `--awaiting-agent` se puede cerrar con `--complete` y su evidencia; antes ninguna orden de la CLI la desbloqueaba.
- `workspace-router/run.py`: un `project.yaml` o `status.yaml` ilegible, o `handoffs` con otra forma, da un error claro y no una traza.
- `tools/contracts`: YAML mal formado, ids o efectos que no son texto, acciones que no son objetos y un `--root` sin `skills/` se informan como errores de contrato. `plan_runtime.py` informa también del tiempo agotado.

### Changed

- Tests del grupo C del [plan](tasks/plan-tests-unitarios.md) (F3): planes nativos, worker, planificador, recibos, catálogo, router, `tools/workspace-router`, `tools/contracts` y `tools/plan_runtime.py`.

## [12.9.3] - 2026-12-21

### Security

- `mr uninstall` solo borra skills cuyo nombre es una ruta segura y cuyo digest coincide con el del manifiesto. Antes, un manifiesto alterado en un repositorio podía hacer que borrara cualquier directorio (rutas absolutas, `../`, nombre vacío o sin digest).
- `mr uninstall` de proyecto ya no edita ficheros de configuración fuera del repositorio.
- La copia `.bak` de las migraciones ya no se escribe a través de un enlace simbólico plantado.

### Fixed

- Instalación de arnés: el diario se guarda antes de mover nada, y un fallo al fusionar hooks o MCP deshace también `.mcp.json`, el manifiesto y las copias.
- `--dry-run` no escribe en disco: con una instalación interrumpida pendiente avisa en lugar de recuperarla.
- `mr uninstall` de una instalación antigua sin `kind` ya no aborta con un panic.
- `mr promote --apply` acepta parches que dependen unos de otros y deshace los ya aplicados si uno falla.
- `mr repair` repara un binario en ejecución (antes «Text file busy»), deja el inventario para el final y, como `mr diagnose`, informa `not_run` si una skill del runtime no se puede leer en vez de abortar.
- Migración de `project.yaml`: un fichero que empieza por `---` ya no queda partido en dos documentos.
- `tools/harness/runtime.py`: los hooks de Cursor apuntan a la ruta definitiva y no al directorio temporal de instalación.
- `bump.py --check` y `cut_tag.py --check-repo` fallan si no pueden comparar con la base (antes daban por bueno el cambio); `bump.py --root` se respeta también para el CHANGELOG.

### Changed

- Tests del grupo B del [plan](tasks/plan-tests-unitarios.md) (F2): instalación, actualización, reparación, promoción, migraciones, CLI `mr`, `tools/harness` y `tools/version`.

### Removed

- Funciones sin uso en `tools/harness/{installer,runtime,subprocess_run}.py`.

## [12.9.2] - 2026-12-21

### Added

- `make coverage` (`scripts/coverage.sh`): cobertura de Python (ramas y subprocesos, `config/coverage.toml`), del runtime y del panel Tauri, comparada con `config/coverage-baseline.json` por `tools/validate/coverage_ratchet.py`, que falla si un fichero pierde cobertura y da `not_run` si falta un carril ([plan](tasks/plan-tests-unitarios.md)).

### Changed

- `make test` ejecuta la misma suite que la CI (`pytest` desde la raíz).
- Tests del runtime: los que lanzan `mr` con el entorno vacío conservan `LLVM_PROFILE_FILE`, así la cobertura del runtime deja de perder ejecuciones (78,3% real frente al 59,5% medido antes).

### Removed

- `tools/harness/activation.py` y `tools/harness/base.py`, sin uso desde v11.0.0.

## [12.9.1] - 2026-12-21

### Added

- `scripts/test-omarchy.sh`: lanza todas las pruebas automáticas en una máquina Omarchy/Arch (dependencias de pacman, validación, pytest, runtime, panel, instalación única, matriz e2e, agentes reales, panel de escritorio y `mr doctor` de la instalación real en solo lectura) con `pass`/`fail`/`not_run` por etapa y evidencia en `~/.local/state/machineroom/omarchy-tests/`.
- Tests: `test_panel_desktop.sh` (binario real del panel: CLI, ventana, clase en `hyprctl`, instancia única y paso a rojo), `test_claude_native.sh` (descubrimiento real de Claude Code, estricto) y `build_local_payloads.sh` (payloads A/B desde HEAD).
- [docs/pruebas-omarchy.md](docs/pruebas-omarchy.md): preparación y pruebas manuales en Omarchy con resultado esperado y hoja de registro.

### Fixed

- `mr doctor`: un directorio de skills ajeno ya no cuenta como instalación, y los duplicados ajenos sin superficies instaladas son aviso, no error.
- Prueba nativa de OpenCode y diagnóstico de dependencias en Omarchy.

## [12.9.0] - 2026-12-20

### Added

- Panel: bloque «Qué hacer ahora» en Estado con los tres consejos más urgentes (`advice.rs`): arreglar lo que está en rojo o ámbar, revisar una acción que no resolvió, comprobar si el dato es viejo, buscar actualización, activar el autoarranque y probar frases. Cada consejo abre la acción, la ficha o el comando que propone; ninguno ejecuta nada solo ([docs/panel.md](docs/panel.md#qué-hacer-ahora)).
- Panel: pestaña Aprender (`#/aprender`, tecla `4`) con un probador de enrutado: escribe una frase y ve qué skill se activaría y con qué puntuación (`mr route --top 3` contra el catálogo instalado), con frases de ejemplo.

### Changed

- Cabecera del panel ajustada para que las cinco pestañas quepan en la ventana por defecto (980 px).

### Fixed

- Panel: contraste AA en botones rellenos, insignias de error y «nuevo» y enlaces de las fichas (azul de acento `#0f62d6`, enlaces claros en tema oscuro), bloques de comando desplazables con el teclado y orden de encabezados en Mantenimiento. axe-core (WCAG 2.1 AA y buenas prácticas) no da ninguna infracción en las vistas Estado, Diagnóstico, Mantenimiento, Aprender ni en el diálogo de acción, en tema claro y oscuro.

## [12.8.0] - 2026-12-20

### Added

- Panel: notificación de escritorio cuando un piloto pasa a rojo, con el piloto y el primer error. No avisa por ámbar, al arrancar, con el dato guardado ni mientras siga en rojo.
- `machineroom-panel status [--format waybar|json|text]`: lee el último estado guardado sin lanzar `mr doctor` (unos 18 ms). Con `waybar` devuelve el JSON de un módulo `custom` (color del peor piloto, `stale` si el dato tiene más de 30 min y tooltip por piloto). Ejemplo de módulo y estilos en [docs/panel.md](docs/panel.md#escritorio-notificaciones-waybar-y-autoarranque).
- `machineroom-panel autostart enable|disable|status` (entrada XDG en `~/.config/autostart`) y `--hidden` para arrancar en la bandeja.

### Changed

- La ventana del panel nace oculta y se muestra al terminar de arrancar; con `--hidden` y bandeja disponible, se queda en la bandeja.

## [12.7.0] - 2026-12-20

### Added

- Panel: pestaña Mantenimiento (`#/mantenimiento`, tecla `3`) con un catálogo cerrado de acciones `mr`: diagnosticar el runtime, buscar actualización, reinstalar un agente o todos, reinstalar o sincronizar el runtime, actualizar y volver a la versión anterior. El frontend solo envía el id; el comando lo arma el backend (`ui/src-tauri/src/actions.rs`), sin shell ni `sudo`, una acción a la vez ([docs/panel.md](docs/panel.md#mantenimiento)).
- Panel: diálogo de acción con simulación (`--dry-run` o `mr update --check`), confirmación (escribir «actualizar» o «revertir» para las arriesgadas), salida en vivo y verificación posterior: «Resuelto» solo si la verificación pasa. Tras cada cambio, recomprueba.
- Panel: «Arreglar…» en las fichas de Diagnóstico cuyo remedio de `mr doctor` es una acción del catálogo, y acciones en la paleta (`Ctrl+K`).
- Panel: historial de las últimas 200 ejecuciones en `~/.local/state/machineroom/panel/journal.jsonl`, visible en Mantenimiento.

## [12.6.0] - 2026-12-20

### Added

- `mr doctor` explica cada comprobación: `title`, `why` y `doc` (enlace a la sección de la guía) en todas, y `fix` con el comando de remedio (`argv` y su `dry_run`) en las que no pasan. Los remedios solo son reinstalaciones idempotentes (`mr install --version …` para el runtime, `mr install --harness … --user --verify` para los agentes); lo que no tiene arreglo seguro (duplicados, superficies) queda como nota manual sin comando. Campos opcionales en `harness-report.schema.json`.
- Panel: vista Diagnóstico (`#/diagnostico`, tecla `2`) con todas las comprobaciones agrupadas por piloto, filtros (problemas, errores, avisos, todo), búsqueda, qué significa cada una, el remedio con su simulación para copiar, cómo reproducirla en terminal y enlace a la documentación. Marca lo nuevo y lo resuelto desde la comprobación completa anterior.
- Panel: «Copiar informe de diagnóstico» en Markdown o JSON, con `$HOME` sustituido por `~`, también desde la paleta (`Ctrl+K`). Cada hallazgo del Estado enlaza a su fila del Diagnóstico.

## [12.5.0] - 2026-12-20

### Added

- Panel: icono en la bandeja del color del peor piloto, con «Abrir panel», «Comprobar ahora» y «Salir»; cerrar la ventana la deja en la bandeja si la hay. Instancia única: relanzar el panel enfoca la ventana abierta.
- Panel: paleta de comandos (`Ctrl+K`) y atajos (`Ctrl+R` comprueba sin recargar, `1`/`2` cambian de vista). Cada vista tiene dirección propia (`#/estado`, `#/docs/<ruta>#<ancla>`).
- Tests del frontend del panel con un `window.__TAURI__` simulado (`ui/tests/frontend.test.mjs`) y del planificador, la cache y el vigilante (`ui/src-tauri/tests/scheduling.rs`).

### Changed

- El panel abre al instante con el último estado guardado (`~/.cache/machineroom/panel/snapshot.json`) y deja de ejecutar `mr doctor` completo cada 30 s: barre `/proc` cada 5 s, `mr doctor --fast` cada 60 s y la comprobación completa al arrancar, cada 10 min, a demanda o cuando inotify ve un cambio en el runtime, los enlaces de skills, la configuración de OpenCode o el hook de pacman. En reposo pasa de 120 a 6 comprobaciones completas por hora ([docs/panel.md](docs/panel.md)). Es la fase F1 del [plan del panel v2](tasks/plan-panel-v2-rediseno.md).
- Frontend del panel en módulos ES sin bundler (`api`, `router`, `palette`, `keys`, `views/status`).

## [12.4.0] - 2026-12-20

### Added

- Panel de estado de escritorio en Tauri 2 (`ui/`, binario `machineroom-panel`): un piloto para el runtime y otro para cada agente de la instalación única (Claude Code, Grok Build y OpenCode). Verde es correcto y en reposo, azul en funcionamiento, ámbar avisos y rojo errores. Cada piloto lista las comprobaciones que no pasan. Los datos salen de `mr doctor --harness all --user` y `mr doctor --fast` del runtime instalado, y la actividad de `/proc`; el panel solo lee ([docs/panel.md](docs/panel.md)). Tema claro u oscuro a mano, o el del sistema, recordado entre sesiones.
- `packaging/arch/panel-git/PKGBUILD` (`machineroom-panel-git`) con entrada `.desktop` e icono para Arch/Omarchy.
- Tests de clasificación de pilotos con salidas reales de `mr doctor` (`ui/src-tauri/tests/classify.rs`).

## [12.3.0] - 2026-12-20

### Changed

- Las descripciones de las 18 skills se reescriben para el contexto: pasan de 7247 a 4897 caracteres (−32 %, unos 600 tokens menos en cada sesión de cada agente, porque Claude Code, Grok Build y OpenCode cargan todas las descripciones al arrancar). Mantienen `Use when`, la exclusión y los `→` a skills vecinas; las palabras clave de enrutado no cambian. Cada skill sube de parche.
- El contexto de `session-start` se presenta como "Machineroom contract" en lugar de "Machineroom Cursor contract", porque lo reciben los tres agentes.
- `web-owasp` (8.1.0) pasa a la edición **OWASP Top 10:2025** (Software Supply Chain Failures y Mishandling of Exceptional Conditions entran; SSRF se integra en Broken Access Control) con un procedimiento de revisión, un formato de hallazgos y una tabla que lleva cada categoría a su referencia. Antes la skill citaba la edición 2021 y la mitad de sus categorías eran títulos vacíos.
- `web-performance` (8.1.0) se reescribe para Lighthouse 13: umbrales de campo (p75) con TTFB, procedimiento medir → culpable → entrega → re-medir y las auditorías _insight_ que sustituyen a las antiguas. `lighthouse-guide.md` deja de usar `--budget-path`, que ya no existe, y pone los umbrales en las aserciones de Lighthouse CI.
- `project-architecture` (8.1.0) cambia herramientas inexistentes (`madric`, `source-metrics`, `dependency-crawl`) por las reales de cada stack (`madge`, `dependency-cruiser`, `pydeps`, `import-linter`, `cargo tree`, `cargo-modules`, `radon`, `scc`) y añade procedimiento y formato de salida.
- Las referencias que ningún `SKILL.md` enlazaba (25 en `web-owasp`, 9 en `local-maintenance` y `local-security`, 6 en `role-back`, 4 en `role-front`, 6 en `web-performance`) quedan enlazadas con una tabla de «cuándo leer qué», para que el agente las cargue solo cuando la tarea lo pide.
- `project-status` agrupa cinco resúmenes de una línea en `references/canon.md`; `verificacion-y-tests.md` pasa a `plan-testing` y `frontend-ui-ux.md` a `role-front`, donde se usan.

### Fixed

- El enrutador de intención (`mr route`, el hook `route-context` y `tools/skill-router/route.py`) solo suma un disparador cuando la frase entera aparece en la petición. Antes bastaba con que una palabra de la petición estuviera dentro de un disparador (`esta` dentro de `estado del repo`), y casi cualquier petición en español acababa en `project-status`. Con disparadores nuevos en español para las 18 skills, un conjunto de 28 peticiones que no se usó para ajustar pasa de 15 a 28 aciertos.
- Se retiran restos sin uso: `agents-openai.yaml` (de otra herramienta) y dos stubs de `web-owasp` que solo redirigían a `role-linux`.

### Added

- `tools/validate/skill_spec.py` impone un presupuesto de contexto: ≤ 400 caracteres por descripción y ≤ 5400 para el catálogo entero ([STANDARD.md](docs/STANDARD.md#description-template)).
- Snapshot del catálogo `docs/architecture/skill-index-12.3.0.json`.

## [12.2.1] - 2026-12-20

### Changed

- CI más ligero: `runtime-build` compila `mr` y `mr-mcp` (musl release) una vez y las celdas de `e2e-install-matrix` usan ese artefacto en lugar de recompilar; `runtime-rust` y `runtime-build` usan `rust-cache` (solo `main` la guarda). `distro-smoke`, `coexistence-matrix` y `claude-install` pasan a ser pasos de `e2e-install-matrix`, y Semgrep (`sast`) entra en `security`. Ninguna comprobación desaparece ([docs/ci.md](docs/ci.md)).
- `ci.yml` deja de relanzarse al editar el PR; el nuevo `pr-title.yml` revalida el título Conventional Commits en segundos.
- Los runs muestran resúmenes en la pestaña _Summary_: `ci-gate` publica la tabla job → resultado, `runtime-build` tamaño y digest de los binarios, y cada celda e2e sus escenarios. Los jobs tienen nombres legibles. `arch-canary.yml` gana `concurrency`.

## [12.2.0] - 2026-12-20

### Added

- Instalación única para Claude Code, Grok Build y OpenCode ([ADR-0033](docs/architecture/decisions/ADR-0033-catalogo-unico-en-claude.md)): `mr install --harness all` instala el catálogo una vez en `.claude` (`claude-code` `full`) y OpenCode con el nuevo `--components config`, que solo registra sus agents. Las skills que OpenCode tenía de una instalación anterior se retiran mediante el journal. `grok-build` y `codex` salen de `all` y siguen disponibles por nombre.
- OpenCode recibe el MCP de MachineRoom: `mr install` fusiona `mcp.servers.machineroom` en `opencode.json` (OpenCode no lee `~/.claude.json`), respeta claves ajenas y ficheros con comentarios, y `mr uninstall` lo retira. `mr doctor` lo comprueba con `opencode-mcp`.
- `scripts/tests/test_single_install.sh` cubre la instalación única en `e2e-install-matrix` (Ubuntu, Debian 12 y Arch).
- `mr doctor --harness all` comprueba `opencode-single-catalog` y avisa con `discovery-duplicates` cuando Grok Build u OpenCode ven una skill del catálogo en más de una raíz.

### Fixed

- `mr doctor --user` revisa los destinos de `mr install --user` (`~/.claude`, `~/.cursor`, `~/.agents` y `${XDG_CONFIG_HOME:-$HOME/.config}/opencode`). Antes `mr doctor` solo miraba `<target>/.<arnés>` y daba `pass` con `not_applicable` sobre una instalación de usuario sin revisarla.

## [12.1.12] - 2026-12-19

### Removed

- Las ramas no mergeadas `plan/sitio-publico`, `plan/integrate-new-skills`, `fix/audit-router-dod-probes` y `feat/herdr-plugin-14` se descartaron. ADR-0020 y `docs/herdr-plugin.md` dejan de apuntar a un árbol conservado del plugin de Herdr.

## [12.1.11] - 2026-12-19

### Added

- `mr doctor --harness claude-code` verifica manifiestos y digests, falla si el merge pisó settings ajenas, ejecuta el `shell-gate` instalado y, con `--native`, pide al binario `claude` el descubrimiento del proyecto. Sin ese binario el nivel B queda `not_run`. El job `claude-install` entra en `ci-gate` y cubre la paridad de `mr run` y `mr-mcp` (#245).

## [12.1.10] - 2026-12-19

### Added

- `mr install --harness claude-code --components full` fusiona en `.claude/settings.json` o `~/.claude/settings.json` los hooks `session-start`, `route-context` y `shell-gate` con `--protocol claude`. El comando es `{runtime}/bin/mr`, sin `python3`. El merge conserva settings ajenos y aborta si un handler propio ya existe con otro valor (#244).

## [12.1.9] - 2026-12-19

### Added

- `mr install --harness claude-code` materializa paquetes consumibles en `.claude` o `~/.claude`: `SKILL.md` renderizado, `scripts/`, `references/`, `evals/`, agentes, regla de proyecto y merge quirúrgico de MCP. `uninstall`, `repair` y `verify` cubren el arnés. `mr surface` sigue siendo la vía de convivencia (#243).

### Changed

- `--harness all` incluye `claude-code`. El payload del runtime copia `rendered/` para que el runtime instalado pueda materializar esa superficie.

## [12.1.8] - 2026-12-19

### Added

- El manifiesto de render pasa a schema 2: cada fichero declara capacidad (`imposed`, `instructed`, `not_expressible`) y la pérdida con motivo. `mr surface install|uninstall` materializa una superficie, fusiona solo las claves MCP registradas y desinstala sin tocar las demás. `mr doctor` falla ante un duplicado sembrado y ante settings ajenos pisados. La matriz `coexistence-matrix` prueba `.claude` + `.grok` + `.cursor` a la vez (#237). ADR-0033 sigue fuera del repo; esta entrada registra esa deuda.

### Changed

- `mr install --harness grok-build` sigue en el layout `.cursor`. Repo `12.1.8` porque el PR toca `CHANGELOG.md` y `.github/workflows/**` después de `v12.1.6`.

## [12.1.7] - 2026-12-19

### Added

- `mr release lock` genera, verifica e inserta `machineroom.lock` con el mismo formato y los mismos digestos que el generador Python. El test de equivalencia compara ambos bytes sobre el mismo árbol y el mismo tar (#236).

### Changed

- `release.yml`, la matriz e2e y los smokes de instalación escriben y verifican el lock con el binario `mr`. El camino de inventario de la release deja de invocar `python3 -m harness.bootstrap`. El smoke post-release ya no instala Python/uv. Repo `12.1.7` porque el PR toca `CHANGELOG.md` y el circuito de release después de `v12.1.6`.

## [12.1.6] - 2026-12-19

### Added

- `mr render` materializa el `SKILL.md` de cada superficie, perfiles, reglas y snippets MCP desde las fuentes únicas, con manifiesto de digest y pérdida declarada por superficie. Scripts, tests y referencias siguen viviendo solo en `skills/`. El gate `mr render --check` falla si un perfil o una skill cambia sin regenerar (#235). Esta fase no instala adaptadores `.claude` ni `.grok`. Repo `12.1.6` porque el PR toca `CHANGELOG.md` después de `v12.1.5`.

### Changed

- Las 18 skills declaran `compatibility: grok-build, claude-code, codex, opencode` y suben `metadata.version` en parche.

## [12.1.5] - 2026-12-19

### Changed

- Los hooks de grok-build `full` pasan a `mr hook` nativo (`session-start`, `route-context`, `shell-gate`) con protocolos `cursor`, `claude` y `grok-tui`. El payload deja de exigir `python3` en el camino de hooks; la política sigue en `extensions/machineroom/deny-list.json`. Esta fase no instala adaptadores `.grok` (#234). Repo `12.1.5` porque el PR toca `CHANGELOG.md` y `runtime/Cargo.lock` después de `v12.1.4`.

## [12.1.4] - 2026-12-19

### Changed

- El contrato de ejecución pasa a `docs/contracts/execution-contract.md`. `.cursor/rules/machineroom.mdc` se genera desde esa fuente; `.claude/rules/machineroom.md` y `.grok/rules/machineroom.md` quedan preparados para las fases 2 y 3. El gate `--check` falla si la fuente cambia sin regenerar (#233). Repo `12.1.4` porque el PR toca `CHANGELOG.md`.

## [12.1.3] - 2026-12-19

### Removed

- El checkout fuente deja de versionar `.machineroom/` y Husky (`.husky/`, `prepare`, `lint-staged`). El manifiesto del canon pasa a `config/project.yaml`; los productos siguen copiando `.machineroom/` desde `templates/harness/`.

## [12.1.2] - 2026-12-19

### Changed

- Node.js de CI, plantillas TypeScript, preflight y docs de flota pasa a **26** (LTS Lithium). `web-performance` 8.0.0 -> 8.0.1 (ejemplo Lighthouse). El mínimo documentado de npm trusted publishing (Node 22.14) no cambia.

## [12.1.1] - 2026-12-19

### Fixed

- `local-maintenance` 9.0.3: los informes JSON por defecto (`clean_routine`, `audit_quick`, `audit_full`, `probe_system`) se escriben en `${XDG_STATE_HOME:-~/.local/state}/mantenimiento-linux/informes/` en lugar del directorio de trabajo (#228, #227).

### Changed

- Dependencias de tooling y runtime actualizadas (`uv.lock`, `runtime/Cargo.lock`, `package-lock.json`) vía Renovate (#223).
- Informe `docs/release/reauditoria-2026-12-11.md` con addendum de cierre 12.0.0/12.1.0 (#229).

## [12.1.0] - 2026-12-19

### Security

- El gate de shell detecta `rm` recursivo con flags separados (`rm -f -r`, `rm -v -rf`, `rm -i -R`), que antes no pasaban por el matcher. El `--recursive` de un comando posterior ya no dispara la regla de `rm`.
- La clave de aprobación se abre una sola vez con `O_NOFOLLOW` y se valida sobre el mismo descriptor: rechaza enlaces simbólicos, ficheros de otro usuario, permisos de grupo u otros y tamaños fuera de 32–4096 bytes.
- Los hooks de grok-build (`shell_gate.py`, `route_context.py`, `session_start.py`) no escriben `__pycache__` junto al runtime instalado.
- `release_coherence` exige que `release.yml` archive el árbol (`HEAD^{tree}`); un archivo del commit vuelve a fallar en CI antes de publicar.

### Added

- `mr plan-operation` informa `approval_key: configured|missing|unusable`, sin revelar la clave y fuera del `policy_digest`.
- `mr doctor --fast` explica un digest discordante: lista ficheros cambiados, sobrantes y ausentes, y avisa cuando solo difieren cachés `__pycache__`. El aviso exige un componente de ruta `__pycache__`, no una subcadena del nombre.

## [12.0.0] - 2026-12-17

### Breaking

- Retirados los entry points legacy de la v11: `machineroom`, `machineroom-install`, `scripts/install.sh`, `scripts/install-cursor.sh`, `scripts/install-opencode.sh`, `scripts/bootstrap.sh`, `scripts/runtime-sync.sh` y `tools/harness/doctor.py`. `mr` es el único comando; la tabla de equivalencias está en `docs/install.md`. El paquete de Arch deja de instalar `/usr/bin/machineroom-install`. El test `legacy_entry_points_stay_retired` impide que vuelvan.
- `mr install --source` y `mr update --source` fallan cerrados ante un árbol sin `SHA256SUMS` y artefacto autenticados al lado (N10). Para instalar a propósito un payload propio hay que pasar `--allow-unauthenticated`; el manifiesto registra `verified.source = "local-unauthenticated"` y `origin` `local-unauthenticated:<versión>`, y `mr doctor --fast` lo avisa en `warnings`.
- El guard de downgrade se aplica también a `--source`: un árbol local más antiguo que el runtime activo se rechaza salvo con `--allow-downgrade`, que `mr install` acepta ahora también sin `--harness`.
- La aprobación de operaciones de host ya no acepta el `plan_digest`. `MR_OPERATOR_APPROVAL` debe ser el HMAC-SHA256 del digest con la clave del operador en `${XDG_CONFIG_HOME:-$HOME/.config}/machineroom/approval.key` (modo 0600). Pasos en `docs/host-operations.md`.

### Security

- El bloque de instalación en un comando de `docs/install.md` comprueba `SHA256SUMS` y `gh attestation verify --signer-workflow` **antes** de extraer o ejecutar el `bin/mr` de la release, en un directorio de `mktemp -d` y con nombres exactos (N1, N15). Antes ejecutaba el binario sin verificar desde un `/tmp/mr-release` fijo con un glob.
- `mr` exige que la atestación la firme `.github/workflows/release.yml` (`--signer-workflow`), también en el smoke post-release (N18).
- Un árbol `--source` junto a un `.tar.gz` y `SHA256SUMS` auténticos solo cuenta como release si su `machineroom.lock` es idéntico al del archivo autenticado. Antes bastaba con modificar el árbol y regenerar su lock para instalarlo como `release` aprovechando la autenticación del archivo vecino.
- La copia instalada se contrasta con el `machineroom.lock` verificado (fichero a fichero y digest del propio lock) antes de sellar el inventario. Antes, un árbol `--source` reescrito entre la verificación y la copia quedaba instalado con la procedencia del verificado (carrera reproducida: 31 intentos).
- `mr doctor --fast` compara contra `machineroom.lock` todo runtime que lo traiga, incluidos los instalados desde `--source`: reescribir solo el manifiesto ya no oculta un payload manipulado (N11).
- El gate de shell deniega siempre antes que la excepción de `rm -rf` bajo /tmp. Ya no aprueban `rm -rf /tmp/ai-x && sudo reboot`, rutas con `..`, `~` ni comandos encadenados. El `--help`/`--version` no autoriza comandos encadenados.
- `rm -r`, `rm -fr` y `--recursive` fuera de /tmp se deniegan. El agente no puede leer `approval.key`.
- Los informes de auditoría son privados (0700/0600, sin seguir enlaces).
- `mr` y `mr-mcp` no escriben `__pycache__` en el runtime instalado.
- Las variables `MR_BOOTSTRAP_REPOSITORY` y `MR_GH_BIN` solo se leen en builds de depuración.

### Fixed

- `mr route` vuelve a existir (N16). El rebase de #138 sacó del árbol de módulos `router.rs` y `native_audit.rs`, y el hook `route_context` de grok-build nunca encontraba catálogo. Ahora lee el catálogo del checkout o, desde un proyecto consumidor, el del runtime instalado (`--catalog DIR` lo fija).
- Las rutinas `auditar` y `diagnosticar` vuelven a planificarse y ejecutarse en nativo (N3/N20). El mismo rebase las había dejado en `blocked`.
- El README y `runtime/src/harness/mod.rs` dejan de afirmar que no hace falta Python: los hooks de grok-build (`--components full`, valor por defecto) lo usan.
- Cursor nativo (N17): si el agente remoto sale con error antes de producir evidencia, el descubrimiento B y la política C dan `blocked` en lugar de `fail`, y `test_cursor_native.sh` termina con exit 3. Si el agente se ejecutó sin invocar los hooks, el resultado sigue siendo `fail`.
- `release_coherence` exige `[Unreleased]` primero, secciones en SemVer descendente y ninguna sección posterior a la versión de los manifiestos (M14/N2).
- `mr install` vuelve a funcionar con las releases: el archivo se genera desde `HEAD^{tree}` y `extract()` descarta la cabecera pax global de `git archive`.

### Tests

- `dependency-audit.yml`: `cargo audit --deny warnings` (RustSec) sobre `runtime/Cargo.lock`, semanal y en los PRs que cambian dependencias del runtime. La primera ejecución detectó `serde`/`serde_core`/`serde_derive` 1.0.229 yanked; actualizadas a 1.0.230.
- N13: `docs/ci.md` documenta los dos tests `#[ignore]`. El de UID ya corría en CI; el del sandbox exige además el build estático `musl` (el invitado no monta `/usr`), y su motivo lo dice.

- `scripts/tests/test_install_snippet.sh` ejecuta el bloque exacto de `docs/install.md` (extraído por `scripts/tests/install_snippet.sh`) con el `mr` real y un `gh` simulado: un archivo manipulado y uno falsificado con atestación rechazada fallan sin que su `bin/mr` llegue a ejecutarse; la release auténtica se instala y una segunda ejecución es idempotente. Sustituye a `test_bootstrap.sh` y `test_bootstrap_native.sh`.
- El smoke post-release de `release.yml` ejecuta ese mismo bloque contra la release publicada.
- Nuevos tests Rust: rechazo de `--source` sin autenticar, downgrade local, manifiesto reescrito con payload manipulado y `--signer-workflow` en la llamada de atestación.

- `local-maintenance` 9.0.1 -> 9.0.2 (patch)

  audit_quick PKG-03 ignora el epoch de pacman al comparar el kernel en ejecución con el instalado (falso positivo en linux-omarchy 1:7.3.6-17)

- `local-security` 8.0.0 -> 8.0.1 (patch)

  postura_seguridad.sh no invoca sudo salvo como root o con MR_ALLOW_SUDO=1; silencia el error de lectura de IMA sin privilegios

## [11.3.1] - 2026-12-11

- `web-owasp` 8.0.0 -> 8.0.1 (patch): sus referencias `supply-chain`, `modern-threats`, `dependency-audit-pipeline` y `dependency-audit-ecosystems` pasan a stubs con `canonical: skills/role-linux/references/<nombre>.md`, para que exista una sola fuente y no deriven copias.

## [11.3.0] - 2026-12-11

- Retirado el orquestador Python de desarrollo (#207): `tools/orchestrator/`,
  `tools/operator_cli.py`, `tools/harness/grok.py`, `tools/harness/cursor.py` y sus
  tests. `mr run PLAN` sigue siendo la única ruta de ejecución y se conserva
  `tools/operator_routines.py` para el router de skills.
- El descubrimiento y la política de Cursor pasan a `mr doctor --harness cursor
--native` en Rust (`runtime/src/doctor/cursor.rs`): layout A, versión y
  `sessionStart` B, `beforeShellExecution` allow/deny/ask C, con abstenciones
  `not_run`/`blocked` y sin `--force`/`--yolo`. Las lanes `test_grok_native.sh` y
  `test_cursor_native.sh` usan el binario nativo; `make e2e-orchestration` cubre
  `plan_exec` y Cursor nativo.
- CI consolidada (#211): `caller-reusable-path`, `gates`, `zizmor` y `validate` pasan a
  un solo job `gates`; `secret-scan` + `license-gate` a `security`; Semgrep queda en
  `sast`. El job `codeql` conserva su id exacto porque la configuración de code scanning
  de `main` se identifica como `ci.yml:codeql`. Se eliminan cuatro checkouts y tres jobs
  netos sin perder ninguna comprobación.
- Preflight de toolchain E10 como primer job compartido (`reusable-preflight.yml` +
  `scripts/preflight.sh`), exigido por `ci-gate`, en lugar de vivir solo dentro de
  `run-validation.sh`.
- `docs/ci.md` documenta el mapa nuevo, el preflight y la consolidación; enlaza el
  circuito de release de `docs/release.md`.

## [11.2.1] - 2026-12-11

- Circuito de release único: `cut_tag --check-readiness` impide cortar un tag sin sección de changelog, la creación de release en pushes de tag manuales es idempotente y `docs/release.md` describe el flujo completo.
- Documentado que release-please sigue bloqueado por la GitHub App de flota (ADR-0014): no hay automatización de PR de release.

## [11.2.0] - 2026-12-11

> Sin tag ni release publicada: el contenido salió en `v11.2.1`, que se cortó directamente con el circuito único de release. No se crean tags retroactivos.

- Matriz e2e de instalación (SO × arnés) en CI (#175): job `e2e-install-matrix` sobre
  Ubuntu nativo, Debian 12 slim y Arch Linux que instala runtime y arnés en un `HOME`
  limpio, corrompe un `SKILL.md`, comprueba `mr doctor`/`mr diagnose`, repara por digest,
  actualiza a la versión siguiente, hace rollback y desinstala sin restos. El job es
  bloqueante en `ci-gate`.
- `mr update --source DIR` permite actualizar desde un payload local verificado, sin `gh`
  ni red, con las mismas garantías de checksum e inventario.
- `mr repair` restaura el runtime antes de rematerializar los arneses: una corrupción
  detectada no se propaga a las copias instaladas.
- Nuevo [`docs/ci.md`](docs/ci.md): mapa de workflows, `ci-gate` como único check
  requerido, lanes bloqueantes e informativas, construcción y verificación de releases y
  alcance de la matriz e2e.

## [11.1.0] - 2026-12-11

- OpenCode recibe los perfiles de agente: `.opencode/agents/mr-<perfil>.md` derivados de los `.cursor/agents` del payload, con `mode: subagent` y permisos deny `edit`/`shell` en perfiles de solo lectura. Codex no tiene superficie de agentes. Cierra #168.
- Retirado `tools/harness/installer_cli.py`: el lane `distro-smoke` construye `mr`/`mr-mcp` o valida la delegación de los shims contra un stub en imágenes sin Rust.
- El snapshot congelado del catálogo compara contenido, no la versión de producto.

## [11.0.1] - 2026-12-11

Correcciones del primer release del monolito:

- Canary de Arch: instala el payload nativo con `bin/mr`, `bin/mr-mcp` y `machineroom.lock`; el shim `doctor.py` recibe `MR_BIN` y el benchmark tolera varios hooks (`session_start` + `route_context`).
- Release: el job `publish` compila `mr` antes de validar el catálogo, que desde la fuente única de índice exige el binario.
- CLI: `mr` y `mr-mcp` restauran `SIGPIPE`, así `mr ... --json | head` termina sin pánico.
- Incluye el fix de `local-security` (sin sudo implícito en `postura_seguridad`) y `local-maintenance` (PKG-03 ignora el epoch de pacman).

## [11.0.0] - 2026-12-10

### Added

- Monolito Rust: `mr` es la única entrada de operación (`install`, `update`, `uninstall`,
  `doctor`, `diagnose`, `repair`, `verify`, `rollback`, `validate`, `status`, `plan`,
  `run`, `promote`, `review`, `route`, `plan-operation`) y `mr-mcp` expone el servidor MCP.
- Host-ops nativas con aprobación ligada al `plan_digest`, snapshot verificado, alcance
  confinado y evidencia revisable con `mr review`: `create_snapshot`, `validate_snapshot`,
  `clean_userspace_caches`, `clean_temp`, `hygiene`, `clean_package_cache`, `clean_journal`,
  `clean_orphans`, `clean_needrestart` y `publish`. Las operaciones que reescriben el host
  físico (`update_firmware`, `restore_snapshot`, `apply_hardening`, `install`) y la rutina
  compuesta `clean_routine` quedan `blocked` con `requires_real_host` y motivo verificable.
- Ejecución nativa de planes guardados: grafo de tareas, worktrees aislados, parches
  binarios con `write_scope` exacto, recibos, evidencia `verified-execution`, reanudación
  idempotente y cancelación por señal, sin Python ni `uv` (PR #196).
- Instalación nativa de los tres arneses (`grok-build`, `codex`, `opencode`) desde el
  monolito, sin Python ni `uv`, con manifiesto por archivo y digests (cierra #179).
- Registro único de skills (`skills/registry.yaml`) y seis perfiles de agente generados a
  los arneses; `mr package` produce paquetes de skill reproducibles con manifiesto y
  digest, sin symlinks al checkout.
- `mr update` con delta por digest, migraciones de estado versionadas y canales
  `stable`/`beta`; `mr update --check` no escribe.
- Snapshot `docs/architecture/skill-index-11.0.0.json` del catálogo de 18 skills.

### Changed

- Producto 10.1.7 → 11.0.0. Los siete entrypoints legacy (`machineroom`,
  `machineroom-install`, `scripts/install*.sh`, `scripts/bootstrap.sh`,
  `scripts/runtime-sync.sh`) son shims con aviso por stderr y delegación en `mr`.
- Verificación de instalación fail-closed: checksum, atestación e inventario deben pasar y
  el digest queda registrado antes de activar; `mr rollback` es atómico, con journal y test
  de interrupción que recupera la versión anterior.
- `mr doctor` único con esquema JSON congelado (`schema_version`) y autorreparación
  `diagnose → repair → verify` con manifiesto por archivo.
- El runtime Rust es la única fuente del índice de skills: `mr validate
--print-index|--print-table|--write-index|--sync-docs` y `tools/skill-index/generate.py`
  como shim; la versión sale de `package.json` (#194).

### Removed

- **Breaking:** `MR_CORE` retirado. Definir la variable (cualquier valor, también `py` o
  `rs`) es un error de uso con mensaje explícito y exit 2. Se eliminó el ejecutor Python de
  `mr run PLAN` y la resolución de bundle/`MR_SOURCE` que solo él usaba; los planes que no
  puede completar el núcleo nativo salen `blocked` (exit 3) con motivo.
- El lane Python de compatibilidad deja de seleccionar un ejecutor nativo por entorno:
  `tools/execution/ops.py` ejecuta sus propios handlers tras la puerta de aprobación y
  `tools/plan_runtime.py` solo consulta `MR_PLAN_CORE`. Las rutinas `diagnosticar` y
  `auditar` no tienen generador nativo y quedan `blocked` (exit 3).
- `ADR-0025` pasa a **Superseded** y se cierra #171 con la matriz de paridad sin filas
  `py` (`docs/architecture/mr-core-parity.md`). Sin ADR sucesor: el contrato vigente del
  binario único es ADR-0026.

## [10.1.7] - 2026-12-10

### Fixed

- `scripts/bootstrap.sh`: la ruta nativa usaba un contrato de `mr` inexistente (`release verify`, `install --harness/--repo/--verify`) y rompía el smoke post-release de v10.1.5/v10.1.6 (#179). Ahora verifica con `mr validate --release`, instala el runtime con `mr install --source` y enlaza el arnés con el instalador Python si hay `python3`+`uv`; sin ellos reporta `not_run` (exit 3), nunca exit 2.
- Nuevo `scripts/tests/test_bootstrap_native.sh` (fixture release-shaped con `bin/mr` real): cubre ruta nativa, enlace de arnés y el caso sin `uv`; enganchado al gate como paso [8e].
- v10.2 coherencia: MR_CORE vigente y documentado (ADR-0025 + matriz de paridad); `MR_CORE` inválido falla con error claro en wrappers y binario.
- `CHANGELOG` con sección `[10.1.6]`; el gate de release exige sección para la versión de los manifiestos.
- Renombrado `tools/contracts/schemas/result.schema.json` a `verified-execution.schema.json` (coincide con su `$id`).
- Referencias de skills deduplicadas (`supply-chain`, `modern-threats`, `dependency-audit-*`); stub de hardening con puntero canónico.
- `.machineroom/status.yaml` pasa a estado local no versionado; plantilla vacía en `templates/harness/`.
- `project.yaml` declara `rust`/`cargo`; check de stack contra el código real.
- `run-validation.sh` con preflight de toolchain (uv, cargo, node, gh) y sin fallos a mitad del gate.
- Checks nuevos en CI/higiene: ADR, stack, esquemas duplicados, referencias duplicadas, enlaces relativos y sincronía de plantilla.
- README/docs: tabla de puntos de entrada con deprecaciones y matriz de carpetas de arnés versionadas vs generadas.
- README: corrige `bash machineroom/scripts/install.sh` a `bash scripts/install.sh`; check de comandos `bash` documentados en higiene.
- Índice de skills: el generador toma `version` de `package.json`; snapshots 10.0/10.1 regenerados con 10.1.6.
- Skills bumped: `local-maintenance` 9.0.1, `project-status` 10.0.1, `role-linux` 9.0.1 (patch).

## [10.1.6] - 2026-12-09

### Fixed

- El piloto de mutación de `security.yml` deja de tratar `paths_to_mutate` como un solo fichero: mutmut 3.4.0 solo parte listas por salto de línea, no por coma. `tests_dir` se limita a `test_ci_gate.py` y `test_route.py` para que pytest corra dentro de `mutants/` sin depender de ficheros de la raíz del repo. Esos tests cargan los módulos con el nombre de path que usa mutmut (`tools.validate.ci_gate`, `tools.skill-router.route`) para que el trampolín cuente killed/survived.
- Los checkouts de `reusable-rust.yml` (y los reusables python/node/static con el mismo patrón) ya no pasan `ref`/`repository` explícitos, que CodeQL marca como `actions/untrusted-checkout`.

## [10.1.5] - 2026-12-07

### Fixed

- Restaura `mr promote` tras el rebase (tests de promote y CLI).
- Sincroniza catálogo README (18 skills) y package.json por delante del tag.

## [10.1.0] - 2026-12-06

### Added

- Runtime Linux en Rust con instalación XDG atómica y rollback, MCP local y ejecución de propuestas guardadas sin Python ni uv.
- Perfiles de sandbox para inicialización, publicación de artefactos y cuatro recetas de herramientas. `mr review` verifica evidencias y `mr plan-operation` describe los requisitos de operaciones privilegiadas.
- Canary Arch con el kernel stock en QEMU y comprobaciones de descubrimiento y MCP para Codex, OpenCode y Grok Build.
- Catálogo 14 → 18 skills: `project-definition-of-done`, `plan-agentic-loop`,
  `plan-spec-driven`, `web-design-system-audit` (ADR-0021).
- Snapshot `docs/architecture/skill-index-10.1.0.json`.

### Changed

- Product version 10.0.1 → 10.1.0.
- Docs and harness prose updated to 18 skills; `compatibility` closed-set docs
  aligned to `grok-build, codex, opencode`.
- Archived obsolete `.machineroom/SPEC.md` as `docs/archives/SPEC-taxonomia-v5.md`.

- Repo version `10.0.1` → `10.0.2` (CI economy; release circuit ahead of tag).
- CI economy: drop duplicate `quality.yml` / `validate.yml` / `version.yml`;
  fold hygiene, G1, shellcheck, bash -n and bump checks into `ci.yml` job
  `gates`; validate uses `--skip-pytest` (coverage stays in `pipeline-python`);
  slim `caller-reusable-path` to one SHA probe; path-filter `diagrams`;
  `security.yml` is schedule + mutation-pilot only.
- `scripts/tests/test_install.sh` pins `XDG_CONFIG_HOME` so diagnose/verify
  match the opencode user install when the parent shell already exports XDG.

- `local-maintenance` 8.0.3 -> 9.0.0 (major)
- `local-security` 7.1.5 -> 8.0.0 (major)
- `plan-specification` 7.1.3 -> 8.0.0 (major)
- `plan-testing` 8.0.1 -> 9.0.0 (major)
- `project-architecture` 7.1.4 -> 8.0.0 (major)
- `project-machineroom` 3.0.1 -> 4.0.0 (major)
- `project-status` 9.0.4 -> 10.0.0 (major)
- `role-back` 7.1.3 -> 8.0.0 (major)
- `role-clean-code` 7.1.3 -> 8.0.0 (major)
- `role-front` 7.1.3 -> 8.0.0 (major)
- `role-linux` 8.0.1 -> 9.0.0 (major)
- `web-compliance` 7.1.4 -> 8.0.0 (major)
- `web-owasp` 7.1.4 -> 8.0.0 (major)
- `web-performance` 7.1.3 -> 8.0.0 (major)

## [10.0.1] - 2026-12-02

### Fixed

- Post-release smoke now runs `bootstrap.sh` with `grok-build`, `codex` and
  `opencode` instead of the removed Pi/Cursor harnesses.
- `ci-gate` allows the main-only `private-denylist` skip when CI is dispatched
  manually during a GitHub Actions incident.

## [10.0.0] - 2026-12-02

### Changed

- **Breaking:** the installer/synchronizer now supports exactly three harnesses:
  `grok-build` (Grok Build, Cursor-compatible layout), `codex` (Codex CLI) and
  `opencode` (OpenCode CLI). Pi is removed from `scripts/install.sh`,
  `scripts/bootstrap.sh`, `tools/harness/doctor.py`, `tools/operator_cli.py`,
  `tools/operator_routines.py`, the runtime payload, the orchestrator adapter
  (`tools/harness/pi.py`) and the TypeScript extension (`extensions/machineroom/`).
  Only the shared `extensions/machineroom/deny-list.json` policy remains.
- `~/.machineroom` is the single installation and knowledge source. Every
  harness consumes the same `skills/` catalog through symlinks; project links
  are absolute and user links are relative, with no copied catalogs.
- Skill frontmatter `compatibility` is now `grok-build, codex, opencode`.
- The runtime payload no longer ships Pi extensions; it keeps the shared
  `extensions/machineroom/deny-list.json` policy used by the shell gate.
- Hook commands are materialised with absolute runtime paths so project and
  user scopes share one `hooks.json` without mutating the runtime.

### Added

- `tools/harness/installer.py`: runtime manager, verified release fetcher,
  atomic runtime sync, harness installer, diagnostician, repairer and verifier.
- `tools/harness/installer_cli.py` and `./machineroom-install`: unified commands
  `runtime-install`, `runtime-update`, `harness-install`, `harness-uninstall`,
  `diagnose`, `repair`, `verify` and `status` (JSON output everywhere).
- `diagnose` compares the local runtime and harness links with GitHub, reports
  version/digest/link deviations, and `repair` reinstalls the affected piece.
- `repair --source DIR` repairs from a local release-shaped tree without network,
  which also enables a pre-publication migration of `~/.machineroom`.
- `runtime-update --latest` refuses to downgrade a local runtime that is newer
  than the latest GitHub release; `--allow-downgrade` makes it explicit.
- Frozen catalog snapshot `docs/architecture/skill-index-10.0.0.json`.

## [9.2.1] - 2026-11-18

### Added

- License gate: `tools/validate/license_gate.py` checks CycloneDX SBOM SPDX
  against `tools/validate/license_allowlist.txt` (deny GPL/AGPL/SSPL/CPAL in
  code). Documented in `docs/licensing.md`; wired into `ci-gate` and release
  provenance before SBOM upload.
- `release_asset_errors` order includes `license` between `sbom` and `upload`.
- Version **9.2.1** (package manifests aligned for workflow/`release_coherence` bump).

## [9.2.0] - 2026-11-18

### Added

- CI `ci-gate` jobs: `secret-scan` (gitleaks), `codeql`, `semgrep`, `shellcheck`,
  `distro-smoke` (ubuntu/debian/arch `install.sh --dry-run`).
- Release provenance: cosign keyless `sign-blob` (`*.sigstore.json`) and Syft
  CycloneDX SBOM (`*.cdx.json`); `post-release-smoke` verifies both.
- `docs/reproducible-builds.md` and `docs/security/asvs-applicability.md`
  (ASVS applicability without L2 claim); linked from `SECURITY.md`.
- Perf budget pytest for `skill-router` / `workspace-router` `route()` (5.0s median).
- `mutation-pilot` job in `security.yml` (schedule + `workflow_dispatch`, 60% floor;
  outside `ci-gate`).
- `.gitleaks.toml` allowlist for historical Upstash docs JWT example (path removed).

### Changed

- `.github/CODEOWNERS` covers `scripts/`, `skills/`, `tools/execution/`, `tools/harness/`.
- `CONTRIBUTING.md` documents operator ruleset clicks: Require signed commits and
  Require review from Code Owners.
- `release_asset_errors` order: archive → checksum → attestation → sign → sbom → upload.
- Shell hygiene for shellcheck `-S warning` in install and skill scripts
  (`local-security` 7.1.5, `project-status` 9.0.4, `local-maintenance` 8.0.3).
- Legacy skill runners use `bash -lc` argv instead of `subprocess` `shell=True`
  so Semgrep ERROR gate stays clean.
- Semgrep uses `p/python` + `r/bash` (`p/bash` 404); distro containers pinned by digest.
- CodeQL advanced workflow owns scanning (default setup disabled to avoid SARIF clash).

## [9.1.0] - 2026-11-18

### Added

- OpenCode V2 como tercer harness de nivel A: `scripts/install-opencode.sh` y
  `scripts/install.sh --harness opencode` enlazan el catálogo en
  `.opencode/skills/` (proyecto) o `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/skills/`
  (global, con links relativos desde `~/.machineroom`). El instalador rechaza
  entradas `skills` de `opencode.json` que registren los mismos ids para no
  ocultarlos por precedencia. `--components full` sigue siendo solo de Cursor.
- `tools/harness/opencode.py` y `doctor.py --harness opencode`: verificación A de
  enlaces, guarda `opencode-source-collision` y discovery B opt-in
  (`MR_OPENCODE_NATIVE_OPT_IN=1`, binario V2 real) vía `opencode api get /api/skill`.
  Sin binario u opt-in se informa `not_run` (exit 3); V1 queda `blocked`.
  `scripts/tests/test_opencode_native.sh` cubre A/B y sus negativos.
- `scripts/runtime-sync.sh update --latest` (con `--dry-run` que resuelve versión,
  checksum, attestation y digest sin escribir el runtime) y
  `scripts/runtime-sync.sh` dentro del payload de `~/.machineroom` para
  auto-actualización.
- Checks `runtime-version` y `runtime-payload` en `doctor.py`.
- Gates herméticos `test_runtime_cross_version.sh` y `test_bootstrap.sh` en
  `make validate`; `scripts/smoke.sh` real (`MR_SMOKE_FIXTURE=1` en CI).

### Changed

- `compatibility` del catálogo pasa a `cursor, pi, opencode` en las 14 skills, el
  validador, la plantilla y el snapshot congelado. OpenCode V2 no interpreta ese
  campo ni `allowed-tools`; mantiene `disable-model-invocation` en las dos skills
  host-mutating como `opencode/autoinvoke: false`.

### Fixed

- `runtime-sync.sh install` ejecuta `harness.runtime` del release extraído, no del
  checkout invocante, así un árbol nuevo puede instalar releases anteriores.
- Errores de payload incompleto nombran la ruta relativa y la release, sin traza.
- `release.yml` `provenance` comprueba `PAYLOAD_*` sobre el tarball antes del upload.

## [9.0.2] - 2026-11-17

### Added

- `docs/herdr-plugin.md` y [ADR-0020](docs/architecture/decisions/ADR-0020-plugin-herdr-opcional.md) (`Proposed`):
  el plugin de [Herdr](https://herdr.dev) queda documentado como superficie
  opcional —objetivos, potencial, costes y condiciones para retomarlo— y aparcado
  fuera de `main`. El trabajo se conserva actualizado en un PR draft (#85).

### Fixed

- `project-status` (`merge-watch.md` y `cierre-trabajo.md`) ordenaba el comando
  contrario al contrato: «merge commit (`--merge`) es la política; nunca squash»,
  cuando los rulesets `main:` y `plan/*:` solo admiten `squash` y `AGENTS.md`
  prohíbe `--merge`/`--rebase`/`--admin`. Las dos referencias pasan a squash,
  documentan que el método del ruleset manda y describen el hook `pr_policy.py`
  correctamente. El defecto venía de absorber `project-publish` sin revisar sus
  referencias de cierre (#83).
- `.machineroom/project.yaml` declaraba `name: autoworkspace`; vuelve a
  `machineroom`.

### Changed

- `gh pr merge --auto --squash --delete-branch` vuelve a ser el comando único en
  la etapa de cierre de `project-status`, con la excepción documentada: si un repo
  declara otro método en branch protection, se usa ese y se reporta.

## [9.0.1] - 2026-11-17

### Fixed

- El job `Post-release public smoke` del workflow `release` fallaba con exit 3
  (`not_run: Pi binary not found`) porque el runner no lleva el binario de Pi.
  Ahora cada harness se clasifica: `0` → pass, `3` → `not_run` reportado en el
  job summary (nunca promocionado a pass), cualquier otro → job en rojo. La
  verificación del artefacto (checksum + atestación) sigue estricta y previa.

## [9.0.0] - 2026-11-17

BREAKING (catálogo): 17 skills → 14. Tres renames con reenfoque, tres bajas por
absorción. Ver [ADR-0019](docs/architecture/decisions/ADR-0019-catalogo-v9-14-skills.md).

### Added

- `role-linux` (role, atomic): rol de ingeniería del artefacto Linux — arquitectura
  de app, compatibilidad/ABI, dependencias y supply chain, empaquetado Debian/Ubuntu
  y Arch/Omarchy, build, despliegue e instalación. Nuevas referencias
  `app-compatibility.md`, `debian-packaging.md`, `arch-packaging.md`,
  `deployment-and-install.md`.
- `project-status` (project, orchestrator): orquestador _observar → higienizar →
  cerrar_; absorbe el tablero de `project-audit` y el release de `project-publish`.
  Nueva referencia `releasing` y `readiness-checklist.md`; conserva
  `gate-husky.sh`, `review-vs-plan.py` y las composite actions pineadas
  (`setup-node`, `actionlint`, `secret-scan`).
- `plan-testing` (plan, orchestrator): lee el proyecto y produce un plan completo
  de tests integrados antes de ejecutar red-green-refactor.
- ADR-0019 con la racionalidad del catálogo v9.
- Registry: `role-linux` gana `compat_check`, `package`, `install`; `project-status`
  gana `status_board`, `repo_scan`, `hygiene` (aprobación), `local_gates` y `publish`
  (aprobación).
- Snapshot congelado `docs/architecture/skill-index-9.0.0.json`.

### Changed

- `project-libraries` → `role-linux` (dominio `project`→`role`).
- `plan-continue` → `project-status` (dominio `plan`→`project`); scripts de estado
  consolidados en una sola copia (antes duplicados con `project-audit`).
- `plan-validators` → `plan-testing` (`atomic`→`orchestrator`).
- Privilegios por operación: `project-status` no lleva `disable-model-invocation`;
  la mutación se gana en el registry con `approval_required`. El flag queda solo en
  `local-*`.
- `INDEX_VERSION` del generador de índice corregido a `9.0.0` (estaba en `7.0.0`).
- Pipeline y handoffs: SCHEMAS/INTEGRATE/STATUS → `project-status`, VALIDATE →
  `plan-testing`, `libraries` → `role-linux`, `integrate_publish` →
  `integrate_release`. Plantillas y `.machineroom/project.yaml` actualizados.
- Enum de roles en `plan.schema.json` y en la prosa: `role-design` fuera,
  `role-linux` dentro.
- Dominio semántico documentado en ARCHITECTURE.md y TAXONOMY.md.

### Removed

- `role-design` (role): la dirección visual se delega a la skill externa Impeccable
  (`impeccable-design-polish`).
- `project-audit` (project): tablero → `project-status`; dependencias → `role-linux`.
- `project-publish` (project): el release pasa a `project-status`.
- Snapshot `docs/architecture/skill-index-8.0.0.json` (sustituido por el 9.0.0).
- Exclusiones de `mypy.ini`/`ruff.toml` que existían solo por el `inicio_plan.py`
  duplicado entre `plan-continue` y `project-audit`.

### Fixed

- Conteo de skills desactualizado en README.md, docs/TAXONOMY.md y
  ARCHITECTURE.md (decía 16/17 con 17 reales).

## [8.1.1] - 2026-11-16

### Fixed

- `pi_discovery_check` now accepts both `package` and `top-level` skill origins for native discovery (harness/pi)
- PR title regex in reusable workflows allows hyphen in scope (e.g., `top-level`)

### Changed

- CI workflows: updated PR title validation pattern to `[-a-z0-9._/]+` for unambiguous hyphen support

## [8.1.0] - 2026-11-16

### Added

- New skill `project-audit` (project domain, atomic) for repo health board and evolution plan
- 41 new reference files across 10 skills (project-architecture, project-libraries, project-publish, role-back, role-front, web-performance, plan-validators, local-security, project-machineroom, project-audit)
- Extended skill_spec.py validator: description template regex (warn), keywords array (warn), cross-ref targets in frontmatter/description (error), explicit size limits (lines ≤500, tokens ≤5000)
- Skill `project-libraries` gains registry entry with `sca_scan` and `sbom_generate` operations
- Skill `project-publish` gains `versioning-guide.md` and `changelog-guide.md` references
- New intent `repo_starting` in intent-map.yaml routing to `project-audit`

### Changed

- **Metadata normalization** across all 17 skills: unified `author` to `Soluciones-Alexendros`, patch-bumped versions, `keywords` string→array with skill+domain+3-5 terms, `compatibility` array, `allowed-tools` audit/atomic/orchestrator alignment, `disable-model-invocation` only on `local-*`/`project-publish`
- **Description template** enforced: `[Capability]. Use when [contexts]. Not for [limit] (→ neighbor-skill)` with 14 new cross-reference arrows added
- **Type reclassification**: `project-libraries` audit→atomic (+Bash), `project-publish` atomic→orchestrator, `project-machineroom` stays orchestrator (correction)
- **Orchestrator deduplication**: `plan-continue` now pure phase router + status bump; repo health board moved to new `project-audit` skill; `project-machineroom` stays self-audit only
- **Documentation sync**: TAXONOMY.md, README.md, AGENTS.md updated to 17 skills; skill-index.json regenerated
- **Validation tooling**: skill_spec.py extended with description template (warn), keywords array (warn), cross-ref targets, size limits; skill_links.py verifies cross-ref targets

### Removed

- Skill `local-email` and its Proton driver (`tools/email/`)
- Orphan directory `skills/data-linkml/`
- `project-libraries` from audit skills list (now atomic)

### Fixed

- Mypy exclude for `skills/project-audit/` (duplicate `inicio_plan.py` module)
- Test expectations updated: `EXPECTED_REGISTRY_TOOLS` 11→13, `EXPECTED_OPERATIONS` 33→37, catalog tests 16→17 skills, `USER_SCOPE_COMPONENTS` 22→23, cursor install expected 23→24, Pi catalog test lenient
- 41 trailing whitespace issues removed from new reference files

### Security

- `project-libraries` now `atomic` (+Bash) to execute SCA pipeline; `allowed-tools` updated accordingly
- `project-machineroom` confirmed `orchestrator` (not `audit`) due to `plan_self_change` write + `doctor.py` Bash usage

### Documentation

- 7 future skill gaps documented in `tasks/decisions-skills-repertoire.md`: `local-network`, `local-containers`, `project-dependencies`, `project-licenses`, `role-api`, `role-data`, `web-api-security`

## [8.0.1] - 2026-11-15

### Changed

- `$HOME/.machineroom` accepts only a verified release
  (`scripts/runtime-sync.sh install --version X.Y.Z`). A development checkout
  is refused, the manifest records `release:<version>` instead of a temporary
  extract path, and that install rewrites user hooks before the directory swap.
  The development checkout stays the working tree.
- Pi calls share one model scope (`extensions/machineroom/model-scope.json`):
  default `opencode-go/deepseek-v4.1-flash`; keep that model,
  `opencode-go/deepseek-v4-pro`, `opencode/*free*` and `nvidia/*nemotron*`.
  `kimi-coding` and the other opencode-go models are rejected before spawn.
- The shell prefilter lives in `deny-list.json`. `.cursor/hooks.json` copies that
  string and the Pi extension loads it.
- Pi RPC discovery and subagent spawn retry a connection that dies before
  producing output, with backoff. Timeouts and partial output are not retried.
- A Pi subagent spawn settles once. The process launch lives in
  `extensions/machineroom/call.ts`.
- The path guard allows writes inside the launch directory and its
  subdirectories. Secret directories stay blocked.

## [8.0.0] - 2026-11-10

BREAKING: the product, repository, machine runtime and project state directory
are renamed to **machineroom**. The old names survive only as explicit legacy
constants, fallbacks and history.

### Changed

- Brand, package name, plugin manifest and docs use `machineroom` / `mr-`
  prefixes (`mr-planner`, `mr-verifier`, `mr-worker`, `mr_subagent`,
  `/mr-status`).
- Machine runtime moves from `~/.autoworkspace` to `~/.machineroom`;
  `scripts/runtime-sync.sh` migrates once and refuses two runtimes.
- Project state moves from `.autoworkspace/` to `.machineroom/`; the router,
  executor and orchestrator read the new directory with a deprecation warning on
  the legacy one and expose `--migrate`. Removal is scheduled for 9.0.0.
- `project-autoworkspace` becomes `project-machineroom` (frontmatter, keywords,
  execution id, registry and intent map).
- Release assets are published as `machineroom-<version>.tar.gz`; manifests are
  `.machineroom-install-manifest.json`, `.machineroom-full-manifest.json` and
  `.machineroom-install-journal.json`.

### Added

- `tools/state_paths.py` and `tools/harness/naming.py` as single sources for the
  state directory and the brand/prefix map.
- Shared shell-gate policy `extensions/machineroom/deny-list.json`, consumed by
  the Cursor hook and by a new Pi gate (`extensions/machineroom/gates.ts`) that
  blocks `bash` tool calls and `!` commands.
- `extensions/machineroom/path-guard.ts` is versioned and fail-closed outside
  `~/Work`, and protects the machineroom runtime.
- `tools/validate/contract_parity.py` binds the Cursor rule (SSOT) to the
  `sessionStart` pointer by digest; `session_start.py` no longer duplicates the
  contract text.

### Removed

- The duplicated shell-gate regexes in `.cursor/hooks/shell_gate.py` (now loaded
  from the shared policy file).

## [7.1.4] - 2026-11-10

### Changed

- Package rename toward machineroom (`package.json` name) plus harness naming SSOT (`tools/harness/naming.py`) and living-doc brand updates; patch bump required so `package.json` stays ahead of tag `v7.1.3` for `cut_tag --check-repo`.

## [7.1.3] - 2026-11-10

### Fixed

- `scripts/lib/link-skills.sh` derives `VERSION` from `package.json` instead of pinning `7.1.0`, and `doctor.py` accepts that derivation while still failing a stale literal (regression test added).
- The Cursor `beforeShellExecution` matcher is whole-word, so ordinary `git`/`python` text that merely contains substrings such as `chapter`, `adapter` or `curly` no longer enters the shell gate. `sshd` stays gated. `docs/harness-integration.md` now says 17 skills.
- Cursor user-scope full install (`--user --components full`) is now scope-aware: the project rule is omitted and reported because Cursor keeps user rules in Settings, and owned components dropped by a scope change are pruned. A foreign `~/.cursor/hooks.json` is never overwritten.

### Added

- `scripts/cursor-user-rule.sh` prints (or `--copy`s) the whole rule, frontmatter included, for Cursor Customize -> Rules, since user rules live in the account and not on disk. `autoworkspace.mdc` now carries a descriptive `description` and a structured Markdown body.
- Machine runtime at `~/.autoworkspace` via `scripts/runtime-sync.sh` (`sync` from a checkout, or `install --version` from a verified release). User-scope Cursor/Pi installs link relatively into that tree (skills, agents, hooks, `hooks.json`, Pi `extensions/autoworkspace.ts`) and refuse to link a development checkout.
- Install/update failures report `component`, `function` and `detail` (`FAIL …` on stderr; `failures[]` with `--json`) after validating each payload path and each created link.

### Changed

- Full Cursor manifest moves to schema v2 (`{path, kind}` entries, `scope`, `omitted`); v1 manifests remain readable and uninstall honors both.
- User-scope `hooks.json` is a relative symlink into the runtime (user-scoped commands written there) instead of a generated file under `~/.cursor`.
- Docs drop leftover Alignux project references (`local-security` 7.1.0 -> 7.1.1).

## [7.1.2] - 2026-11-10

### Changed

- Clean Code pass across `tools/`: remove dead `freeze_quality_debt`, shared cancellable subprocess helper, clearer digests/verifiers/`run_operation` fence, and install docs pinned to `v7.1.1`.

## [7.1.1] - 2026-11-10

### Fixed

- Release provenance resolves `VERSION` from `needs.publish.outputs.version` (or a `v*` tag), never from a bare branch name — closes the `vmain` / empty-assets failure mode of `v7.1.0`.
- Post-release smoke downloads assets, verifies checksum + attestation, and bootstraps Pi/Cursor without models.
- Harness isolation: deny-by-default `ExecutionPolicy`; Cursor acceptance rejects `--force`/`--yolo`; shared `RunWorkspace` staging with independent verifiers.
- Cursor native policy (C): `beforeShellExecution` allow/deny/ask observed via headless Cursor without `--force`/`--yolo`.
- Task evidence digests are artifact-scoped so parallel sibling writers do not falsely invalidate `complete_task`.

### Added

- `make readiness` aggregates validate/test/smoke/typecheck/lint/native/e2e; exit 3 from native lanes blocks readiness (not PASS).

## [7.1.0] - 2026-11-09

- `local-email` 7.0.0 -> 7.1.0 (minor)
- `local-maintenance` 7.0.1 -> 7.1.0 (minor)
- `local-security` 7.0.0 -> 7.1.0 (minor)
- `plan-continue` 7.0.0 -> 7.1.0 (minor)
- `plan-specification` 7.0.0 -> 7.1.0 (minor)
- `plan-validators` 7.0.0 -> 7.1.0 (minor)
- `project-architecture` 7.0.1 -> 7.1.0 (minor)
- `project-autoworkspace` 1.0.0 (new) (minor)
- `project-libraries` 7.0.0 -> 7.1.0 (minor)
- `project-publish` 7.0.0 -> 7.1.0 (minor)
- `role-back` 7.0.0 -> 7.1.0 (minor)
- `role-clean-code` 7.0.0 -> 7.1.0 (minor)
- `role-design` 7.0.0 -> 7.1.0 (minor)
- `role-front` 7.0.0 -> 7.1.0 (minor)
- `web-compliance` 7.0.0 -> 7.1.0 (minor)
- `web-owasp` 7.0.0 -> 7.1.0 (minor)
- `web-performance` 7.0.0 -> 7.1.0 (minor)

  Harness natives, orchestration adapters, bootstrap attestation, project-autoworkspace skill 17

## [7.0.3] - 2026-11-03

### Fixed

- `local-maintenance` 7.0.0 -> 7.0.1 (patch)
- local-maintenance: `check_pkg_03` (PKG-03) ya no reporta falso positivo "installed: unknown" en kernels con nombre de paquete no estandar (`linux-omarchy`, `linux-cachyos`, ...): detecta el dueño del vmlinuz del kernel en ejecucion via `pacman -Qo /usr/lib/modules/$(uname -r)/vmlinuz` con fallback a la lista de candidatos. La comparacion pasa a tokens `[.-]` (pkgver `6.12.1.arch1-1` vs uname `6.12.1-arch1-1`), lo que corrige tambien un FAIL latente en kernels Arch estandar al dia.

## [7.0.2] - 2026-10-29

### Fixed

- `install.sh --target .` and other relative targets resolve against the installer checkout, not the current working directory. A `..` segment is refused. `--user` overrides `--target` and warns on stderr.
- Pi project skills stay in `.pi/skills`. User skills stay in `~/.pi/agent/skills` ([Pi Configuration](https://pi.dev/docs/latest/configuration)).

### Added

- Installer JSON reports version 7.0.2. Pi quickstart in `docs/harness-setup.md`. The install test matrix covers Pi idempotency, dry-run, a fake `HOME`, and absolute symlinks.

## [7.0.1] - 2026-10-29

### Added

- `scripts/install.sh --harness cursor|pi` AI wrapper with nested skills destinations and `--yes` / `--json` / `--dry-run`.
- `--yes` and `--json` on `install-cursor.sh` / `install-pi.sh` (via `link-skills.sh`); JSON reports `installed` / `changed` / `skipped` / `conflicts`.

### Fixed

- `install-cursor.sh --target .` (and checkout root) resolves to `.cursor/skills` instead of linking into the repository root; Pi equivalent uses `.pi/skills`.
- `shell_gate` allows `rm -rf` only under `/tmp/ai-*`, `/tmp/test-*`, and `/tmp/autoworkspace-*` for installer validation.

## [7.0.0] - 2026-10-29

### Fixed

- Promoción a estable de la línea 7.0.0. Conserva el registry central y el mínimo privilegio de 7.0.0-alpha.1.
- Catálogo de 16 skills congelado en docs/architecture/skill-index-7.0.0.json.

## [7.0.0-alpha.1] - 2026-10-29

### Fixed

- Centralización de ejecución en `tools/execution/registry.yaml` (schema validado) y eliminación de `skills/*/execution.yaml` para cumplir `compatibility: cursor, pi`.
- Mínimo privilegio de `allowed-tools` por `metadata.type` (audit sin Write/Bash); gate en `skill_spec.py`.

## [7.0.0-alpha.0] - 2026-10-29

### Breaking

- Harness support is Cursor and Pi. OpenCode, Codex and Copilot compatibility is removed, including `opencode.json`, `scripts/install-opencode.sh`, `scripts/install.sh`, and the committed `.opencode/` and `.agents/` trees. `.cursor/skills/` is not committed; installers create those symlinks.
- `skills/` is the only versioned skill catalog. `skill-index.json` is generated and gitignored. README and `docs/TAXONOMY.md` take the skill table from `<!-- SKILL-INDEX:START -->` / `<!-- SKILL-INDEX:END -->`.
- `templates/autoworkspace/` is `templates/harness/`. `templates/repo/` is `templates/product/`.
- The Python project lives in `tools/pyproject.toml`. Ruff and Mypy stay configured at the repository root.
- `local-proton` is `local-email`. The Proton client lives in `tools/email/drivers/proton/`. There is no skill alias.

### Added

- Cursor contract surfaces: `.cursor/hooks.json`, `session_start` / `shell_gate` hooks, `autoworkspace.mdc` always-apply rule, `aw-verifier` agent, and `.cursor-plugin/` metadata. `disable-model-invocation: true` on host-mutating local/project skills.

## [6.1.0] - 2026-10-26

### Added

- Suministro verificado dentro de `ci-gate`: jobs `secrets` (gitleaks 8.30.1 con checksum), `sca` (OSV-Scanner v2.7.0) y `zizmor` 1.31.1 con `--min-severity=medium` (A2, T1e).
- Diagramas de arquitectura con Archify fijado por SHA, fuentes JSON versionadas, validación en `ci-gate` y HTML solo como artefacto (T5).
- `docs/GLOSARIO.md` con la terminología canónica, su regla de idioma y el bloque `forbidden` validado en `ci-gate` (T3, glosario).
- CI-BACKLOG-01: higiene fail-closed, CLI `private_denylist`, detector G1, agregador `ci_gate`, formularios de issue YAML y control privado obligatorio en `main`/release (sin secreto en PR).

### Changed

- Renovate sin automerge y con cuarentena de releases: `minimumReleaseAge` de 3 días (14 para majors), `internalChecksFilter: strict` y `platformAutomerge: false` (A1, T1d).
- Terminología canónica aplicada a los textos vivos del canon (T3).
- Retirada de la deuda ruff/mypy congelada, con residuo de `# noqa` acotado (T6).
- Identidad de producto alineada a 6.1.0 en `package.json`, `pyproject.toml`, `package-lock.json` y `uv.lock`; `npm run typecheck` ejecuta `mypy --strict` (CI-BACKLOG-01).

### Fixed

- Pin del canon a `676be75` (`v6.0.0`) en los cinco usos (T1b).
- Expresiones de GitHub fuera de `run:` en `ci.yml` y `version.yml` mediante `env: BASE_REF` (A5, T1c).
- `release.yml` y las herramientas de CI fijadas: gitleaks binario en lugar de la action, `persist-credentials: false`, `enable-cache: false`, `cargo-llvm-cov@0.9.1`, `cargo-deny@0.20.2`, `cargo-audit@0.22.2` y actionlint 1.7.12 con checksum (A3, A4, A6, T1f).
- Contenidos y referencias obsoletos del canon, con `release_coherence` comprobando la versión del README (T2).
- Enlaces externos del canon limitados a owners permitidos y verificados (T4).
- Plantillas de plan, banners de ADR y `check-ignore` (T1).
- Denylist privada: ausencia/vacío/regex inválida/error dejan de salir como éxito; sin imprimir patrón ni coincidencia (CI-BACKLOG-01).

## [6.0.0] - 2026-10-25

### Changed

- **BREAKING:** autoworkspace es el host público del canon de flota (absorbe `repo-standard@e518eb1`). Callers pasan a `Soluciones-Alexendros/autoworkspace/.github/workflows/reusable-<stack>.yml@<SHA>`. Método de merge de la flota: `gh pr merge --auto --squash` (prohibidos `--merge` / `--rebase` / `--admin`). Plantilla de producto en `templates/repo/`.
- CI único con `ci-gate`: `pipeline-python` (uv, cobertura ≥77%), `pipeline-node` (format/lint/typecheck), `canon`, `hygiene`, `validate`, `check-bump`. Dev deps Python vía `pyproject.toml` + `uv.lock` (`uv sync --frozen`).
- Deuda ruff/mypy heredada congelada por `tools/validate/freeze_quality_debt.py` (retirada en P12); registrada en `.github/policy-exceptions.md`.

### Fixed

- `local-maintenance` 5.1.4 -> 5.1.5 (patch)
- `local-proton` 5.1.2 -> 5.1.3 (patch)
- `local-security` 5.1.1 -> 5.1.2 (patch)
- `plan-continue` 4.3.4 -> 4.3.5 (patch)
- `project-libraries` 4.1.0 -> 4.1.1 (patch)
- `project-publish` 4.3.2 -> 4.3.3 (patch)
- `web-compliance` 4.1.1 -> 4.1.2 (patch)
- `web-owasp` 4.2.0 -> 4.2.1 (patch)

  P11 T5: formato mecánico, contratos alineados, freeze de deuda

- `local-maintenance` 5.1.3 -> 5.1.4 (patch)
- `local-proton` 5.1.1 -> 5.1.2 (patch)

  P11 T4: redact local paths / PROTON_USER example

- `plan-continue` 4.3.3 -> 4.3.4 (patch)
- `project-publish` 4.3.1 -> 4.3.2 (patch)
- `web-compliance` 4.1.0 -> 4.1.1 (patch)

  P11 T3: desduplicar canon refs, validador ADR, package vendor

- `plan-continue` 4.3.2 -> 4.3.3 (patch)

  P11 T2: inicio-plan apunta a REUTILIZACION (sin docs/repo-standard)

- `plan-continue` 4.3.1 -> 4.3.2 (patch)

  Avoid CodeQL secret string literals in inicio_plan/scan_repo user-facing text and pattern type names.

- `plan-continue` 4.3.0 -> 4.3.1 (patch)

  Rename pattern-hit keys so CodeQL clear-text sinks stop treating report fields as secret sources.

- `local-maintenance` 5.1.2 -> 5.1.3 (patch)

- `local-maintenance` 5.1.1 -> 5.1.2 (patch)

- `local-maintenance` 5.0.0 -> 5.1.0 (minor)
- `local-proton` 5.0.0 -> 5.1.0 (minor)
- `local-security` 5.0.0 -> 5.1.0 (minor)
- `plan-continue` 4.2.0 -> 4.3.0 (minor)
- `plan-specification` 4.1.0 -> 4.2.0 (minor)
- `plan-validators` 5.0.0 -> 5.1.0 (minor)
- `project-architecture` 4.0.0 -> 4.1.0 (minor)
- `project-libraries` 4.0.1 -> 4.1.0 (minor)
- `project-publish` 4.2.0 -> 4.3.0 (minor)
- `role-back` 1.1.0 -> 1.2.0 (minor)
- `role-clean-code` 1.1.0 -> 1.2.0 (minor)
- `role-design` 4.1.0 -> 4.2.0 (minor)
- `role-front` 1.1.0 -> 1.2.0 (minor)
- `web-compliance` 4.0.0 -> 4.1.0 (minor)
- `web-owasp` 4.1.0 -> 4.2.0 (minor)
- `web-performance` 4.0.0 -> 4.1.0 (minor)

  execution contracts + P0 containment + canonical gate

## [5.0.0] - 2026-10-17

### Changed

- **Breaking:** taxonomía v5 — catálogo de **16 skills** en 5 dominios (`plan`, `local`, `project`, `web`, `role`), sin aliases ni carpetas vacías de compatibilidad. `system-maintenance`, `system-security` y `system-proton` pasan a `local-maintenance`, `local-security` y `local-proton` 5.0.0; `plan-validation` pasa a `plan-validators` 5.0.0.
- `local-maintenance` absorbe la skill `system-health`: medir la salud del sistema es una subfase del mantenimiento (`probe_system` → `audit_quick`/`audit_full` → `report_render` → remediación).
- Health Score con 5 categorías ponderadas: `security` 35, `updates` 25, `hygiene` 20, `resources` 10, `stability` 10 (nueva: LOG-06/LOG-08 salen de seguridad). Puntuación ponderada por severidad (`STATUS_VALUES` PASS 100 / WARN 40 / FAIL 0; `SEVERITY_WEIGHTS` P0 8 … P4 1); `SKIP`/`ERROR` ya no penalizan.
- `check_pkg_06` en apt compara contra `apt-cache dumpavail` (antes `apt list --manual-installed`, falso positivo de ~335 paquetes): solo cuenta paquetes realmente fuera de repositorio.
- `check_fs_11_inodes` emite PASS (P4) cuando los inodos están sanos.
- `plan-validators` absorbe `project-testing`: inventario obligatorio de comportamiento y pruebas integradas para rutas HTTP/cliente, funciones, jobs/colas/cron y flujos E2E, con trazabilidad a la suite estándar.
- `project-publish` 4.2.0 absorbe `project-hooks`: Husky, lint-staged, pre-commit, pre-push y gates locales forman parte del cierre de trabajo.
- Invocación recurrente de roles: `plan-specification` 4.1.0 y `plan-continue` 4.2.0 exigen reevaluar e invocar `role-back` 1.1.0, `role-front` 1.1.0, `role-design` 4.1.0 y `role-clean-code` 1.1.0 al iniciar un plan y antes de cada acción de implementación; el router y las plantillas recogen la misma regla.

### Removed

- Skill `system-health` (contenido integrado en `local-maintenance`).
- Skill `project-testing` (contenido integrado en `plan-validators`).
- Skill `project-hooks` (contenido integrado en `project-publish`).

## [4.1.0] - 2026-10-17

### Added

- `role-clean-code` 1.0.0: método ejecutable e idiomático para escribir código limpio y refactorizar con comportamiento preservado, basado en los fundamentos de _Clean Code_. Incluye principios esenciales, protocolo de refactor, diseño emergente/concurrencia y heurísticas priorizadas en referencias progresivas. Catálogo: **19 skills** en 5 dominios.
- Routing determinista y semántico ES/EN para «clean code», «código limpio», refactorización, nombres significativos, funciones pequeñas y código duplicado.

## [4.0.0] - 2026-10-11

### Added

- Pipeline Autoworkspace: `templates/autoworkspace/` (`project.yaml`, `status.yaml`) y `tools/workspace-router/` (fases DEFINE→STATUS + bump declarativo).
- Renovate cubre también `pip_requirements` / `pep621`; referencia `renovate-grouped.md`.
- `role-front` 1.0.0 y `role-back` 1.0.0: agentes especialistas de implementación con métodos ejecutables.

### Security

- `pytest` 8.3.5 → 9.0.3 (GHSA-6w46-j5rx-g56g).
- Hallazgos de secretos en `scan_repo` / `inicio_plan`: solo path/línea/tipo/fingerprint (sin valor).

### Changed

- **Breaking:** producto renombrado a **autoworkspace** (antes agent-skills).
- **Breaking:** taxonomía v4 — 18 skills en 5 dominios (`plan`, `system`, `project`, `web`, `role`). Prefijo del nombre = dominio.
  - `planning-*` → `plan-specification`, `plan-continue`, `plan-validation` (sin sufijo `driven-development`).
  - `operate-{health,maintenance,security}` → `system-*`; `build-proton-suite` → `system-proton`.
  - `verify-{hooks,testing,architecture,dependencies}` → `project-{hooks,testing,architecture,libraries}`; `operate-release` → `project-publish`.
  - `verify-{compliance,owasp,performance}` → `web-*`.
  - `build` pasa a dominio `role`: `role-front`, `role-back`, `role-design` (fusión interface + design-system).
- `plan-continue` absorbe el análisis de repo de `verify-repo` (scripts y refs de inicio de plan).
- `plan-specification` absorbe el desglose de `planning-task-breakdown`.
- `role-back` destila patrones serverless (caché/KV, colas, rate limit, blobs, búsqueda); Upstash como proveedor de ejemplo.
- `project-publish` 4.0.0 → 4.1.0 (merge-watch listen + política merge commit).

### Removed

- Skills finas: `operate-lifecycle`, `operate-monitoring`, `verify-fullaudit`, `build-automation`.
- Skills de lenguaje/ecosistema: `build-typescript`, `build-upstash` (contenido útil en `role-back`).
- Skills absorbidas: `planning-task-breakdown`, `verify-repo`, `build-interface`, `build-design-system`.

## [3.0.2] - 2026-10-05

### Changed

- Bump del grupo de GitHub Actions (Dependabot #7): actualización de los SHA fijados en `.github/workflows/*`.

## [3.0.1] - 2026-10-05

### Changed

- `devDependencies.lint-staged` 15.5.2 → 17.6.0 (Dependabot #8).

## [3.0.0] - 2026-10-05

### Changed

- **Breaking:** estándar v3.0 OpenCode-first: 25 skills en layout plano `skills/<name>/SKILL.md`.
- **Breaking:** nombres en inglés (`operate-health`, `operate-maintenance`, `operate-security`, `verify-dependencies`) y frontmatter de 6 claves (`name`, `description`, `license`, `compatibility`, `metadata`, `allowed-tools`); `compatibility` = `opencode, codex, cursor, copilot`, `metadata` string→string, sin dependencia de un único vendor.
- 4 skills largas extraídas a `references/` manteniendo `SKILL.md` < 200 líneas; referencias `→` reescritas a nombres ingleses; `docs/TAXONOMY.md` actualizado.

### Added

- Router determinista `tools/skill-router/` (`route.py`, `build_index.py`, `intent-map.yaml`) y `skill-index.json` regenerable (25 skills).
- Harness OpenCode-first: `AGENTS.md`, `opencode.json`, `.opencode/agents/`, `templates/SKILL_TEMPLATE.md`.
- Validación v3 en `run-validation.sh` (frontmatter, referencias, arcos domain-scoped, paridad de índice, smoke del router) y guías en `docs/`.

## [2.2.0] - 2026-09-30

### Added

- Skills `verificar-dependencias` 1.0.1 y `operar-salud-sistema` 1.1.0 al catálogo (19 skills).
- Validadores `tools/validate/release_coherence.py` y `tools/validate/hygiene.py`.
- Corte de tag y GitHub Release: `tools/version/cut_tag.py` y workflow `release.yml` (notas desde el changelog, SHA pinning, provenance).
- `SECURITY.md`, `.github/CODEOWNERS`, `.github/dependabot.yml`, `requirements-dev.txt`.
- Archivo de operador `docs/archives/perfil-equipo-local.md` (fuera del paquete de la skill).

### Changed

- Canon de formulación en español (`docs/STANDARD.md`): descripción `Usar cuando` / `No usar para`, encabezados Propósito / Cuándo usar / Referencias.
- Puntos de entrada de las 19 skills alineados al canon. Minor: `operar-mantenimiento` 2.2.0, `disenar-constitucion` 1.2.0, `operar-salud-sistema` 1.1.0, `operar-seguridad` 2.2.0, `verificar-owasp` 2.2.0. Patch en el resto.
- Encabezados históricos del changelog a `## [X.Y.Z] - AAAA-MM-DD`.
- `contrast.py`: exit 1 cuando el par no cumple AA.

### Fixed

- Catálogo README (decía 17) alineado a 19 carpetas y a TAXONOMY.
- `verificar-owasp`: valla del formato de informe y sección Estructura que citaba `languages/`, `infrastructure/` y LICENSE inexistentes.
- `verificar-dependencias`: dejaba de documentar scripts que no existen.
- `release.yml` instalaba PyYAML, extraía notas del changelog y dejaba de usar `generate_release_notes`.

## [2.0.0] - 2026-09-27

- `construir-typescript` 2.0.0 -> 2.0.1 (patch)
- `construir-upstash` 1.0.0 -> 1.0.1 (patch)
- `verificar-compliance` 2.0.0 -> 2.0.1 (patch)

  Limpieza de referencias aspiracionales a skills inexistentes (web-nextjs, datos-\*, cli-upstash, entorno-aislado); linaje absorbido (web-playwright, webapp-testing, web-rendimiento) conservado

- `construir-typescript` 1.0.0 -> 2.0.0 (major)
- `construir-upstash` 0.4.0 -> 1.0.0 (major)
- `disenar-arquitectura` 0.3.0 -> 1.0.0 (major)
- `disenar-constitucion` 0.2.1 -> 1.0.0 (major)
- `disenar-design-system` 0.2.0 -> 1.0.0 (major)
- `disenar-interfaz` 0.3.0 -> 1.0.0 (major)
- `operar-lifecycle` 0.1.0 -> 1.0.0 (major)
- `operar-mantenimiento` 1.0.0 -> 2.0.0 (major)
- `operar-release` 1.0.0 -> 2.0.0 (major)
- `operar-seguridad` 1.0.0 -> 2.0.0 (major)
- `verificar-compliance` 1.0.0 -> 2.0.0 (major)
- `verificar-fullaudit` 1.0.0 -> 2.0.0 (major)
- `verificar-hooks` 2.0.0 -> 3.0.0 (major)
- `verificar-owasp` 1.0.0 -> 2.0.0 (major)
- `verificar-performance` 2.0.0 -> 3.0.0 (major)
- `verificar-repo` 1.0.0 -> 2.0.0 (major)

  Reestructuración a 4 familias por fase SDLC (disenar/construir/verificar/operar); fusión email-proton+protonpass → construir-proton-suite v1.0.0; dominios datos, integraciones suprimidos

## 1.0.0 - 2026-09-27

> Tag `v1.0.0` no publicado en el remoto (solo existió en local): sin enlace de comparación.

- Consolidación FASE-4 (18 skills, 7 dominios): `docs/TAXONOMY.md`, `README.md` y `tools/validate/skill_spec.py` alineados a los nombres reales; `web-seguridad` con cuerpo íntegramente en ES (tecnicismos en inglés preservados).
- Tabla de renombros/fusiones:
  | Antes                 | Ahora               | Tipo                                  |
  | --------------------- | ------------------- | ------------------------------------- |
  | `web-rendimiento`     | `web-performance`   | renombro                              |
  | `design-system`       | `web-design-system` | renombro                              |
  | `typescript-avanzado` | `codigo-typescript` | renombro                              |
  | `repo-starting`       | `repo-audit`        | renombro                              |
  | `repo-precommit`      | `repo-hooks`        | renombro                              |
  | `repo-ending`         | `repo-release`      | renombro                              |
  | —                     | `repo-lifecycle`    | nueva (enrutador audit/hooks/release) |
  | —                     | `web-fullaudit`     | nueva (orquestador de auditoría web)  |
  | `web-playwright`      | —                   | suprimida                             |
  | `webapp-testing`      | —                   | suprimida                             |
- Canon `docs/architecture/ + docs/REUTILIZACION.md (P11) ` (solo lectura): `structure.md`, `ci-cd.md`, `release.md`, `security.md`, `templates/` (PR, issues, commitlint)
- Autoversionado semver por magnitud: `tools/version/bump.py`.

## [0.1.0] - 2026-09-26

Primera publicación pública del repo `Soluciones-Alexendros/autoworkspace` (21 skills, licencia MIT).

- Estructura `skills/<nombre>/` con frontmatter normalizado (`license: MIT`, `metadata` con autor, versión, dominio e idioma).
- Validadores `tools/validate/` (spec + enlaces), CI en `.github/workflows/` y `run-validation.sh` agregado.

[Unreleased]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.4.0...HEAD
[12.4.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.3.0...v12.4.0
[12.3.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.2.1...v12.3.0
[12.2.1]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.2.0...v12.2.1
[12.2.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.12...v12.2.0
[12.1.12]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.11...v12.1.12
[12.1.11]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.10...v12.1.11
[12.1.10]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.9...v12.1.10
[12.1.9]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.8...v12.1.9
[12.1.8]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.7...v12.1.8
[12.1.7]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.6...v12.1.7
[12.1.6]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.5...v12.1.6
[12.1.5]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.4...v12.1.5
[12.1.4]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.3...v12.1.4
[12.1.3]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.2...v12.1.3
[12.1.2]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.1...v12.1.2
[12.1.1]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.1.0...v12.1.1
[12.1.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v12.0.0...v12.1.0
[12.0.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v11.3.1...v12.0.0
[9.2.1]: https://github.com/Soluciones-Alexendros/machineroom/compare/v9.2.0...v9.2.1
[9.2.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v9.1.0...v9.2.0
[9.1.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v9.0.2...v9.1.0
[9.0.2]: https://github.com/Soluciones-Alexendros/machineroom/compare/v9.0.1...v9.0.2
[9.0.1]: https://github.com/Soluciones-Alexendros/machineroom/compare/v9.0.0...v9.0.1
[9.0.0]: https://github.com/Soluciones-Alexendros/machineroom/compare/v8.1.1...v9.0.0
[7.1.4]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.1.3...v7.1.4
[7.1.3]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.1.2...v7.1.3
[7.1.2]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.1.1...v7.1.2
[7.1.1]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.1.0...v7.1.1
[7.1.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.0.3...v7.1.0
[7.0.3]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v7.0.2...v7.0.3
[6.0.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v5.0.0...v6.0.0
[5.0.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v4.1.0...v5.0.0
[4.1.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v4.0.0...v4.1.0
[4.0.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v3.0.2...v4.0.0
[3.0.2]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v3.0.1...v3.0.2
[3.0.1]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v3.0.0...v3.0.1
[3.0.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v2.2.0...v3.0.0
[2.2.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v2.0.0...v2.2.0
[2.0.0]: https://github.com/Soluciones-Alexendros/autoworkspace/compare/v0.1.0...v2.0.0
[0.1.0]: https://github.com/Soluciones-Alexendros/autoworkspace/releases/tag/v0.1.0
