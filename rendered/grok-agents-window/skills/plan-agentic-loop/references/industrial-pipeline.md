---
description: "Detailed industrial pipeline for plan-agentic-loop: context intake, auto roadmap + spec drafting, living DoD scorecard, professional quality gates, traceable ReAct loop until external DoD. Use when executing or refining the autonomous industrial flow."
connections: [verification, dod-format]
---

# Industrial Pipeline — Detalle

## 1. Context Intake
Ejecuta en orden:
1. Confirma workspace: `pwd && git rev-parse --show-toplevel`.
2. Descubre tipo: busca package.json, pyproject.toml, Cargo.toml, go.mod, Dockerfile, etc.
3. Lee (primeras 80 líneas): README.md, AGENTS.md, CONTRIBUTING.md, dod.md si existe.
4. Captura del usuario: objetivo, restricciones, plazo si se da.
5. Escribe `.agent-loop/context.md` con objetivo, tipo, stack, estado git, gaps, UNKNOWN.
6. Inicializa `.agent-loop/dod-scorecard.md` (plantilla abajo). Marca criterios según evidencia inicial.
7. Si no existe `dod.md` o es incompleto, genera uno profesional en la raíz del repo (ver plantilla). Protege el archivo.

Si UNKNOWN crítico: máximo 3 preguntas. Luego continúa autónomo.

## 2. Auto Plan-Roadmap + Spec Drafting
Genera en `.agent-loop/specs/`:

### roadmap.md
```markdown
# Construction Roadmap

## Objetivo
[del context]

## Fases / Milestones
| Milestone | Entregable | Metodología | Criterio DoD | Verificación |
|-----------|------------|-------------|--------------|--------------|
| M1 Spec | brief + spec + design + tasks | SDD + ISO 25010 | Documentation, Acceptance | scorecard Partial→Met |
| M2 Quality | tests + linters + CI base | Sonar Quality Gate, DORA | Testing, Quality Gates | exit 0 + umbrales |
| M3 Implementation | features por tasks | TDD + incremental | Code Completeness | tasks closed |
| M4 Hardening | debt + security | SQALE/TDR, CISQ | Quality Gates, Tech debt | TDR ≤10%, 0 high CVE |
| M5 Done | all checks green | DoD catalog | All | scorecard ≥80% Met, 0 P0 |

## Stack recomendado
Justificación o "NO VERIFICADO".

## Mapeo a estándares
- Maintainability → SQALE/Sonar TDR, complexity ≤15–20, duplication ≤3%
- Reliability → tests, CI green, DORA
- Security → SAST, 0 high/critical CVEs
```

### Artefactos SDD (modo industrial)
- brief.md, research.md (o NO VERIFICADO), spec.md, design.md, tasks.md, decisions.md (append-only).
- Contrasta cada criterio contra el catálogo DoD.
- Actualiza scorecard con gaps de las specs.

## 3. Scorecard vivo (adherencia)
`.agent-loop/dod-scorecard.md`:

```markdown
# DoD Scorecard

| Criterio | Estado | Evidencia | Prioridad |
|----------|--------|-----------|-----------|
| Unit tests pass | Missing | — | P0 |
| Coverage ≥70% | Partial | 45% | P0 |
| Linter clean | Met | exit 0 | — |
| ... | ... | ... | ... |

## Resumen
- Met: X / Total
- P0 abiertos: N
- Última actualización: iteration N
```

Actualiza después de cada verificación significativa. Handoff a → project-status solo si ≥80% Met y 0 P0.

## 4. Quality gates profesionales
En cada verify relevante ejecuta (adapta al stack) y registra en receipt + scorecard:

- Coverage ≥70% (preferido ≥80%)
- Complejidad cognitiva/ciclomática ≤15–20 en paths críticos
- Duplicación ≤3%
- TDR estimado ≤10%
- 0 CVEs high/critical
- Linter + typecheck exit 0

Prefiere scripts de project-definition-of-done. Si no existen, marca Missing y continúa.

## 5. ReAct Implementation Loop + Trazabilidad
Al inicio de cada iteración relee solo:
- Scorecard (gaps abiertos)
- Tasks pendientes (ID + hecho comprobable)
- Último receipt
- dod.md

Cada cambio debe declarar:
- Task ID o criterio DoD que avanza
- Diff summary
- Resultado de quality gates afectados

Receipt obligatorio en `.agent-loop/receipts/iteration-N.md`:
```markdown
# Iteration N
- Advanced: task-X / DoD "Coverage ≥70%"
- Changes: ...
- Checks: tests exit 0, coverage 72%, linter exit 0, TDR 8%
- Reason: continue / stop
- Timestamp: ...
```

Cambios sin mapeo → rechazo.

## 6. Contexto durable
- Artefactos en `.agent-loop/`.
- No recargues research.md completo salvo necesidad.
- Re-anclaje periódico vía scorecard + tasks.

## 7. Checkpoints de milestone
Tras completar un milestone del roadmap:
1. Relee scorecard completo, tasks pendientes y último receipt.
2. Declara explícitamente: "Milestone Mx cerrado / desviación detectada".
3. Si hay desviación (cambio sin mapeo a task o DoD gap), trátalo como fallo y corrige en la siguiente iteración antes de avanzar.
4. Actualiza scorecard con el estado post-milestone.

## 8. Generación automática de dod.md
Si falta o es débil, escribe en la raíz:

```markdown
# Definition of Done

## Tests
- command: [test runner del stack]
  expect: exit 0

## Linters
- command: [linter]
  expect: exit 0

## Metrics
- command: [coverage command]
  metric: coverage
  threshold: >= 70

## Quality Gates
- command: [complexity / duplication / audit según disponibilidad]
  expect: exit 0 or within thresholds

## Explicit criteria
- command: test -f README.md
  expect: exit 0
```

Adapta comandos al stack detectado. Protege el archivo (anti-reward-hacking).

## 9. Reglas de profesionalización
En cada Act:
- Funciones pequeñas y nombres claros.
- Sin dead code, TODO/FIXME en paths críticos.
- Documenta APIs públicas.
- ADR corto para decisiones no obvias.
- Tests antes o junto al cambio en features nuevas.
- Reduce complejidad y duplicación antes de cerrar la iteración.

## Anti-patrones a evitar
- Auto-declarar done.
- Modificar tests/dod.md/scorecard para forzar paso.
- Specs sin criterios verificables.
- Cambios sin trazabilidad a task o DoD gap.
- Ignorar umbrales profesionales.
- Avanzar de milestone con desviación no corregida.
