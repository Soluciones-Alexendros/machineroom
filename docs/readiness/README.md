# Machineroom Product Readiness Engine

**Propuesta de implementación v1.0 · 2026-12-06 · Soluciones-Alexendros**

Estado: especificación propuesta, pendiente de aprobación e implementación. Ámbito: los 13 repositorios accesibles de la organización; productos Linux (Arch/Omarchy y Debian/Ubuntu cuando sean targets declarados), web, servicios, herramientas de agentes y conocimiento. No se certifica ningún producto mediante esta propuesta.

## Objetivo

Convertir Machineroom en un sistema reproducible que descubre la composición de un proyecto, ejecuta validadores especializados, contrasta evidencias con el Definition of Done (DoD), identifica fallos y déficits y genera un macroplan correctivo verificable. Evitar otro canon, otro orquestador y plataformas comerciales innecesarias.

## Orden de lectura y ejecución

| Documento                                    | Contenido                                                  |
| -------------------------------------------- | ---------------------------------------------------------- |
| [01-inventario.md](01-inventario.md)         | Evidencias de la inspección y perfiles por repositorio     |
| [02-herramientas.md](02-herramientas.md)     | Selección, activación y límites de herramientas            |
| [03-especificacion.md](03-especificacion.md) | Arquitectura, contratos, scoring, seguridad y CLI          |
| [04-roadmap.md](04-roadmap.md)               | Paquetes de trabajo, dependencias, aceptación y despliegue |
| [05-referencias.md](05-referencias.md)       | Fuentes oficiales y matriz de trazabilidad                 |

## Decisiones principales

- Machineroom es la fuente de verdad del canon según su README; repo-standard se mantiene como legado hasta verificar consumidores.
- Reutilizar `project-status`, `project-definition-of-done`, `plan-agentic-loop`, `tools/validate`, registro de ejecución y workflows existentes.
- El motor determinista decide el resultado; la IA explica y propone correcciones, nunca inventa evidencias ni altera el veredicto.
- Mantener P0 Base, P1 Producto y P2 Público del canon; añadir perfiles tecnológicos combinables. No confundirlos con las prioridades de remediación R0–R3 ni con niveles OSPS.
- Preservar el check único `ci-gate`; separar la aprobación de PR de la aprobación de release.
- Implantar en modo informativo primero; no imponer gates sobre deuda histórica sin un plan de transición, salvo riesgos de seguridad o publicación expresamente bloqueantes.

## Instrucción para el agente ejecutor

Leer los cinco documentos, fijar los SHA de entrada, comprobar el árbol actual y ADR vigentes, ejecutar la fase F0 del roadmap y guardar evidencias. No abrir issues ni cambiar settings ni publicar releases sin aprobación específica. Implementar cada paquete de trabajo mediante PR independiente, con pruebas y rollback. Marcar los checkboxes solo al obtener evidencia. Si el repositorio ha cambiado desde la inspección, actualizar el inventario antes de editar.

## Límites

Se inspeccionaron 13 árboles Git recursivos (9.852 entradas, incluyendo directorios; 68 archivos de workflow), nombres de manifiestos, configuraciones y rutas de pruebas, y cinco archivos centrales completos o fragmentos iniciales extensos. No se clonó ni ejecutó software; no se verificaron los 68 workflows ni settings, releases o cobertura real. Las criticidades, interfaces y prioridades son propuestas; los comandos nuevos no existen todavía. Los enlaces a ramas son mutables: fijar SHA en F0. No se modificó GitHub.
