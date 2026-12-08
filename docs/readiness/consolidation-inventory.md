# Inventario de consolidación — worktrees de readiness (Oleada 2b)

> Estado 2026-12-08. `origin/main` = `323e509` (tag `v10.1.5`). Este documento clasifica los 19 worktrees auxiliares `machineroom-readiness-*` y el worktree principal, con evidencia del historial de PRs. **No se ha borrado ni fusionado nada**: la ejecución requiere confirmación del operador (regla: borrar ramas con trabajo exige aprobación).

## Backup (sin pérdida)

- Bundle completo de refs: `/tmp/opencode/wave2b-backups/machineroom-all-refs-*.bundle` (~3.6 MB, `git bundle --all`).
- Parches de worktrees sucios: `machineroom-readiness-{f1,f32,f4-roadmap}.{unstaged,staged}.patch` en el mismo directorio.

## Clave de clasificación

- **MERGED**: el PR de la rama está fusionado en `main` (vía squash); el contenido ya está integrado. El worktree es un resto.
- **SUPERSEDED**: el PR se **cerró sin merge**, y el barrido `residual-ship` (#128, MERGED) integró las olas residuales. Verificar diff por fichero antes de eliminar.
- **DIRTY**: tiene cambios sin commitear (backup de parches ya guardado).
- **DETACHED**: HEAD sin rama.

## Worktrees auxiliares (19)

| Worktree                      | Rama / HEAD                        | PR   | Estado     | Dirty      |
| ----------------------------- | ---------------------------------- | ---- | ---------- | ---------- |
| readiness-f0                  | detached `b3b8d90`                 | #103 | MERGED     | no         |
| readiness-f1                  | detached `4eb99c5`                 | #104 | MERGED     | **sí (1)** |
| readiness-f32                 | plan/readiness-f3-ilutex           | #110 | MERGED     | **sí (1)** |
| readiness-f33                 | plan/readiness-f3-afiladocs        | #112 | MERGED     | no         |
| readiness-f34                 | plan/readiness-f3-synthesis        | #113 | MERGED     | no         |
| readiness-f4                  | plan/readiness-f4-findings         | #111 | MERGED     | no         |
| readiness-f5-fleet            | plan/readiness-f5-fleet-classify   | #114 | MERGED     | no         |
| readiness-f5-workflow         | plan/readiness-f5-workflow         | #116 | MERGED     | no         |
| readiness-f6-blocking         | plan/readiness-f6-blocking         | #118 | MERGED     | no         |
| readiness-f6-ops              | plan/readiness-f6-ops              | #117 | MERGED     | no         |
| readiness-residual-ship       | plan/readiness-residual-ship       | #128 | MERGED     | no         |
| readiness-debt-burndown       | plan/readiness-debt-burndown       | #121 | SUPERSEDED | no         |
| readiness-f5-fleet-waves      | plan/readiness-f5-fleet-waves      | #120 | SUPERSEDED | no         |
| readiness-f5-migrate-callers  | plan/readiness-f5-migrate-callers  | #125 | SUPERSEDED | no         |
| readiness-f6-fail-on-blocking | plan/readiness-f6-fail-on-blocking | #122 | SUPERSEDED | no         |
| readiness-f6-release-install  | plan/readiness-f6-release-install  | #123 | SUPERSEDED | no         |
| readiness-f6-weekly-cron      | plan/readiness-f6-weekly-cron      | #124 | SUPERSEDED | no         |
| readiness-roadmap-hygiene     | plan/readiness-roadmap-hygiene     | #119 | SUPERSEDED | no         |
| readiness-f4-roadmap          | plan/readiness-residual-unify      | #126 | SUPERSEDED | **sí (1)** |

## Worktree principal

`/home/alexendros/Work/machineroom` está en `fix/audit-web-ci-dictamen-sandbox` (1 commit sobre `origin/main`, `AGENTS.md` modificado; PR #138 MERGED, #137 CLOSED). **Es el workspace activo**: no se toca sin coordinar; su contenido ya está en `main`.

## Ejecución recomendada (round 2, tras confirmación)

1. **Worktrees limpios + PR MERGED/SUPERSEDED** (16, excluye los 2 sucios f1/f32 y el f4-roadmap sucio): `git worktree remove <dir>` (preserva la rama; reversible con `git worktree add`).
2. **Worktrees sucios** (f1, f32, f4-roadmap): revisar los parches de backup; commitear/stashear o descartar con autorización; luego `git worktree remove`.
3. **Ramas locales**: `git branch -d` fallará para squash-merged; usar `-D` **solo con confirmación explícita**. Las ramas remotas `plan/readiness-*` se pueden borrar tras confirmar.
4. **Worktree principal**: reconciliar `AGENTS.md`, volver a `main` y retirar `fix/audit-web-ci-dictamen-sandbox`.

## Gate de salida

- `git worktree list` ≤ 2 (principal + ninguno auxiliar).
- 0 ramas `plan/readiness-*` sin justificar.
- Sin pérdida de trabajo: bundle y parches conservados.
