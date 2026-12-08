# Estado de la flota — 8 de diciembre de 2026

Informe consolidado de la oleada 5 (E14). Reúne la evidencia observada con `gh` y `curl` el 2026-12-08 sobre la rama por defecto de cada repositorio de la flota. Una ejecución verde es una instantánea del último commit de la rama; no certifica el runtime del host ni el contenido servido en producción.

## Resumen ejecutivo

- **14 repositorios inspeccionados.** Los 14 tienen su workflow principal en verde en el commit cabeza de la rama por defecto. La excepción es `loghub`, cuyo workflow auxiliar `readiness` falla en `main` aunque su `ci` pasa.
- **Despliegues:** 5 de las 6 URL de producción pedidas responden `200`. El portfolio responde `404` y su repositorio de GitHub también devuelve `404`.
- **Brechas conocidas:** se mantienen las seis de la oleada (portfolio, release de zedazo, contraste de afiladocs, L3/WebKitGTK de ilutex, alertas de clienteafirma y Scorecard). Zedazo tiene el arreglo en un PR abierto y sin integrar.
- **Desviación de flota:** `clienteafirma-alexendros` usa `master` como rama por defecto; el resto usa `main`.

## Inventario por repositorio

La columna «CI en head» es la última ejecución del workflow principal sobre el commit cabeza de la rama por defecto. Cuando hay más de un workflow relevante, se indican los dos resultados.

| Repositorio                                                                                   | Carpeta en el taller        | Rama por defecto | Último release                         | CI en head                        | Notas                                                                                               |
| --------------------------------------------------------------------------------------------- | --------------------------- | ---------------- | -------------------------------------- | --------------------------------- | --------------------------------------------------------------------------------------------------- |
| [machineroom](https://github.com/Soluciones-Alexendros/machineroom)                           | `machineroom/`              | `main`           | `v10.1.5` (2026-12-07)                 | `CI` success                      | Head `8f80cc1`; `release` también en success.                                                       |
| [clienteafirma-alexendros](https://github.com/Soluciones-Alexendros/clienteafirma-alexendros) | `clienteafirma-alexendros/` | `master`         | sin releases                           | `CI` success                      | Excepción de rama; 4 alertas Dependabot abiertas (2 high, 2 medium).                                |
| [ilutex](https://github.com/Soluciones-Alexendros/ilutex)                                     | `ilutex/`                   | `main`           | `v3.1.1` (2026-11-18)                  | `CI` success                      | Head `e61ecc9`; `CodeQL`, `Benchmark` y `Scorecard` verdes. L3/WebKitGTK bloqueado por host.        |
| [loghub](https://github.com/Soluciones-Alexendros/loghub)                                     | `loghub/`                   | `main`           | sin releases                           | `ci` success; `readiness` failure | Head `3e6d7bae`. El fallo de `readiness` apunta a un pin desactualizado; PR #23 abierto con el fix. |
| [protonsuite-tools](https://github.com/Soluciones-Alexendros/protonsuite-tools)               | `protonsuite-tools/`        | `main`           | `v1.7.8` (2026-12-08)                  | `CI` success                      | `readiness`, `security`, `Integration Tests` y `Release` verdes.                                    |
| [zedazo](https://github.com/Soluciones-Alexendros/zedazo)                                     | `zedazo/`                   | `main`           | `v0.6.4` (2026-11-18)                  | `CI` success                      | Arreglo de Release Validation en PR #144, bloqueado sin integrar.                                   |
| [afiladocs](https://github.com/Soluciones-Alexendros/afiladocs)                               | `afiladocs/` (canónico)     | `main`           | sin releases                           | `CI` success                      | `post-merge` y `CodeQL` verdes. `web/afiladocs/` es una copia del mismo repositorio.                |
| [alexendros.dev](https://github.com/Alexendros/alexendros.dev)                                | `web/alexendros.dev/`       | `main`           | `v1.48.7` (2026-12-08)                 | `CI` success                      | `main-watch` aparece como `skipped`; `CodeQL`, `security` y `Release` verdes.                       |
| [alexendros.me](https://github.com/Alexendros/alexendros.me)                                  | `web/alexendros.me/`        | `main`           | `v0.18.8` (2026-12-02)                 | `CI` success                      | Head del 2026-12-02; sin commits nuevos en la ventana del informe.                                  |
| [atlaps](https://github.com/Soluciones-Alexendros/atlaps)                                     | `web/atlaps/`               | `main`           | sin releases                           | `CI` success                      | Head del 2026-12-01. Sin despliegue de producción; solo preview por PR.                             |
| [website-frontvalencia](https://github.com/Soluciones-Alexendros/website-frontvalencia)       | `web/frontvalencia/`        | `main`           | `frontvalencia-web@1.0.4` (2026-07-15) | `CI` success                      | `Release` y `CodeQL` verdes. El release más antiguo de la flota.                                    |
| [ecommerce-graficasnasve](https://github.com/Soluciones-Alexendros/ecommerce-graficasnasve)   | `web/graficasnasve/`        | `main`           | `v0.2.0` (2026-06-10)                  | `CI/CD` success                   | El primer `Deploy → Producción` falló y el reintento pasó; el estado final es success.              |
| [vapelog](https://github.com/Soluciones-Alexendros/vapelog)                                   | `web/vapelog/`              | `main`           | `v0.15.2` (2026-12-03)                 | `CI` success                      | `Security` y `CodeQL` verdes.                                                                       |
| [visualmanual](https://github.com/Alexendros/visualmanual)                                    | `web/visualmanual/`         | `main`           | `v2.0.0` (2026-12-06)                  | `CI` success                      | `CodeQL Analysis` y `Secret Scanning` verdes.                                                       |

El repositorio `website-portfolio` no resuelve: la API de GitHub devuelve `404`. No se incluye como fila de inventario sino como brecha B1.

## Estado de despliegue

Comprobación con `curl -s -o /dev/null -w "%{http_code}" -L` sobre la URL pública. El código es el de la respuesta final tras redirecciones.

| Activo                   | URL                                             | HTTP | Lectura                                              |
| ------------------------ | ----------------------------------------------- | ---: | ---------------------------------------------------- |
| Sitio personal principal | <https://alexendros.dev>                        |  200 | Correcto.                                            |
| afiladocs                | <https://afiladocs.com>                         |  200 | Correcto; los defectos de contraste siguen abiertos. |
| Sitio personal de ensayo | <https://alexendros.me>                         |  200 | Correcto.                                            |
| vapelog                  | <https://vapelog-alexendros.vercel.app>         |  200 | Correcto.                                            |
| ecommerce-graficasnasve  | <https://ecommerce-graficasnasve.vercel.app>    |  200 | Correcto.                                            |
| Portfolio                | <https://website-portfolio-opal-one.vercel.app> |  404 | **Brecha B1**: el despliegue no sirve el sitio.      |
| VisualManual (extra)     | <https://visualmanual.alexendros.dev>           |  200 | Correcto.                                            |
| Front Valencia (extra)   | <https://frontvalencia.com>                     |  200 | Correcto.                                            |

## Brechas abiertas conocidas

Se resumen sin reabrir la investigación de cada una. La columna «Estado» distingue lo observado hoy de lo que sigue pendiente.

| ID  | Brecha                                    | Evidencia observada                                                                                              | Estado y siguiente paso                                                                                                                                      |
| --- | ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| B1  | Portfolio `404` y repositorio no resuelto | `curl` a la URL de Vercel devuelve `404`; `gh api repos/Soluciones-Alexendros/website-portfolio` devuelve `404`. | Abierta. Localizar el repositorio real o archivar el activo; decidir si el portfolio mantiene dominio propio.                                                |
| B2  | Zedazo Release Validation con timeout     | El workflow `release` pasa en la rama del arreglo; el PR #144 sigue abierto y `BLOCKED`.                         | En arreglo. Integrar #144 y verificar una ejecución disparada por tag.                                                                                       |
| B3  | Afiladocs: 4 defectos de contraste (a11y) | El `CI` de `main` está en verde, pero los defectos de contraste no bloquean el gate actual.                      | Abierta. Corregir los pares de color y volver a ejecutar la comprobación de accesibilidad.                                                                   |
| B4  | Ilutex L3/WebKitGTK bloqueado por host    | `CI` y `CodeQL` verdes; la validación de GUI/WebKitGTK no puede completarse en este host.                        | Abierta/bloqueada. Ejecutar en un host con WebKitGTK o registrar el paso como `blocked` con motivo.                                                          |
| B5  | Alertas Dependabot en clienteafirma       | 4 alertas abiertas: 2 `high` (`mcp`) y 2 `medium` (`wcmatch`); el bloqueo de Semgrep es upstream.                | Abierta. Seguir el upstream; revisar la convivencia con la política Renovate de [ADR-0004](../architecture/decisions/ADR-0004-renovate-org-y-dependabot.md). |
| B6  | Scorecard sin resultado de código         | La ejecución de Scorecard queda en «no-code» en los repositorios sin código escaneable.                          | Abierta. Decidir si esos repos quedan fuera del scorecard o si se les da un resultado explícito `not_applicable`.                                            |

## Hallazgos nuevos de esta pasada

Además de las brechas conocidas, la comprobación de hoy deja cuatro señales que conviene registrar:

1. **`loghub` tiene `readiness` en rojo sobre `main`.** El commit cabeza `3e6d7bae` ejecuta `ci` en verde y `readiness` en failure. El PR #23, «fix(ci): actualiza pin de readiness a machineroom@323e509», está abierto con el arreglo. Mientras no se integre, la rama por defecto no puede declararse completamente verde.
2. **`clienteafirma-alexendros` usa `master`.** Es la única excepción a `main`. No rompe su CI, pero complica los comandos de flota que asumen `main` y debe quedar documentado o migrarse con un cambio controlado.
3. **El despliegue de graficasnasve necesitó reintento.** En el mismo commit `af889bb7`, el primer `Deploy → Producción` falló y un segundo intento pasó. El estado final es correcto, pero el fallo intermitente merece seguimiento.
4. **Dos repositorios llevan días sin commits.** `alexendros.me` (2026-12-02) y `atlaps` (2026-12-01) no se han movido en la ventana del informe. No es un fallo; sí conviene saberlo antes de atribuirles una regresión reciente.

## Riesgos

| Riesgo                                                         | Probabilidad | Impacto | Mitigación                                                                                                      |
| -------------------------------------------------------------- | ------------ | ------- | --------------------------------------------------------------------------------------------------------------- |
| `loghub` acumula fallos de `readiness` en `main`               | Media        | Medio   | Integrar el PR #23 y comprobar el workflow en el commit resultante.                                             |
| El arreglo de Zedazo queda sin integrar y el release se repite | Media        | Medio   | Integrar #144 antes del próximo tag; verificar la validación de assets en un tag real.                          |
| El portfolio sigue sin fuente ni despliegue                    | Alta         | Bajo    | Decidir archivo o recuperación; no anunciarlo como activo hasta que devuelva `200`.                             |
| Alertas `high` de clienteafirma sin ventana de arreglo         | Media        | Alto    | Seguir el upstream de Semgrep, evaluar mitigación local y no cerrar la alerta como `not_applicable` sin motivo. |
| Gates auxiliares verdes por omisión                            | Baja         | Medio   | Revisar que `not_run`/`blocked` no se contabilicen como PASS al cerrar cada oleada.                             |

## Próximos pasos

1. Integrar el PR #23 de `loghub` y confirmar `readiness` en verde sobre `main`.
2. Integrar el PR #144 de `zedazo` y validar el workflow `release` en un tag de prueba.
3. Resolver el portfolio: recuperar el repositorio o archivar el activo y retirar la URL `404` de los listados.
4. Cerrar los cuatro defectos de contraste de afiladocs y volver a pasar la comprobación de accesibilidad.
5. Documentar la excepción `master` de clienteafirma o planificar su migración a `main`.
6. Revisar las 4 alertas de Dependabot de clienteafirma y dejar constancia del bloqueo upstream.

## Evidencia y método

Los datos se obtuvieron el 2026-12-08 con la CLI autenticada de GitHub y `curl`:

```bash
gh repo view <repo> --json defaultBranchRef -q .defaultBranchRef.name
gh api repos/<owner>/<repo>/commits/<rama> -q '.sha'
gh release view --repo <owner>/<repo> --json tagName,publishedAt
gh run list --repo <owner>/<repo> --branch <rama> --limit 12 \
  --json workflowName,conclusion,status,headSha
curl -s -o /dev/null -w "%{http_code}" -L --max-time 20 <url>
```

Límites de la evidencia:

- El release consultado es el último publicado que devuelve `gh release view`; no incluye borradores ni pre-releases.
- El estado de CI corresponde al workflow principal del commit cabeza; no se han revisado logs de cada job salvo en `loghub`.
- Un `200` HTTP no valida contenido, accesibilidad ni Core Web Vitals; solo confirma que el servicio responde.
- Las alertas de Dependabot y las brechas B3–B6 se resumen de la oleada; no se ha repetido su análisis detallado.

Para la terminología y el contrato de cierre de flota, consúltese [GLOSARIO](../GLOSARIO.md) y [ADR-0013](../architecture/decisions/ADR-0013-check-unico-ci-gate.md).
