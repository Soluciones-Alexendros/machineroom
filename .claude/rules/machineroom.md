# Contrato de ejecución de machineroom

Idioma: habla en español con el operador; ids de skill, rutas, comandos, nombres de fase y campos de contrato en inglés.
Routing, fases y selección de skill y roles por tarea: `AGENTS.md` del repositorio.
Estándar de skills (frontmatter, cuerpo, presupuesto): `docs/STANDARD.md` del canon de flota.

## Mutación de producto

- Toda mutación pasa por `tools/execution` y `run_registered(operation_id, params)`. No invoques scripts mutadores de skill sueltos ni `run_operation(..., argv=..., effect=...)` (rechazado por diseño).
- `allowed-tools` del frontmatter de una skill no autoriza nada en Cursor: la autorización vive en `tools/execution`.
- Respeta `write_scope` del task packet: no amplíes permisos, no toques rutas fuera del scope y no ejecutes dos tareas en paralelo sobre el mismo artefacto.

## Evidencia y puertas

- No afirmes PASS si la evidencia es `skip`, dependencia ausente o `not_run`. Usa `blocked`, `not_applicable` o `not_run` con motivo explícito.
- Cada `complete_task` exige evidencia ligada por digest (SHA-256), `run_id` y fase/skill/target; la evidencia stale se rechaza.
- Un PASS solo es válido si el comando del repo lo confirma en esta sesión. "Debería funcionar" no es evidencia.

## Excepciones

- Lecturas de solo lectura (leer ficheros, `git status`, tests) no requieren `run_registered`; las mutaciones sí.
- Si el operador pide explícitamente saltarse una puerta, dilo en la respuesta y deja constancia del motivo; no lo hagas en silencio.
