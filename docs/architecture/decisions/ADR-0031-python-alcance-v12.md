---
version: "1.0.0"
date: "2026-12-12"
status: "Accepted"
adr_id: "ADR-0031"
priority: "P2"
---

# ADR-0031: Alcance de Python en v12 (hooks de grok-build y herramientas de desarrollo)

**Fecha:** 2026-12-12
**Estado:** Accepted
**Prioridad:** P2

### Propósito de este documento

- **Objetivos:** Dejar escrito dónde se usa Python en 12.0.0. La reauditoría (N12)
  encontró que el README afirmaba «no necesita Python/`uv`» cuando los hooks de
  grok-build usan `python3`.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Revisar cuando un hook pase a nativo.

## Contexto

El producto instalado (`mr`, `mr-mcp`, runtime y paquetes de arnés) no ejecuta
Python para instalar, verificar, reparar, actualizar, planificar ni enrutar. Desde
12.0.0, `mr route` vuelve a ser nativo. Python sigue presente en tres sitios:

1. **Hooks de grok-build** (`.cursor/hooks/{session_start,route_context,shell_gate}.py`):
   el cliente los ejecuta con `python3` cuando el arnés se instala con
   `--components full`, que es el valor por defecto. `route_context.py` solo
   encapsula `mr route --context`.
2. **Herramientas de desarrollo del checkout** (`tools/`): validadores, gates,
   `skill-index/generate.py`, `workspace-router` y el canary de Arch. No se
   distribuyen como entrada del producto.
3. **Construcción de la release**: `release.yml` genera y comprueba
   `machineroom.lock` con `tools/harness/bootstrap.py`.

## Decisión

1. `python3` es requisito **solo** de grok-build con `--components full`.
   `--components skills`, Codex y OpenCode no lo necesitan. `docs/install.md` y el
   README lo dicen así.
2. `tools/` es código de desarrollo y CI. Ningún comando del producto delega en él,
   y el gate `legacy_entry_points_stay_retired` impide que vuelvan los entry points
   Python retirados.
3. El lock de la release se sigue generando con Python en CI, donde el runner ya
   tiene Python. Se comprueba en el mismo job (`verify_release_lock`) y, al
   instalar, con el verificador nativo de `mr` (`payload_inventory`, atado al
   archivo autenticado). Pasar su generación a `mr` es deuda registrada y no un
   requisito de 12.0.0.
4. Portar los hooks a subcomandos nativos queda como mejora: el contrato del
   cliente ya está en `doctor/cursor.rs`, pero cada hook tiene su propio protocolo
   de stdin/stdout.

## Consecuencias

- Positivas: la documentación describe los requisitos reales, y quien instale
  solo skills sigue sin Python.
- Trade-offs: grok-build `full` depende de un intérprete del sistema. Un host sin
  `python3` instala bien, pero sus hooks fallan al ejecutarse; `mr doctor` lo
  muestra en el nivel B.

## Prioridad

**P2**: corrige una afirmación falsa y acota la deuda sin bloquear la release.

## Checklist de implementación

- [x] README y `runtime/src/harness/mod.rs` corregidos.
- [x] `docs/install.md` lista `python3` como requisito condicional.
- [x] `mr route` nativo restaurado; `route_context.py` es solo un adaptador.
- [ ] Hooks nativos (`mr hook <nombre>`) cuando el protocolo de cada hook esté
      cubierto por tests de contrato.
- [ ] Lock de release generado por `mr` en lugar de `tools/harness/bootstrap.py`.

## Alternativas

- **Portar ya los tres hooks**: descartado para 12.0.0 por tamaño. Cada hook
  necesita tests de contrato con el cliente real (niveles B/C), y ese carril no es
  determinista (N17).
- **Mantener la afirmación «sin Python»**: descartado, es falsa.

## Relacionados

- [ADR-0029](./ADR-0029-orquestador-python-herramienta-desarrollo.md): el orquestador Python pasa a herramienta de desarrollo.
- [ADR-0030](./ADR-0030-canal-distribucion-github-releases.md): canal único de distribución.
- `docs/release/reauditoria-2026-12-11.md` (N12, N16).
