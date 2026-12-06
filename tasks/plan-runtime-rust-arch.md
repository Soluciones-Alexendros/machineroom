# Núcleo Rust de Machineroom para Arch Linux

Base de paridad: `b97e698`, versión de árbol 10.0.2, 14 skills, 10 herramientas y 40 operaciones. La validación inicial obtuvo 685 pruebas pytest aprobadas. La versión de entrega se determina según los cambios de compatibilidad.

## F0 · Instalación verificable y recuperable

- [x] Fijar el corpus de CLI de `doctor` sobre fixtures independientes del host. Cubre los cuatro códigos de salida, los estados `blocked` y `not_run`, la detección de colisiones y los motivos por comprobación.
- [x] Fijar el corpus de referencia de `validate`, `run` y los comandos de instalación. Cubrir efectos sobre disco, reintentos y rechazos sin depender de un agente o de una release remota.
- [x] Medir el p95 local de los dos hooks instalados de Grok Build y registrar el contexto emitido por `sessionStart`.
- [ ] Medir tokens con el loader y el modelo fijado de cada harness. Repetir el benchmark en el runner Arch antes de ratificar el umbral de promoción.
- [x] Registrar en el canary fijado el p95 de los hooks del runtime instalado. El ensayo local de `fa74604` dio 26,544 ms para `beforeShellExecution`, 19,822 ms para `sessionStart` y 335 bytes UTF-8 de contexto. El benchmark del canary registra latencia y bytes.
- [x] Generar `machineroom.lock` reproducible con inventario de archivos y permisos. Incluirlo en el archivo antes del checksum, la atestación y la firma. Verificarlo durante publicación y extracción de releases. Los archivos históricos atestados pueden carecer del lock.
- [x] Proteger la ruta de runtime existente con intercambio atómico, bloqueo común, comprobación de salud y recuperación de activación pendiente. Probar `SIGKILL` antes de activar, después de activar y después de confirmar. Verificar rollback desde la CLI con enlaces de harness ya instalados.
- [x] Instalar en el directorio real `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`, con intercambio atómico y dos versiones anteriores elegibles para rollback. Importar de forma idempotente el runtime anterior y mantener `~/.machineroom` como alias de compatibilidad. Guardar el directorio migrado y las generaciones fuera de la ventana como respaldos.
- [x] Configurar el canary Arch nocturno con clientes reales, matrices fijada y latest, y un aviso deduplicado si falla. La promoción llama al modo fijado. El workflow conserva digest, paquetes, versiones y resultados según avanza cada ejecución.
- [x] Confirmar el modo fijado del canary en GitHub Actions. Grok Build 2.0.9, Codex 0.173.0 y OpenCode 2.4.4 pasaron el nivel A en el contenedor Arch. OpenCode usa el artefacto Linux oficial con SHA-256 fijado. [Ejecución](https://github.com/Soluciones-Alexendros/machineroom/actions/runs/47234687108/job/144710558359)
- [ ] Confirmar la ejecución programada con ambas matrices tras incorporar el workflow a la rama predeterminada.

Salida: baseline registrado, canary ejecutado e instalación interrumpida recuperada a una release íntegra. Decisión registrada en el [ADR-0022](../docs/architecture/decisions/ADR-0022-machineroom-runtime-rust.md).

### Baseline medido

Payload de `b97e698` instalado en una ruta temporal. AMD Ryzen AI 7 350, x86_64, kernel `7.3.6-11-omarchy`, Python 3.15.2. Con cinco arranques de calentamiento y 100 muestras por proceso, el p95 fue **32,561 ms** para `beforeShellExecution` y **25,967 ms** para `sessionStart`. Este último emitió **335 bytes UTF-8** en `additional_context`. La cifra de bytes se registra como referencia de tamaño.

Para repetir la medición, ejecutar desde un proyecto de prueba y señalar un runtime instalado:

```bash
python3 /ruta/al/checkout/tools/harness/benchmark_hooks.py --runtime /ruta/al/runtime --samples 100
```

La medición incluye el arranque de Python y la respuesta JSON del hook. El evento de shell contiene `curl --version`; el hook únicamente evalúa esa cadena. El inventario actual configura los dos hooks para Grok Build. Para Codex y OpenCode sigue pendiente medir el contexto que carga cada cliente.

### Contratos del núcleo Python

| Entrada de referencia                                                   | Casos que debe reproducir el núcleo Rust                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tools/harness/doctor.py --json`                                        | `0` con enlaces válidos, `1` con deriva o colisión, `2` para argumentos inválidos y `3` con comprobación nativa bloqueada o sin ejecutar. Conservar los dos estados en JSON y el motivo por comprobación.                                                       |
| `run-validation.sh`                                                     | La validación normal genera el índice ignorado. `--check-index` compara el índice existente y los marcadores de catálogo sin reescribirlos. Devuelve `1` ante deriva o ausencia del índice y `2` ante flags inválidos o incompatibles.                          |
| `machineroom run PLAN`                                                  | Un plan revisado produce un parche y un manifiesto de integración en un flujo aislado. Un plan alterado devuelve `2` sin modificar la evidencia existente. Un adaptador de orquestación ausente devuelve `3` y permite reintentar sin crear estado.             |
| `machineroom-install runtime-install\|runtime-update\|runtime-rollback` | La simulación omite la publicación. Repetir una instalación idéntica conserva el directorio activo y el manifiesto. Checksum o atestación rechazados devuelven `1` con detalle JSON y conservan la release activa. El rollback conserva los enlaces existentes. |

## F1 · Conectividad y primer corte Rust

- [x] Ejecutar discovery nativo obligatorio de `codex`, `opencode` y `grok-build` en el canary. El ensayo local sobre un payload fuera del checkout detectó las 18 skills con Codex 0.174.0, OpenCode 2.4.4 y Grok Build 2.0.9.
- [ ] Confirmar discovery en ambas matrices del canary Arch. Completar la cobertura de instalación, reinstalación, retirada, overlays separados y colisiones por ID de los tres clientes.
- [x] Comprobar con `skills/list` en Codex 0.173.0 que el loader descubre ambas rutas de proyecto, `.agents/skills` y `.codex/skills`. Esto permite usar la ruta canónica durante la migración sin conservar dos copias del mismo ID.
- [x] Migrar en la reinstalación los enlaces de Codex gestionados por Machineroom a `.agents/skills`. Verificar con App Server que las 18 skills instaladas se descubren una vez y rechazar colisiones con skills ajenas.
- [x] Verificar las 18 skills instaladas en el ámbito de usuario con `grok inspect --json` en Grok Build 2.0.9. La comprobación de proyecto distingue la falta de confianza del fallo de discovery.
- [x] Verificar con OpenCode 2.4.4 que el servidor privado registra las 18 skills del runtime instalado y que cada ruta reportada resuelve al catálogo.
- [x] Compilar e instalar `mr` y `mr-mcp` estáticos para Linux x86_64 musl. Verificar fuera del checkout y con `PATH` vacío el estado, el digest del runtime y el inventario de release. Comparar un estado de esquema anterior con el núcleo Python.
- [x] Portar `mr doctor` con comprobaciones de enlaces, versiones, colisiones y discovery A/B. Comparar el JSON y los cuatro códigos de salida con el corpus Python usando `MR_TEST_RUST_BIN`.
- [x] Portar el índice y la comprobación de marcadores de catálogo a `mr validate`. Comparar las 18 skills con el índice generado por Python y conservar el modo de comprobación sin escrituras.
- [x] Integrar el gate de desarrollo en `mr validate --development` mediante el mismo `run-validation.sh` que ejecuta `make validate`. Conservar sus flags y códigos de salida.
- [x] Servir `status`, diagnóstico rápido y validación de inventario por stdio y socket Unix XDG con modo 0600 y comprobación de UID del par. Probar ambos transportes con el binario compilado. El socket es un transporte local de Machineroom.
- [x] Confirmar en CI el rechazo desde otro UID. La prueba conectó como `nobody` contra el socket de un usuario distinto en la ejecución 47227218041.
- [x] Probar una llamada MCP de Codex 0.173.0 mediante App Server. `mcpServer/tool/call` leyó `phase=VALIDATE` y `state_revision=71` de un proyecto temporal, sin iniciar un turno de modelo.
- [x] Exponer `run_registered` para el perfil piloto `init` por MCP con la opción explícita `--allow-init`.
- [x] Verificar llamadas MCP reales a `status` con OpenCode y Grok Build. El canary usa los clientes fijados y un proveedor sintético en loopback. Valida que el cliente recibe la fase y revisión del proyecto.

Salida: los tres clientes completan `status` por MCP en la matriz obligatoria. Un cliente ausente queda como `not_run` local y falla el canary.

## F2 · Runner y estado

- [x] Añadir `mr doctor --sandbox` para comprobar ABI de Landlock, arranque aislado de namespaces y límites efectivos en un scope de usuario.
- [x] Verificar en Omarchy `7.3.6-11-omarchy` Landlock ABI 11, namespaces y cgroups. La prueba de pérdida del bus de usuario exige código `3` en el diagnóstico y en `run init`, y comprueba que el proyecto sigue sin estado.
- [x] Ejecutar el preflight y el piloto `init` por CLI y MCP en una VM sin red con la imagen oficial de Arch y el kernel `7.3.6-arch1-2`. Landlock ABI 11, namespaces y cgroups pasaron. Con `user.max_user_namespaces=0`, ambos accesos bloquearon sin crear estado. El canary fijado ejecuta la misma prueba y conserva el log serie.
- [x] Incorporar el perfil v2 de `init` y compartirlo entre CLI, MCP y la ruta Python activada con `MR_CORE=rs`. El piloto monta el directorio por descriptor, rechaza cambios de identidad, vacía el entorno, aísla red y aplica Landlock y límites efectivos en un scope de usuario.
- [x] Declarar perfiles para las operaciones mutadoras del registry v2. Habilitar `schema_write`, `status_board`, `specify`, `plan`, `tasks` y `plan_self_change` como publicaciones de un archivo nuevo bajo `.machineroom`, con ruta y extensión declaradas y sin reemplazo. Compartir la ejecución aislada entre CLI, MCP opt-in y el puente Python con `MR_CORE=rs`.
- [x] Ejecutar `local_gates`, `red_green`, `sbom_generate` y `package` en Rust con recetas fijas de Make en una copia de archivos versionados. En Omarchy, el sandbox rechazó sockets, omitió estado y credenciales de prueba del original y exportó artefactos validados por digest desde un segundo sandbox.
- [x] Verificar con `mr review` el plan activo, la revisión Git, el recibo y los bytes de un parche para `integrate`, `implement_api`, `implement_ui` y `refactor`. La respuesta conserva `authorized: false`.
- [ ] Implementar una aprobación confiable y un ejecutor de promoción para los cambios revisados. El núcleo nativo bloquea la promoción mientras falta ese contrato.
- [x] Exponer con `mr plan-operation` los requisitos de destino, aprobación, snapshot y recuperación para operaciones de host y publicación. El puente nativo devuelve bloqueo antes de solicitar aprobación.
- [ ] Registrar ejecutores aprobados de host y publicación externa con ámbitos separados del worktree. Mantener la compatibilidad Python durante la transición.
- [ ] Probar operaciones permitidas y denegadas, incluyendo límites de archivos, secretos, conexiones, procesos y tiempo. Ejecutar el modo de observación en ensayos controlados. La garantía comprende las operaciones iniciadas por Machineroom.
- [x] Usar temporal, sincronización de archivo y directorio y reemplazo atómico bajo el bloqueo existente. Probar que un fallo de reemplazo conserva el estado anterior y permite reintentar. Mantener la prueba de concurrencia de actualizaciones distinguibles.
- [x] Probar `SIGKILL` en un escritor separado antes y después del reemplazo. Se conserva el estado completo correspondiente a cada punto y el siguiente escritor vuelve a adquirir el bloqueo.
- [x] Excluir del digest de evidencia los temporales del reemplazo de estado. Así, otro harness puede calcular el digest mientras un escritor publica `status.yaml`.
- [ ] Registrar si una necesidad observada justifica introducir `mrd`.

Salida: cero efectos observados fuera del ámbito declarado y una mutación funcional desde cada entrada. Ambas actualizaciones concurrentes sobreviven.

## F3 · Sustitución del núcleo

- [x] Portar `mr rollback` a Rust con el diario y bloqueo de Python. Probar recuperación tras un intercambio interrumpido y rechazo de un candidato cuyo digest cambió. En un runtime XDG instalado, Rust restauró la versión anterior con `PATH` vacío y `MR_CORE=py` volvió a la versión que se acababa de sustituir. El enlace de la skill siguió resolviendo durante ambos cambios.
- [x] Portar `mr install` y `mr runtime-sync`. Probar simulación, reintento sin intercambio, actualización, rollback y rechazo de checksum o atestación. La ruta remota autentica la descarga con `gh`; la fuente local debe tener inventario íntegro.
- [x] Ejecutar `mr run PLAN` desde el runtime instalado con el ejecutor vinculado al inventario de la release. Verificar el parche, el manifiesto y la evidencia en un proyecto temporal con un adapter de prueba. Un plan modificado o un HEAD diferente devuelve `2` y un adapter incompatible devuelve `3`.
- [x] Migrar a Rust la admisión por dependencias y capacidad, las oleadas y el veredicto final de `run PLAN`. La suite del scheduler cubre orden, dependencias fallidas, reanudación, concurrencia y cancelación.
- [x] Migrar la verificación y aplicación de parches. Git recibe los mismos bytes verificados en la comprobación y en la aplicación. Rust valida los digests del contenido resultante sin seguir enlaces. El flujo instalado dejó parche, manifiesto y evidencia en un árbol aislado.
- [x] Migrar la activación del plan, las transiciones de sus tareas, los recibos de cierre y la escritura durable bajo el bloqueo existente. Los lectores Python y Rust comparten el esquema. La escritura usa JSON compatible con YAML para conservar los tipos de los campos al leerlos.
- [x] Portar la creación y retirada de worktrees, la captura del parche binario y la lectura confinada de artefactos de evidencia. Probar reanudación exacta a partir del recibo, rechazo de bytes modificados e inclusión del flujo en el job Rust de CI.
- [x] Portar el bucle de admisión, espera, cancelación y parada tras fallo al scheduler Rust. El adaptador de la release ejecuta las tareas admitidas y devuelve sus resultados por un canal privado.
- [x] Reproducir los parches aceptados y sellar en Rust la base de cada worktree escritor. Verificar en ambos núcleos la restauración y el caso de parches que se anulan entre sí.
- [x] Validar en Rust la fase, la skill y las verificaciones requeridas por el registry para cerrar una tarea. Comprobar el digest histórico de artefactos, incluidos nombres Unicode, y rechazar enlaces simbólicos en archivos y directorios intermedios.
- [x] Automatizar en CI la instalación local y el recorrido de `mr run PLAN` fuera del checkout. Verificar el recibo, la reanudación sin volver a ejecutar el adaptador y el rechazo de evidencia modificada.
- [x] Construir y ejecutar en Rust la invocación del adaptador Grok con el sandbox de Grok habilitado. El supervisor Python conserva el PID, la captura y la cancelación del grupo.
- [x] Generar, ejecutar y reanudar en Rust planes guardados de la rutina `preparar`. El binario instalado verifica la propuesta en un worktree, calcula el digest y publica el manifiesto con evidencia enlazada al recibo.
- [x] Ejecutar ese flujo en CI con un `PATH` que contiene Git y un Grok de prueba y carece de Python y uv. Comprobar paridad del plan generado, rechazo de parches y manifiestos alterados y reanudación con el núcleo Python.
- [x] Comprobar en Omarchy el mismo flujo con un binario musl de release, un proyecto sin estado y un adaptador de prueba. `run` inicializó el proyecto con el perfil Linux y la segunda ejecución reutilizó el recibo.
- [ ] Medir el hook instalado y el contexto con `mr skills compile --budget`. Aplicar al corpus los objetivos ratificados en F0, inicialmente p95 de 20 ms y reducción de contexto de al menos 30 %.
- [ ] Incorporar `mrd`, SQLite WAL y proyección recuperable de `status.yaml` si la revisión de F2 acredita su necesidad. Verificar reinicio, reconstrucción y uso autónomo de la CLI.

## F4 · Distribución Arch

- [x] Probar el hook con pacman 7.1.0 en una raíz temporal sin privilegios. Una actualización de Python creó el marcador y una instalación inicial o actualización ajena lo dejó ausente. Verificar las unidades con `systemd-analyze --user verify` y comprobar que el marcador temporal activa el diagnóstico del runtime instalado en una unidad transitoria.
- [x] Construir con `makepkg` la receta estable desde un artefacto de prueba con inventario y la receta `machineroom-git` desde un repositorio efímero. Instalar, actualizar y retirar la receta estable en una raíz temporal de pacman, conservando el estado de usuario. Validar de nuevo el inventario instalado tras actualizar.
- [x] Medir un segundo desde la instalación local del paquete de prueba hasta el discovery de las 18 skills en Codex 0.173.0. La descarga, la verificación de una release pública y el recorrido de instalación de un comando en Arch limpio quedan pendientes.
- [ ] Validar las recetas con `namcap` y un chroot Arch limpio. Generar el PKGBUILD estable y la ficha AUR desde la primera release pública que contenga estos artefactos.
- [x] Corregir la ubicación de los ELF y la licencia de la receta `-git` según `namcap`. `makepkg` construyó ambas variantes y una actualización en una raíz temporal de pacman conservó el inventario a través del enlace de compatibilidad. Quedan los hallazgos de `namcap` sobre las dependencias Python del ejecutor opcional y la prueba en chroot.
- [ ] Mantener como entregas P1 independientes la política por identidad de harness, aprobación tras entradas no confiables, restauración btrfs y auditoría encadenada con journald. Medir detección de deriva, rollback y mutaciones fuera del ámbito durante el primer trimestre.

En cada fase, ejecutar `make validate` y las pruebas específicas sobre el producto instalado. `role-linux` cubre ABI, instalación, aislamiento y paquetes. `role-back` cubre MCP, políticas, auditoría y estado. Registrar las pruebas obligatorias sin ejecutar con motivo y resultado distinto de PASS.
