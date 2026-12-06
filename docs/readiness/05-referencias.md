# 05. Referencias y trazabilidad

Fecha de contraste web: 2026-12-06. Las referencias externas sirven para diseñar controles, no para declarar certificación. Los enlaces a ramas principales son mutables; fijar commit SHA en F0.

## Fuentes primarias de la organización

- [Organización Soluciones-Alexendros](https://github.com/Soluciones-Alexendros).
- [Machineroom README](https://github.com/Soluciones-Alexendros/machineroom/blob/main/README.md): canon, CLI, harnesses, registro y catálogo de skills.
- [DoD criteria](https://github.com/Soluciones-Alexendros/machineroom/blob/main/skills/project-definition-of-done/references/dod-criteria.md): seis dominios, estados y cobertura.
- [audit-repo.sh](https://github.com/Soluciones-Alexendros/machineroom/blob/main/skills/project-status/scripts/audit-repo.sh): discovery y estructura.
- [ci_gate.py](https://github.com/Soluciones-Alexendros/machineroom/blob/main/tools/validate/ci_gate.py): agregación actual.
- [repo-standard README](https://github.com/Soluciones-Alexendros/repo-standard/blob/main/README.md): perfiles, Renovate, GitGuardian, cobertura y check único.
- [ADR-0013](https://github.com/Soluciones-Alexendros/repo-standard/blob/main/docs/architecture/decisions/ADR-0013-check-unico-ci-gate.md): referencia localizada en árbol, contenido pendiente de lectura completa en F0.

## Referencias oficiales contrastadas en esta elaboración

| Ref         | Fuente                                                                                                                                                                                                     | Aplicación y límite                                                                                                          |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| SEC-OSPS    | [OSPS Baseline, versión 2026-08-28](https://baseline.openssf.org/versions/2026-08-28.html), [FAQ](https://baseline.openssf.org/faq)                                                                        | Requisitos de seguridad por nivel de madurez. Crosswalk no implica equivalencia exacta. Importar IDs y versión reales en F0. |
| SEC-SCORE   | [OpenSSF Scorecard](https://securityscorecards.dev/)                                                                                                                                                       | Checks automáticos de riesgo; no certificación global ni sustituto de controles manuales.                                    |
| CI-SEC      | [GitHub Secure use](https://docs.github.com/en/actions/reference/security/secure-use), [Workflow dependency lockfiles](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles) | Pin SHA completo, minimizar permisos y exposición de secretos.                                                               |
| SKILL-SPEC  | [Agent Skills specification](https://github.com/agentskills/agentskills/blob/main/docs/specification.mdx)                                                                                                  | Estructura SKILL.md y frontmatter; cumplimiento sintáctico no demuestra eficacia.                                            | <!-- term-ok: external skill spec --> |
| RUST-TEST   | [nextest integrations](https://nexte.st/docs/integrations/), [coverage](https://nexte.st/docs/integrations/test-coverage/), [cargo-mutants](https://mutants.rs/nextest.html)                               | Integración cobertura y mutación; validar doctests aparte y configuración del workspace.                                     |
| ARCH-CHROOT | [Arch devtools makechrootpkg](https://man.archlinux.org/man/extra/devtools/makechrootpkg.1.en), [ArchWiki clean chroot](https://wiki.archlinux.org/title/DeveloperWiki:Building_in_a_clean_chroot)         | Build limpio y namcap; prueba VM adicional del paquete real.                                                                 |
| DEB-QA      | [Debian Developer’s Reference: Maintainer Tools](https://www.debian.org/doc/manuals/developers-reference/tools.html)                                                                                       | Lintian, piuparts y autopkgtest para calidad de paquetes Debian.                                                             |

## Marco ampliado de referencia (mapeo detallado pendiente)

Estos enlaces son referencias oficiales para la fase de implementación; no se ha hecho una auditoría cláusula por cláusula ni se ha consultado el texto completo de normas ISO de pago.

| Fuente                                                                                                                                        | Dominio                          | Evidencia esperada                                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | ------------------------------------------------------------------------------------------------------- |
| [ISO/IEC 25010:2023](https://www.iso.org/standard/78176.html)                                                                                 | Modelo de calidad de producto    | funciones, fiabilidad, seguridad, rendimiento, mantenibilidad, interacción y flexibilidad según alcance |
| ISO/IEC 25023                                                                                                                                 | Medición de calidad              | métricas definidas y reproducibles; verificar edición y acceso                                          |
| ISO/IEC/IEEE 12207                                                                                                                            | Ciclo de vida                    | requisitos, cambios, validación y mantenimiento; verificar edición                                      |
| [NIST SSDF](https://csrc.nist.gov/projects/ssdf)                                                                                              | Desarrollo seguro                | prácticas y evidencias de proceso                                                                       |
| [OWASP ASVS](https://owasp.org/www-project-application-security-verification-standard/) / [SAMM](https://owaspsamm.org/)                      | Seguridad aplicaciones / madurez | controles según nivel y alcance, revisión manual                                                        |
| [SLSA](https://slsa.dev/)                                                                                                                     | Cadena de suministro             | provenance y verificación de identidad/digest                                                           |
| [SPDX](https://spdx.dev/) / [CycloneDX](https://cyclonedx.org/)                                                                               | SBOM y licencias                 | inventario con esquema válido                                                                           |
| [REUSE](https://reuse.software/spec/)                                                                                                         | Metadatos de licencia            | cobertura de archivos y excepciones                                                                     |
| [WCAG 2.2](https://www.w3.org/TR/WCAG22/)                                                                                                     | Accesibilidad web                | checks automáticos y evaluación humana                                                                  |
| [Debian Policy](https://www.debian.org/doc/debian-policy/)                                                                                    | Empaquetado                      | policy aplicable al paquete                                                                             |
| [GitHub reusable workflows](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows)                                     | CI                               | caller fijado por SHA, permisos                                                                         |
| [GitHub SARIF support](https://docs.github.com/en/code-security/code-scanning/integrating-with-code-scanning/sarif-support-for-code-scanning) | Resultados SAST                  | formato compatible, disponibilidad por plan                                                             |

## Trazabilidad inicial de criterios propios

| ID propuesto     | Referencia                       | Verificación                       | Limitación                                |
| ---------------- | -------------------------------- | ---------------------------------- | ----------------------------------------- |
| REPO-STRUCT-001  | CANON: repo-standard/Machineroom | check-product-structure            | presencia no garantiza contenido correcto |
| CI-GATE-001      | ADR-0013, CI-SEC                 | tests fail-closed y settings       | permisos de lectura pueden limitar prueba |
| TEST-UNIT-001    | CANON-TEST, RUST-TEST            | runner nativo, JUnit y exit status | no demuestra ausencia de bugs             |
| TEST-COV-001     | CANON-TEST                       | cobertura 70/80 acordada           | no es requisito ISO universal             |
| SEC-PRACTICE-001 | SEC-OSPS, SEC-SCORE              | checks más evidencia manual        | mapear control real y nivel               |
| SEC-SUPPLY-001   | SLSA                             | firma, provenance, digest          | no demuestra seguridad de código          |
| DIST-ARCH-001    | ARCH-CHROOT                      | chroot + VM                        | solo targets declarados                   |
| DIST-DEB-001     | DEB-QA                           | Lintian/piuparts/autopkgtest + VM  | solo `.deb` y soporte declarado           |
| SKILL-FORMAT-001 | SKILL-SPEC                       | validador de especificación        | eficacia requiere evals                   |
| UX-A11Y-001      | WCAG 2.2                         | axe + revisión humana              | automatización parcial                    |

## Política de actualización

Registrar en catálogo: URL oficial, versión, fecha de consulta, ID de control original, criterio local, aplicabilidad, método de verificación, limitaciones y responsable. No copiar texto normativo protegido. Actualizar con PR y changelog; no modificar retrospectivamente el resultado de una auditoría sin cambiar versión/digest de política. En F0, comprobar enlaces, versiones y licencias de cada herramienta activada (listadas en 02-herramientas.md).
