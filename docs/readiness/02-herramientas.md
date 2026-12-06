# 02. Selección de herramientas y estrategia de integración

## Criterios de selección

Orden de preferencia: reutilización del stack actual, ejecución local/CI, salida estructurada, cobertura de riesgo no redundante, mantenimiento upstream, licencia compatible, coste operativo y soporte Linux. No se ha realizado benchmark de rendimiento ni evaluación contractual de licencias de todas las ediciones; F0 debe fijar versiones, licencias y disponibilidad por arquitectura. No instalar todas las herramientas en todos los repositorios.

## Núcleo transversal

| Herramienta                                                                                     | Activación                                                | Evidencia / decisión                                                           |
| ----------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------ |
| [OpenSSF Scorecard](https://scorecard.dev/)                                                     | Repositorios GitHub, auditoría periódica                  | JSON por check; puntuación auxiliar, nunca DoD global                          |
| [OSPS Baseline](https://baseline.openssf.org/versions/2026-08-28.html)                          | Open source, nivel elegido expresamente                   | Catálogo de controles; pruebas automáticas y manuales; no es escáner           |
| [Semgrep](https://semgrep.dev/docs/)                                                            | Lenguajes/reglas soportados                               | JSON/SARIF, reglas fijadas; no duplicar CodeQL sin cobertura diferencial       |
| [Trivy](https://trivy.dev/)                                                                     | Dependencias, imágenes e IaC según alcance                | JSON/SARIF, CVE y SBOM; fijar fecha base de vulnerabilidades                   |
| [OSV-Scanner](https://google.github.io/osv-scanner/)                                            | Cuando ya exista o aporte soporte diferencial             | JSON; normalizar CVE/GHSA/OSV y evitar doble conteo                            |
| [CodeQL](https://codeql.github.com/docs/)                                                       | Conservar donde exista y esté permitido por licencia/plan | SARIF; verificar lenguaje y cobertura                                          |
| [Gitleaks](https://github.com/gitleaks/gitleaks) / [GitGuardian](https://docs.gitguardian.com/) | Conservar canon y configuración existente                 | Hallazgos redactados; no incluir secretos en informe                           | <!-- term-ok: tool upstream --> |
| [actionlint](https://github.com/rhysd/actionlint), [zizmor](https://docs.zizmor.sh/)            | Todo repo con Actions                                     | Sintaxis y riesgos de workflows; adaptar salidas según versión                 | <!-- term-ok: tool upstream --> |
| [Lychee](https://lychee.cli.rs/)                                                                | Documentación                                             | Enlaces internos obligatorios; externos con reintento y clasificación de error |
| [REUSE](https://reuse.software/)                                                                | Según política de licencia                                | Informe de metadatos; no sustituye revisión legal                              |
| [Renovate](https://docs.renovatebot.com/)                                                       | Dependencias                                              | Mantener único bot de version-updates del canon; revisar PRs de seguridad      |
| [JSON Schema](https://json-schema.org/) + Python                                                | Núcleo propio                                             | Validar contratos y resultados; evitar OPA hasta requerir políticas complejas  |

## Perfiles tecnológicos

| Perfil        | Herramientas preferentes                                          | Prueba decisiva                                                                                             |
| ------------- | ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| node          | ESLint, tsc, Knip, Vitest                                         | scripts existentes, lockfile congelado, build y tests; Knip con excepciones justificadas                    |
| web           | Playwright, axe-core, Lighthouse CI                               | journeys definidos, navegadores declarados, presupuestos versionados; revisión manual de accesibilidad      |
| datos         | pgTAP, migraciones y fixtures                                     | aislamiento RLS, integridad, restauración; nunca BD productiva                                              |
| rust          | rustfmt, Clippy, cargo-nextest, cargo-llvm-cov, cargo-deny        | workspace y features declaradas, doctests por separado, cobertura crítica                                   |
| rust-advanced | cargo-mutants, Criterion                                          | mutación selectiva y benchmarks con baseline estable                                                        |
| java          | Maven/JUnit, JaCoCo, SpotBugs, PMD si diferencial, PIT            | reactor completo, corpus crítico, cobertura y mutación selectiva                                            |
| python        | Ruff, mypy, pytest, coverage.py                                   | entorno bloqueado, pruebas y tipos según configuración                                                      |
| shell         | ShellCheck, shfmt, Bats                                           | scripts con fixtures, códigos de salida y fallo controlado                                                  |
| API           | Schemathesis si OpenAPI válido, pruebas nativas de contrato       | esquema y comportamiento; endpoints autenticados con fixtures                                               |
| MCP           | MCP Inspector para diagnóstico, cliente de pruebas automatizadas  | handshake, capacidades, herramientas, entradas inválidas y errores; no asumir Inspector como suite completa |
| knowledge     | LinkML, JSON Schema, Lychee, pytest                               | fixtures válidas/inválidas, referencias e integridad semántica                                              |
| skills        | skills-ref o validador compatible, pytest, evals actuales         | frontmatter, triggers positivos/negativos, routing, restricciones, resultados verificables por harness      |
| linux-arch    | devtools, namcap, VM QEMU/KVM                                     | build limpio PKGBUILD, instalación, upgrade y eliminación                                                   |
| linux-debian  | Lintian, piuparts, autopkgtest, VM QEMU/KVM                       | solo cuando exista `.deb` y soporte declarado; si AppImage, prueba del artefacto específico                 |
| desktop       | VM, herramientas E2E existentes, comprobaciones manuales          | lanzamiento gráfico, tray, diálogos, integración del escritorio; no prometer automatización GUI universal   |
| release       | Syft si Trivy no cubre SBOM requerido, Cosign o atestación GitHub | hash del binario, firma/procedencia, instalación del artefacto publicado                                    |
| rendimiento   | k6 para HTTP, Criterion Rust, LHCI web                            | presupuesto acordado y ambiente reproducible                                                                |

### Comandos de referencia para validar en F0

No son una receta universal ni se han ejecutado. Resolver rutas, opciones y versiones desde el manifest de cada producto. Capturar stdout/stderr, exit code, duración y resultado estructurado; no usar `|| true` para ocultar fallos.

```bash
# Rust: desde workspace, adaptar features; nextest no sustituye doctests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
cargo test --workspace --doc --locked
cargo llvm-cov nextest --workspace --locked --json --output-path coverage.json
cargo deny check
# Node: usar scripts reales, gestor y lockfile del repo
pnpm install --frozen-lockfile
pnpm run lint
pnpm run test
pnpm run build
# Python: entorno aislado con dependencias fijadas
ruff check .
python -m pytest --junitxml=junit.xml
# Java: confirmar JDK y perfiles Maven upstream
mvn -B verify
# GitHub Actions
 actionlint
 zizmor .github/workflows/
```

La cobertura no es evidencia de corrección: fijar 70% general y 80% crítico conforme al canon, elegir métrica (líneas/ramas) explícitamente y revisar exclusiones. Mutación inicialmente informativa, sin umbral universal; baseline por módulo y criterios contra mutantes críticos.

## Descartes iniciales

Sigrid, Cortex, OpsLevel, Qodana y MegaLinter como núcleo: duplican orquestación o aumentan coste. SonarQube/CodeScene opcionales si se demuestra que aportan análisis de deuda o arquitectura no cubierto. RepoLinter no se necesita: el canon posee scripts propios. OPA/Conftest solo si JSON Schema + Python no cubren la evolución de políticas. Esta selección no equivale a afirmar que las herramientas descartadas sean inferiores en general.

## Contrato de adquisición

- Versiones y checksums/digests fijados en registro de herramientas, actualizados por PR.
- Registrar licencia y soporte por OS/arquitectura; revisar términos de SaaS y datos enviados antes de activar.
- Ejecutar smoke test y fixture positivo/negativo de cada adaptador antes de habilitar gate.
- Fallo de instalación/timeout/red/parseo = ERROR, no PASS. Una herramienta no soportada exige alternativa o UNKNOWN.
- Reutilizar resultados existentes si tienen SHA, versión, perfil, digest de configuración y vigencia compatibles.
