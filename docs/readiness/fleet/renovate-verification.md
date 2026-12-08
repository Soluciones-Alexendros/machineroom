# Verificación de instalación de Renovate — flota

> Fecha: 2026-12-08. Objetivo: constatar que Renovate es el único bot de dependencias y que está realmente operativo en cada repo, no solo declarado en `renovate.json`.

## Método

1. **App a nivel de organización**: `gh api /orgs/Soluciones-Alexendros/installations --jq '.installations[].app_slug'` → incluye `renovate`.
2. **Evidencia por repo** (dos señales, cualquiera basta):
   - PRs de autor `renovate` (cualquier estado): `gh api "repos/<r>/pulls?state=all&per_page=100" --jq '[.[]|select(.user.login|test("renovate";"i"))]|length'`
   - Issue abierta "Dependency Dashboard": `gh api "repos/<r>/issues?state=open&per_page=100" --jq '[.[]|select(.title=="Dependency Dashboard")]|length'`
3. **Cuenta personal** (`Alexendros/*`): el endpoint `/user/installations` exige token de GitHub App (403 con token de usuario), así que la instalación se confirma por evidencia (PRs/dashboard) o, si no hay, por revisión manual del operador.

## Resultado (2026-12-08)

| Repo                     | Cuenta   | PRs Renovate (all) | Dashboard | Estado             |
| ------------------------ | -------- | ------------------ | --------- | ------------------ |
| machineroom              | org      | 6                  | 1         | Activo             |
| ilutex                   | org      | 10                 | 1         | Activo             |
| loghub                   | org      | 2                  | 1         | Activo             |
| zedazo                   | org      | 6                  | 1         | Activo             |
| afiladocs                | org      | 0                  | 1         | Activo (dashboard) |
| saas-atlaps              | org      | 0                  | 1         | Activo (dashboard) |
| website-frontvalencia    | org      | 12                 | 1         | Activo             |
| ecommerce-graficasnasve  | org      | 5                  | 1         | Activo             |
| vapelog                  | org      | 4                  | 1         | Activo             |
| clienteafirma-alexendros | org      | 0                  | 0         | **Sin evidencia**  |
| protonsuite-tools        | org      | 0                  | 0         | **Sin evidencia**  |
| alexendros.me            | personal | 3                  | 1         | Activo             |
| alexendros.dev           | personal | 0                  | 0         | **Sin evidencia**  |
| visualmanual             | personal | 0                  | 0         | **Sin evidencia**  |

## Brechas y acción

- **clienteafirma-alexendros, protonsuite-tools** (org): la app está instalada en la org, pero no hay dashboard ni PRs. Probable causa: el app está **restringido a repos seleccionados** o `dependencyDashboard` está desactivado en el `renovate.json`. Acción del operador: revisar _Organization settings → GitHub Apps → Renovate → Repository access_ e incluir ambos repos; opcionalmente activar `"dependencyDashboard": true` para observabilidad.
- **alexendros.dev, visualmanual** (cuenta personal `Alexendros`): no hay evidencia; la instalación de la app en la cuenta personal debe confirmarse manualmente (_Settings → Applications → Renovate_). Si no está instalada, los `renovate.json` existen pero no se ejecutan.

## Recomendación

1. Mantener `dependencyDashboard: true` en los repos de producto para que la operatividad sea observable sin depender de que haya actualizaciones pendientes.
2. Revisar el scoping de la app Renovate en la org (2 repos sin evidencia).
3. Confirmar la instalación en la cuenta personal (2 repos).
4. Repetir este chequeo cuando cambie el inventario de repos.

## Nota

Tener `renovate.json` **no** prueba que el bot se ejecute; solo que está configurado. La prueba es un PR o el Dependency Dashboard. Este documento cierra esa laguna de verificación.
