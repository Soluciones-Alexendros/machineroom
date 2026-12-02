---
description: "Métricas prácticas de deuda técnica medibles en un repositorio. Usar al evaluar Quality Gates y gaps de deuda en la auditoría DoD."
connections: [dod-criteria, output-template]
---

# Métricas de Deuda Técnica

Usa estas métricas para cuantificar deuda técnica durante la auditoría. Prioriza las que se pueden obtener con herramientas locales o comandos rápidos. Registra valor, umbral orientativo y evidencia.

## Capas de deuda

| Capa | Qué cubre | Métricas clave |
|------|-----------|----------------|
| Código | Smells, complejidad, duplicación | Complejidad, duplicación %, TODOs, TDR estimado |
| Tests | Cobertura y calidad de tests | Coverage %, tests flaky, ratio tests/código |
| Dependencias | Obsolescencia y riesgo | Paquetes outdated, CVEs, soporte EOL |
| Arquitectura | Acoplamiento y estructura | Ciclos de dependencia, hot files, churn |
| Entrega | Interés pagado por la deuda | Lead time, change failure rate (si hay datos) |

## Scripts incluidos

Ejecuta preferentemente los scripts del skill para resultados consistentes:

| Script | Propósito | Salida |
|--------|-----------|--------|
| `scripts/scan-tech-debt.py` | Detección de lenguaje + checks múltiples | JSON |
| `scripts/complexity-and-dup.sh` | Complejidad y duplicación | Texto |
| `scripts/estimate-tdr.py` | TDR aproximado + rating Sonar-style | Texto |
| `scripts/dep-health.sh` | Dependencias outdated y audit | Texto |

Ejemplo rápido:
```bash
python3 scripts/scan-tech-debt.py .
python3 scripts/estimate-tdr.py .
bash scripts/dep-health.sh .
```

## Métricas medibles localmente

### 1. Complejidad ciclomática / cognitiva
- **Qué mide**: Caminos independientes o carga cognitiva por función.
- **Umbral orientativo**: >10 medio, >15-20 alto (Sonar default cognitive >15).
- **Cómo**:
  - Python: `radon cc -a -s .` o `radon cc --min C .`
  - JS/TS: `npx complexity-report` o ESLint `complexity`
  - General: contar funciones largas (`wc -l` + grep)

### 2. Densidad de duplicación
- **Qué mide**: % de líneas duplicadas.
- **Umbral**: ≤3% (Sonar Quality Gate new code).
- **Cómo**: `npx jscpd . --threshold 3` o herramientas equivalentes.

### 3. Cobertura de tests
- **Qué mide**: % de código ejecutado por tests.
- **Umbral**: ≥80% en código nuevo; ≥70% global razonable.
- **Cómo**: `pytest --cov`, `npm run test:coverage`, `cargo tarpaulin`, etc.

### 4. Ratio de deuda técnica estimado (TDR simplificado)
- **Fórmula**: (esfuerzo remediación estimado / esfuerzo desarrollo) × 100
- **Aproximación local**:
  - Contar issues de linter (ruff, eslint, clippy) × tiempo medio de fix (ej. 5-15 min)
  - Desarrollo ≈ líneas de código × 30 min (convención Sonar) o LOC / 50 líneas/hora
- **Ratings Sonar**: A ≤5%, B <10%, C <20%, D <50%, E ≥50%
- **Cómo**: ejecutar linter y estimar.

### 5. Marcadores de deuda explícita
- **Qué mide**: TODOs, FIXMEs, HACKs, XXX.
- **Cómo**: `rg -i "TODO|FIXME|HACK|XXX" --type-add 'src:*.{py,js,ts,go,rs,java}' -t src`
- **Umbral**: alto número en paths críticos = deuda consciente no resuelta.

### 6. Churn / Hot files
- **Qué mide**: Archivos que cambian frecuentemente (posible deuda o zona frágil).
- **Cómo**: `git log --pretty=format: --name-only | sort | uniq -c | sort -nr | head -20`
- **Interpretación**: alto churn + alta complejidad = prioridad de refactor.

### 7. Dependencias outdated / riesgo
- **Qué mide**: Paquetes desactualizados o con vulnerabilidades.
- **Cómo**:
  - Node: `npm outdated`, `npm audit`
  - Python: `pip list --outdated`, `pip-audit` o safety
  - Rust: `cargo outdated`, `cargo audit`
  - Go: `go list -m -u all`
- **Umbral**: presencia de CVEs high/critical o dependencias major versions atrás.

### 8. Calidad de lint / static analysis
- **Qué mide**: Número y severidad de issues.
- **Cómo**: ejecutar el linter configurado y contar errores vs warnings.
- **Umbral**: 0 errores; warnings bajo control.

## Cómo integrar en el reporte DoD

En la tabla de criterios (categoría Quality Gates y Testing):

| Criterio | Status | Evidencia | Gap |
|----------|--------|----------|-----|
| Complejidad controlada | Partial | 12 funciones >15 (radon) | Refactor top 5 |
| Duplicación ≤3% | Missing | jscpd no ejecutado / 8% | Añadir check |
| TDR estimado | Partial | ~12% (estimado) | Reducir smells |
| Dependencias al día | Missing | 23 outdated, 2 high CVEs | Actualizar + audit CI |

## Priorización de deuda

1. **P0**: CVEs high/critical, tests fallando, complejidad extrema en paths críticos.
2. **P1**: Alta duplicación, bajo coverage en módulos clave, muchos TODOs en producción.
3. **P2**: Warnings de lint, churn alto en código estable, dependencias minor outdated.

## Herramientas recomendadas por lenguaje

| Lenguaje | Complejidad | Duplicación | Coverage | Audit |
|----------|-------------|-------------|----------|-------|
| Python | radon | jscpd | pytest-cov | pip-audit / bandit |
| JS/TS | ESLint complexity | jscpd | jest/vitest --coverage | npm audit |
| Rust | clippy | (manual) | tarpaulin | cargo audit |
| Go | gocyclo | (manual) | go test -cover | govulncheck |
| Java | (Sonar / PMD) | (Sonar) | JaCoCo | OWASP Dependency-Check |

Adapta según las herramientas disponibles en el entorno. Si no hay herramienta, documenta la ausencia y recomienda añadirla al CI.