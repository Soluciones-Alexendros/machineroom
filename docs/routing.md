# Routing Avanzado — Determinista + LLM

## Objetivo

Fluidez en invocación automatizada por agentes de código sin depender solo del LLM.

## Componentes

1. `skill-index.json` — índice machine-readable con keywords, triggers, routes
2. `tools/skill-router/intent-map.yaml` — patrones ES/EN
3. `tools/skill-router/route.py` — scoring TF + trigger boost (0 dependencias)
4. `mr install --harness <arnés>` — materializa el catálogo como paquetes verificados; el agente lee `SKILL.md` desde el paquete instalado

## Flujo

```
User Prompt
  → route.py (determinista, <50ms)
    → top 3 skills con score
  → AGENTS.md rule: MUST use skill tool if score > threshold
  → skill tool loads SKILL.md
  → agent follows SKILL.md
```

En un plan de implementación, la cadena es planificación → `role-*` →
`plan-testing` → `project-status`. El router de fase solo ofrece un fallback:
antes de cada tarea o acción independiente se vuelve a evaluar la superficie y se
invocan todos los roles aplicables, aunque la acción anterior usara otro rol. El
trabajo mixto backend/frontend/Linux requiere contratos y handoffs explícitos; el
diseño visual se delega a la skill externa Impeccable.

## Ejemplo

Prompt: "audita y publica este repo"

- route.py:
  9.5 project-status -> skills/project-status/SKILL.md
  4.2 role-linux -> skills/role-linux/SKILL.md
- El agente (Grok Build, Codex u OpenCode) ejecuta project-status en su etapa de observación y,
  tras higienizar, cierra y publica en su propia etapa de cierre

## Añadir triggers

Edita `intent-map.yaml` y `metadata.keywords` en SKILL.md, luego rebuild:

```bash
python tools/skill-index/generate.py --sync-docs
```

## Validación

```bash
python tools/skill-router/route.py --interactive
prompt> por donde empiezo con este repo
8.90 project-status -> skills/project-status/SKILL.md
```

## Vendor-neutral

Este router no usa APIs externas, funciona offline y sin dependencias de un único vendor.
