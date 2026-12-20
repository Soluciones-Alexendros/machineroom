# Plan — Panel de MachineRoom v2: diagnóstico, autorreparación y aprendizaje

> Plan de producto para la evolución del panel Tauri 2 (`ui/`, PR #253). Es un plan, no
> código: cada fase de abajo se convierte en su propio `tasks/plan-<versión>-*.md` y su
> propio PR cuando se apruebe. Plataforma de referencia: Omarchy sobre Arch Linux.

## 1. Punto de partida (PR #253)

Lo que ya hay y se conserva:

- Backend Rust (`ui/src-tauri/src/status.rs`) que ejecuta `mr doctor --harness all --user`
  y `mr doctor --fast`, agrupa por agente y decide el piloto (rojo, ámbar, azul, verde).
- Actividad por `/proc` (`claude`, `grok`, `opencode`, `mr-mcp`) para el azul.
- Frontend HTML/CSS/JS sin bundler, selector de tema Sistema/Claro/Oscuro, refresco cada 30 s.
- Solo lectura: capacidad `core:default` y un único comando, `machineroom_status`.
- PKGBUILD en `packaging/arch/panel-git`.

Lo que limita su utilidad hoy:

| #   | Limitación                                                                                | Efecto para el operador                                     |
| --- | ----------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| L1  | Cada refresco lanza dos `mr doctor` completos cada 30 s, aunque nada haya cambiado        | Coste de CPU constante; la ventana tarda en abrir con datos |
| L2  | Los hallazgos se muestran con el id y el `detail` crudo de doctor                         | Dice «qué» falla, no «por qué» ni «cómo se arregla»         |
| L3  | No hay acciones: para reparar hay que ir a la terminal y saber qué comando `mr` toca      | El panel informa pero no resuelve                           |
| L4  | No hay memoria: no se sabe cuándo pasó a rojo ni qué cambió entre comprobaciones          | Difícil relacionar un fallo con una actualización           |
| L5  | Solo existe mientras la ventana está abierta: sin bandeja, sin notificaciones, sin Waybar | Un rojo pasa desapercibido                                  |
| L6  | Nada enseña a usar MachineRoom (skills, enrutado, coste de tokens)                        | El valor del catálogo depende de que el operador lo conozca |
| L7  | Sin tests del frontend ni job de CI (D7 del plan 12.4.0)                                  | Las regresiones visuales solo se ven a mano                 |

## 2. Visión

El panel pasa de «semáforo» a **centro de mando** de la instalación única, con un ciclo
cerrado: **Ver → Entender → Reparar → Comprobar → Aprender**.

- **Ver**: de un vistazo, en la ventana, en la bandeja y en Waybar.
- **Entender**: cada hallazgo explica qué comprueba, por qué importa y su causa probable.
- **Reparar**: acciones seguras de un clic, con vista previa, confirmación y verificación.
- **Comprobar**: después de cada acción se vuelve a ejecutar doctor y queda constancia.
- **Aprender**: consejos contextuales, probador de enrutado de skills y enlaces a la
  pestaña de documentación (paso 4, otro hilo).

## 3. Principios (no negociables)

1. **Sin lógica de diagnóstico propia** (se mantiene D2 del plan 12.4.0). Qué falla, su
   gravedad y su remedio los decide el runtime (`mr doctor`). El panel solo presenta.
2. **Ninguna mutación fuera de `mr`.** El panel no escribe ficheros de la instalación ni de
   los arneses. Toda reparación es un comando `mr` existente de una lista cerrada en Rust
   (§6). Sin plugin `shell`, sin `fs`, sin comandos con argumentos libres desde el frontend.
   Las operaciones de skill sobre un proyecto siguen pasando por `mr run` /
   `run_registered` (contrato de ejecución); el panel no las invoca directamente.
3. **Vista previa antes de tocar nada.** Si el comando admite `--dry-run`, se ejecuta primero
   y se enseña lo que cambiaría. Sin vista previa posible, la confirmación muestra el
   comando exacto.
4. **Una acción a la vez.** Cerrojo global en el backend; ninguna acción en paralelo sobre la
   misma instalación.
5. **Toda acción termina en verificación.** `mr verify` o `mr doctor` tras cada reparación; el
   resultado (no el exit code del comando) decide si salió bien.
6. **Barato por defecto.** Lo frecuente es leer ficheros y `/proc`; doctor completo solo
   cuando algo cambió o lo pide el operador.
7. **Honestidad de estado.** Un dato antiguo se marca como antiguo; un check que no se pudo
   ejecutar es `not_run`, nunca verde.

## 4. Arquitectura propuesta

```
┌──────────────────────────── Frontend (HTML/CSS/JS, ES modules, sin bundler) ───────────────────────────┐
│ router.js  ── #/resumen  #/diagnostico  #/reparar  #/historial  #/aprender  #/docs  #/ajustes         │
│ views/*.js      components/ (led, card, finding, confirm-dialog, toast, palette)      store.js        │
└───────────────▲──────────── invoke() / listen() (solo comandos propios) ───────────────────────────────┘
                │
┌───────────────┴──────────────────────────── Backend Rust (src-tauri) ──────────────────────────────────┐
│ status.rs   (existe)  clasifica informes de doctor en pilotos                                         │
│ probe.rs    planificador: fast / full según eventos, cache en disco, eventos `status://changed`        │
│ watch.rs    inotify: runtime/current, ~/.claude/skills, ~/.grok/skills, config de OpenCode,           │
│             /run/machineroom-pacman-updated (hook de pacman ya existente)                            │
│ actions.rs  catálogo cerrado de acciones `mr` (enum), dry-run, cerrojo, timeout, streaming de salida   │
│ journal.rs  historial JSONL en $XDG_STATE_HOME/machineroom/panel/ (transiciones y acciones)            │
│ advice.rs   consejos: reglas declarativas sobre snapshot + historial (sin diagnóstico nuevo)          │
│ tray.rs     icono de bandeja con el peor piloto; menú: abrir, comprobar, reparar sugerido, salir       │
│ notify.rs   notificación de escritorio al empeorar (verde/azul → ámbar/rojo)                          │
│ cli.rs      `machineroom-panel status --format waybar|json` (lee la cache, no lanza doctor)           │
└───────────────▲────────────────────────────────────────────────────────────────────────────────────────┘
                │ procesos con argv fijo
        $RUNTIME/bin/mr  (doctor · diagnose · repair · verify · install · update · rollback · route)
```

Decisiones de arquitectura:

| #   | Decisión                 | Propuesta                                                                                                                                                          |
| --- | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A1  | Frontend                 | Seguir sin bundler, partido en ES modules nativos. El build sigue siendo solo Cargo y el PKGBUILD no cambia de forma. Un framework no aporta lo bastante aquí.     |
| A2  | Remedios y explicaciones | Viven en **`mr doctor`**: cada check añade `title`, `why`, `fix` (`command`, `dry_run`, `scope`) y `doc` (ruta + ancla). Sirve al panel, a la CLI y a los agentes. |
| A3  | Refresco                 | Por eventos (inotify, hook de pacman, fin de acción) + `doctor --fast` cada 60 s + doctor completo cada 10 min o a demanda. Medir antes y después (§8).            |
| A4  | Cache                    | Último snapshot en `$XDG_CACHE_HOME/machineroom/panel/snapshot.json`: la ventana abre al instante con «comprobado hace N min» y refresca detrás.                   |
| A5  | Instancia única          | `tauri-plugin-single-instance`: relanzar enfoca la ventana existente. Cerrar la ventana deja el panel en la bandeja (configurable).                                |
| A6  | Integración con docs     | El hilo del paso 4 es dueño de la pestaña. Este plan solo fija el contrato de enlace: `#/docs/<ruta>#<ancla>`, usado desde hallazgos, consejos y paleta.           |
| A7  | Seguridad Tauri          | Capacidad con solo los comandos propios; CSP estricta sin `unsafe-inline`; sin acceso a red; nunca como root ni `pkexec`.                                          |

## 5. Vistas y componentes

### 5.1 Resumen (inicio)

- Piloto global grande (el peor de los cuatro) con frase en lenguaje llano:
  «Todo correcto», «OpenCode necesita atención», etc.
- Las cuatro tarjetas actuales (Runtime, Claude Code, Grok Build, OpenCode), cada una con
  su hallazgo principal ya explicado y un botón **«Arreglar»** cuando doctor da `fix`.
- Bloque «Qué hacer ahora»: los 3 consejos de mayor prioridad (§5.5).
- Pie: versión instalada, versión disponible (`mr update --check`), última comprobación y
  si el dato viene de cache.

### 5.2 Diagnóstico

- Todos los checks, no solo los que fallan, agrupados por agente; filtros por gravedad
  (error, aviso, pasa, no aplica) y búsqueda por id o texto.
- Ficha de cada check: título, qué comprueba, por qué importa, `detail` de doctor, comando
  para reproducirlo (copiable), enlace a la documentación y acción de arreglo si la hay.
- **Exportar informe** (Markdown o JSON) para pegar en un issue o pasárselo a un agente,
  con rutas de `$HOME` abreviadas.
- Comparación con la comprobación anterior: «nuevo», «resuelto», «sigue».

### 5.3 Reparar (acciones)

Flujo único para todas las acciones:

```
Elegir acción → Vista previa (--dry-run) → Diálogo de confirmación con el comando exacto
→ Ejecución con salida en vivo y botón Cancelar → Verificación (verify/doctor) → Resultado + historial
```

Las acciones disponibles salen del catálogo cerrado del §6. Las que doctor sugiere para el
estado actual aparecen primero; el resto, en «Mantenimiento».

### 5.4 Historial

- Línea de tiempo de transiciones de piloto («OpenCode: verde → rojo, 19:46») y de acciones
  (comando, duración, resultado de la verificación).
- Marca las actualizaciones de paquetes detectadas por el hook de pacman, para relacionar un
  fallo con «después de actualizar opencode».
- Retención: 90 días o 5 MB, lo que llegue antes.

### 5.5 Aprender y consejos

- **Consejos contextuales** (`advice.rs`): reglas declarativas que solo leen el snapshot y el
  historial. Ejemplos:
  - un agente instalado pero sin usar en 30 días → cómo invocar skills en él;
  - avisos repetidos tras cada actualización de un paquete → activar el timer de doctor;
  - versión disponible más nueva → qué trae (CHANGELOG) y botón de actualizar;
  - catálogo por encima del presupuesto de descripciones → enlace al informe de coste de tokens.
- **Probador de enrutado**: escribir una frase y ver qué skill se activaría y con qué
  puntuación (`mr route "<frase>" --json --top 3`). Enseña a pedir las cosas y detecta
  huecos del `intent-map`.
- **Atajos por agente**: cómo se invoca una skill en Claude Code, Grok Build (`/<name>`) y
  OpenCode; generado desde la documentación, no escrito a mano en el panel.
- **Primera ejecución**: recorrido de 4 pasos (pilotos, reparar, aprender, docs) que se puede
  saltar y repetir.
- El catálogo de skills navegable es de la pestaña Documentación (paso 4); aquí solo se enlaza.

### 5.6 Documentación (paso 4, otro hilo)

Este plan no la diseña. Se integra con:

- enlaces `#/docs/<ruta>#<ancla>` desde fichas de diagnóstico, consejos y paleta;
- búsqueda compartida en la paleta de comandos (§5.8), si la pestaña expone su índice.

### 5.7 Ajustes

Intervalos de comprobación, notificaciones (sí/no y desde qué gravedad), cerrar a la bandeja,
arrancar con la sesión (XDG autostart), tema, ruta del runtime (`MACHINEROOM_RUNTIME`) y nivel
de detalle (llano o técnico, que muestra ids y JSON).

### 5.8 Agilidad transversal

- **Paleta de comandos** (`Ctrl+K`): saltar a vistas, lanzar acciones, buscar checks y docs.
- Atajos: `Ctrl+R` comprobar, `1`–`7` vistas, `Esc` cierra diálogos.
- Accesibilidad: cada piloto con texto además de color, foco visible, `aria-live` para
  cambios, contraste AA en los tres temas.

## 6. Autorreparación: catálogo de acciones

Lista cerrada en `actions.rs` (un `enum`, argv fijo; el frontend solo envía el id):

| Id                 | Comando `mr`                                             | Vista previa     | Confirmación  | Verificación                          |
| ------------------ | -------------------------------------------------------- | ---------------- | ------------- | ------------------------------------- |
| `recheck`          | `mr doctor --harness all --user --json` + `--fast`       | —                | No            | —                                     |
| `diagnose-runtime` | `mr diagnose --runtime $RUNTIME --json`                  | — (solo lectura) | No            | —                                     |
| `repair-runtime`   | `mr repair --runtime $RUNTIME --source <payload> --json` | `--dry-run`      | Sí            | `mr verify`                           |
| `reinstall-agent`  | `mr install --harness <agente> --user --verify --json`   | `--dry-run`      | Sí            | `mr doctor --harness <agente> --user` |
| `update-check`     | `mr update --check --json`                               | —                | No            | —                                     |
| `update-apply`     | `mr update --apply --json`                               | `--dry-run`¹     | Sí            | `mr doctor --fast` + doctor completo  |
| `rollback`         | `mr rollback --runtime $RUNTIME --json`                  | —                | Sí, reforzada | `mr doctor --fast`                    |
| `runtime-sync`     | `mr runtime-sync --latest --json`                        | `--dry-run`      | Sí            | `mr doctor --fast`                    |

¹ Confirmar en F3 si `update --apply` admite `--dry-run`; si no, la confirmación muestra
`mr update --check` como vista previa.

Reglas:

- `mr repair` solo restaura ficheros del runtime (`docs/repair-contract.md` §1); los enlaces y la
  configuración de arnés se arreglan con `reinstall-agent`. Ejemplos de la captura actual:
  `opencode-mcp` («apunta a otro runtime») y `discovery-duplicates` en Grok Build son de
  `reinstall-agent`, a confirmar con el `fix` que emita doctor (A2).
- `uninstall` queda **fuera** del panel: es destructiva y no tiene vuelta atrás en un clic.
- Ninguna acción con `sudo`; si un arreglo necesita root (paquetes), el panel muestra el
  comando para copiarlo, no lo ejecuta.
- El exit code de `mr` y su JSON van al historial; si la verificación no pasa, el resultado es
  «no resuelto», aunque el comando haya terminado bien.

## 7. Integración con Omarchy / Arch

- **Waybar**: módulo `custom/machineroom` que ejecuta
  `machineroom-panel status --format waybar` (lee la cache, no lanza doctor; tarda
  milisegundos) y muestra el piloto; clic abre el panel. Ejemplo de configuración en
  `docs/panel.md`.
- **Notificaciones**: protocolo estándar de escritorio (las muestra mako en Omarchy).
- **Hyprland**: regla de ventana flotante sugerida y atajo de teclado de ejemplo en la doc.
- **Hook de pacman**: el panel vigila `/run/machineroom-pacman-updated` (ya lo escribe
  `packaging/arch/90-machineroom-doctor.hook`) para recomprobar tras actualizar un agente.
- **Timer de doctor**: si `machineroom-doctor.timer` no está activo, consejo para activarlo.
- **Tema**: además de Sistema/Claro/Oscuro, opción «Omarchy» que tome los colores del tema
  activo; la ruta del tema se verifica en una máquina Omarchy antes de implementarlo.

## 8. Rendimiento y coste

Objetivos medibles (se miden en F1 antes de cambiar nada):

| Métrica                                        | Objetivo                     |
| ---------------------------------------------- | ---------------------------- |
| Ventana visible con datos (desde cache)        | < 400 ms                     |
| CPU media en reposo con la ventana cerrada     | < 0,5 % de un núcleo         |
| Llamadas a doctor completo por hora, en reposo | ≤ 6 (hoy: 120)               |
| `status --format waybar`                       | < 20 ms, sin lanzar procesos |
| Memoria residente                              | < 120 MB                     |

## 9. Fases priorizadas

Cada fase es un plan `tasks/` y un PR, con su versión asignada al abrirlo. Orden pensado para
que cada fase sea útil por sí sola.

| Fase | Nombre                  | Contenido                                                                                                                                                               | Depende de                                    |
| ---- | ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| F0   | Cerrar 12.4.0           | Fusionar PR #253 tal cual. Medir L1 (tiempos de doctor, CPU) como línea base.                                                                                           | —                                             |
| F1   | Base ágil               | ES modules y router; cache de snapshot; `probe.rs` + `watch.rs` (refresco por eventos); instancia única; bandeja; paleta y atajos; tests de frontend (§10).             | F0                                            |
| F2   | Diagnóstico que explica | **Runtime**: `title`/`why`/`fix`/`doc` en cada check de doctor (A2), con test de contrato. **Panel**: vista Diagnóstico, comparación con la anterior, exportar informe. | F1                                            |
| F3   | Autorreparación segura  | `actions.rs` con el catálogo del §6, cerrojo, dry-run, diálogo de confirmación, salida en vivo, verificación; `journal.rs` y vista Historial.                           | F2 (necesita `fix`)                           |
| F4   | Siempre a la vista      | Notificaciones al empeorar; `cli.rs` y módulo de Waybar; autostart; integración con el hook de pacman y el timer; docs de Hyprland.                                     | F1 (F3 para «Arreglar» desde la notificación) |
| F5   | Aprender y consejos     | `advice.rs` y bloque «Qué hacer ahora»; probador de `mr route`; atajos por agente; primera ejecución; enlaces a la pestaña Documentación.                               | F2; paso 4 para los enlaces                   |
| F6   | Calidad y distribución  | Job de CI en contenedor Arch para `ui/` (coordinado con el hilo de workflows); auditoría a11y; PKGBUILD de release (no `-git`); tema Omarchy.                           | F1–F5                                         |

Si hay que recortar: **F1 + F2 + F3** dan el salto principal (rápido, explica, repara). F4 y F5
multiplican el uso diario; F6 lo deja listo para distribuir.

## 10. Estrategia de pruebas

- **Rust**: tests unitarios por módulo con fixtures reales de doctor (como `classify.rs` hoy);
  `actions.rs` con un `mr` falso en `PATH` de test que registra argv, para probar que solo
  salen comandos del catálogo y que el cerrojo impide dos a la vez.
- **Contrato con el runtime**: test en `runtime/` que exige `fix`/`doc` en todo check con
  severidad `error` o `warning` (F2), y que cada `doc` apunta a un ancla existente.
- **Frontend**: Playwright sobre `ui/src` servido como estático con un `window.__TAURI__`
  simulado (fixtures de snapshot verde, ámbar, rojo y sin runtime). No necesita WebKitGTK, así
  que puede correr en CI hoy. Capturas de los tres temas.
- **Manual en Omarchy**: lista de comprobación por fase (bandeja, Waybar, notificación,
  reparación real de un enlace roto en una instalación de prueba).

## 11. Decisiones del operador

Aprobadas el 2026-12-20: el operador aceptó todas las recomendaciones (Q1–Q5).

| #   | Pregunta                                                                     | Decisión                                                                 |
| --- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| Q1  | ¿Remedios y explicaciones en `mr doctor` (runtime) o en una tabla del panel? | En doctor (A2): una sola fuente, sirve también a la CLI y a los agentes. |
| Q2  | ¿Se permiten `update-apply` y `rollback` desde el panel?                     | Sí, con confirmación reforzada y verificación.                           |
| Q3  | ¿Notificaciones activadas por defecto?                                       | Sí, solo al empeorar y solo para rojo; ámbar opcional.                   |
| Q4  | ¿Cerrar la ventana la deja en la bandeja?                                    | Sí por defecto, desactivable en Ajustes.                                 |
| Q5  | ¿Seguir sin framework de frontend?                                           | Sí (A1).                                                                 |

## 12. Riesgos

| Riesgo                                                                       | Mitigación                                                                            |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| La bandeja de sistema en Wayland/Hyprland depende de que Waybar tenga `tray` | El módulo de Waybar (F4) no depende de la bandeja; la bandeja es un extra.            |
| inotify pierde eventos o hay demasiados                                      | Agrupar eventos (500 ms) y mantener `doctor --fast` periódico como red de seguridad.  |
| Un arreglo deja la instalación peor                                          | Dry-run, verificación obligatoria y `rollback` a un clic; historial con el JSON.      |
| Ids de doctor cambian y rompen el agrupado                                   | Test de contrato en `runtime/` y agrupado por prefijo documentado en `docs/panel.md`. |
| Solapamiento con la pestaña Documentación                                    | Contrato de enlace A6; este plan no toca la vista de docs.                            |
| Cambios en `.github/workflows` desde dos hilos                               | F6 se coordina con el hilo de CI antes de tocar workflows.                            |

## 13. Fuera de alcance

Desinstalar desde el panel, editar configuración de arneses a mano, ejecutar operaciones de
skill sobre proyectos, acciones con root, telemetría o red, soporte fuera de Linux.
