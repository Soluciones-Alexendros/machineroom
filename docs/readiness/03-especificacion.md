# 03. Especificación técnica del motor

## 1. Arquitectura y propiedad

```text
Repositorio + commit + configuración de producto
  -> discovery (scan_repo.py)
  -> policy resolver (canon P0/P1/P2 + perfiles técnicos)
  -> execution (adaptadores registrados, aislados)
  -> evidence (JSON/SARIF/JUnit/SBOM + hashes)
  -> evaluation (motor determinista)
  -> planning (DAG de actuaciones; IA opcional)
  -> report (Markdown/JSON, CI, propuestas de issues)
```

Ubicación propuesta, sujeta a ADR tras inspección de la arquitectura:

```text
config/readiness/{criteria.yaml,fleet.yaml,profiles/,schemas/}
tools/readiness/{discovery/,adapters/,evidence/,evaluation/,planning/,reporting/,tests/}
.github/workflows/reusable-readiness.yml
skills/project-status/                  # discovery y auditoría
skills/project-definition-of-done/      # interpretación del resultado
skills/plan-agentic-loop/                # ejecución autorizada de remediación
```

Reutilizar `tools/validate` y registro existente. Las skills siguen siendo interfaz de agentes; no contienen una segunda implementación del motor. El catálogo Markdown se genera desde YAML. No romper `machineroom plan`, `run`, `doctor` ni `status`. Definir ADR para layout, CLI, políticas y compatibilidad.

## 2. Contratos propuestos

### Configuración del consumidor (ejemplo Ilutex)

```yaml
schema_version: 1
product:
  name: ilutex
  type: desktop-application
readiness:
  profile: P1
  criticality: high
stacks: [rust, tauri, node]
validation_profiles: [common, rust, desktop, linux-arch, release]
distribution:
  targets: [arch]
  channels: [github-releases, aur, npm]
quality:
  coverage:
    metric: line
    minimum: 70
    critical: 80
```

Añadir Debian/Ubuntu cuando el soporte se acuerde y exista un plan de prueba. Declarar arquitecturas, funciones críticas, módulos, paquetes, canales y journeys en F0; las inferencias automáticas se presentan como borrador, no reemplazan la declaración del mantenedor.

### Catálogo de criterios (ejemplo, IDs propios)

```yaml
schema_version: 1
criteria:
  - id: TEST-UNIT-001
    title: Pruebas unitarias superadas
    domain: testing
    applies_to: [rust, node, python, java]
    required_for: [P1, P2]
    weight: 3
    blocking: true
    evidence_types: [test-result]
    evaluator: all_required_test_suites_pass
    freshness_hours: null
    references: [CANON-TEST]
  - id: DIST-ARCH-001
    title: Instalación real del paquete Arch
    domain: distribution
    applies_to: [linux-arch]
    required_for: [P1, P2]
    weight: 5
    blocking: true
    evidence_types: [installation-test]
    evaluator: all_declared_targets_pass
    freshness_hours: null
    references: [ARCH-CHROOT]
```

`freshness_hours: null` significa ligada al commit/artefacto, no evidencia eterna. Vulnerabilidades y settings tienen TTL explícito (propuesta 24 h para release y 7 días para auditoría ordinaria, revisable). Validar JSON Schema y consistencia semántica: ID único, peso positivo, evaluador permitido, perfil conocido, no ciclos, referencia existente, mínimos y máximos coherentes. Rechazar claves desconocidas. La selección de perfiles usa unión de criterios; no duplicar pesos por perfiles solapados. P1 hereda P0; P2 hereda P1, sujeto a contraste con ADR vigente.

### Resultado normalizado

```json
{
  "schema_version": 1,
  "repository": "Soluciones-Alexendros/ilutex",
  "commit_sha": "<commit completo>",
  "policy_digest": "sha256:<digest>",
  "criterion_id": "TEST-UNIT-001",
  "status": "UNKNOWN",
  "tool": { "name": "cargo-nextest", "version": null },
  "observed_at": null,
  "artifact_digest": null,
  "evidence": [],
  "reason": "Prueba aún no ejecutada"
}
```

Añadir a evidencia real: ID run, entorno OS/arch, tool version, configuración y comando registrado, exit code, duración, log redactado, ruta y digest del artefacto, provenance, scope, timestamp UTC, expiración y relación con criterios. SARIF para findings de código, JUnit para pruebas, CycloneDX/SPDX para inventario; ninguno sustituye el formato normalizado. El adaptador debe interpretar códigos de salida según herramienta y distinguir hallazgo de error operativo.

### Estados y agregación

- PASS: evidencia íntegra, vigente, aplicable y positiva.
- FAIL: incumplimiento demostrado.
- UNKNOWN: evidencia ausente, insuficiente, caducada o no ejecutada.
- ERROR: fallo de herramienta, formato, permisos, timeout o runner.
- N/A: no aplicable con regla comprobada y justificación; no permitir que el agente lo decida arbitrariamente.

Agregación por criterio con múltiples pruebas requeridas: FAIL si al menos una demuestra incumplimiento; si no, ERROR ante fallo de ejecución, UNKNOWN si falta evidencia; PASS solo si todas pasan. Conservar causas adicionales aunque haya un estado agregado. Evidencias manuales firmadas o aprobadas por mantenedor con fecha, alcance y expiración cuando proceda.

## 3. Modelo matemático

A = conjunto de criterios obligatorios aplicables (excluye N/A justificado y objetivos de excelencia). Para cada i, peso positivo w_i. D = suma de pesos sobre A.

- Preparación R = 100 × suma(w_i para PASS) / D.
- Cobertura E = 100 × suma(w_i para PASS o FAIL) / D.
- Bloqueos B = número de criterios blocking cuyo estado no es PASS.
- Pendientes M = número de criterios obligatorios cuyo estado no es PASS.

Si D=0: evaluación inválida, no 100%. Los pesos reflejan impacto acordado, no normas oficiales. No comparar puntuaciones de perfiles o versiones diferentes sin indicar el denominador. Informar por dominio y global; objetivos opcionales aparte. Ejemplo: 65 PASS, 15 FAIL, 20 UNKNOWN de 100 pesos iguales -> R=65%, E=80%, M=35; NO-GO incluso si B=0.

**DoD completo / release GO:** M=0 y B=0, evidencias del mismo commit y artefacto, sin veto vigente. Excepciones de release requieren autorización y motivo, alcance, responsable y caducidad; se etiquetan `GO_WITH_EXCEPTION` y nunca como DoD completo. Separar CI de release: PR puede aprobar si no introduce regresiones y cumple controles obligatorios de PR; deuda preexistente queda en roadmap. Seguridad crítica confirmada y controles bloqueantes no admiten excepción automática.

## 4. Hallazgos y roadmap

Un hallazgo debe incluir `finding_id`, criterio, severity, estado, ubicación, herramienta, evidencia, fingerprint, causa probable, propuesta, acceptance_test, dependencias, esfuerzo ordinal, confianza, propietario y enlace al issue si existe. Separar findings demostrados de hipótesis de IA; UNKNOWN genera tarea de obtener evidencia, no diagnóstico de defecto.

Deduplicar por criterio/causa/ubicación normalizada y alias de vulnerabilidad; conservar todas las fuentes. No fusionar CVEs diferentes por paquete solamente. Prioridades R0 bloqueante; R1 obligatorio no bloqueante; R2 calidad/deuda; R3 excelencia. Dentro de prioridad, orden topológico del DAG; desempatar por impacto (1–5), exposición (1–5), esfuerzo (1–5) con índice propuesto impacto×exposición/esfuerzo y después ID estable. Priorizar dependencias necesarias incluso si tienen menor categoría; detectar ciclos como ERROR de planificación. Estimaciones IA son orientativas.

Issue propuesto: título, objetivo, evidencia SHA, archivos, solución, test de aceptación, riesgos, dependencias, criterio DoD, fingerprint. Crear/actualizar solo con autorización; buscar fingerprint previo; no cerrar issue hasta revalidación.

## 5. CLI e integración CI

Interfaces nuevas, aún no implementadas:

```bash
machineroom audit --repo ./ilutex --out /tmp/ilutex-readiness
machineroom readiness --repo ./ilutex --evidence /tmp/ilutex-readiness
machineroom roadmap --repo ./ilutex --format markdown
machineroom audit --fleet --out /tmp/fleet-readiness
machineroom verify-release --repo ./zedazo --artifact ./dist/product.AppImage
```

Diseñar argparse/subcomando compatible con CLI actual; `--dry-run`, `--offline`, `--profile`, `--timeout`, `--json` y `--out`. Contrato sugerido de códigos: 0 cumplimiento/ejecución satisfactoria según subcomando; 1 incumplimiento; 2 uso/configuración inválida; 3 error operativo/evidencia no verificable. Contrastar código 3 actual del router antes de integrar, documentar por comando y evitar cambios incompatibles. Informes `inventory.json`, `evidence.json`, `findings.json`, `readiness.json`, `report.md`, `roadmap.md`, `manifest.json` y evidencias brutas redactadas. Escrituras atómicas fuera del checkout por defecto.

Workflow reutilizable `workflow_call` con SHA completo real, inputs perfil y alcance, permisos `contents: read` por defecto. Elevar `security-events: write` solo en job SARIF autorizado y compatible con plan; fallback artifact. No usar secretos en PR no confiable ni ejecutar código no confiable con `pull_request_target`. `ci-gate` con `always()` y verificación de jobs esperados; fallo/cancelación/skip inesperado/ausencia/error de parseo = fallo. Validar `needs` no vacío y lista requerida no vacía, skips permitidos definidos por perfil, no por el agente. Probar callers y protección de ramas antes de migrar.

## 6. Seguridad y reproducibilidad

- Sandbox desechable sin privilegios, sin acceso a host, Docker socket, tokens, HOME ni claves; limitar CPU, RAM, duración, red, tamaño de salida y paths. VM para paquetes/GUI. Revisar scripts del repo antes de ejecutar; no ejecutar hooks de instalación desconocidos con credenciales.
- Herramientas registradas mediante argv fijo y parámetros tipados; sin concatenación shell de entrada no confiable. Validar paths y symlinks, sin escape del workspace.
- No ejecutar contenidos de README, issues o salida de herramientas como instrucciones del agente; tratar como datos no confiables.
- Fijar toolchain, lockfiles, imagen y SHA; registrar timestamp de bases CVE. Retención propuesta 30 días CI y 180 días release, ajustar por privacidad y coste; nunca guardar secretos ni documentos reales.
- Firmas/procedencia: verificar contra identidad y digest esperados; verificar release real, no solo el binario reconstruido. SBOM no demuestra ausencia de vulnerabilidades.
- Separar agente planificador sin permisos de escritura del executor autorizado. Revisiones humanas en criptografía, licencias, UX y excepciones de seguridad.
