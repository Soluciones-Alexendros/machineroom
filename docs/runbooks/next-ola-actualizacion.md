# Runbook — actualización Next

### Propósito de este documento

- **Objetivos:** Fijar los pines de la ola Next de la flota. Un pin por cosa. No se inventan otros.
- **Estructura:** Esta meta-sección → Next y Node → gestor y transitivos → Prisma y Vite → Renovate → verificación → Astro → qué no hacer.
- **Contenido a integrar según contexto:** Copia estos pines al repo que toque. No añadas versiones que no estén aquí. Sin secretos.

## Next y Node

Next de la flota es **16.4.6**. Incluye el parche de seguridad **16.4.5**. No uses **16.5** mientras siga en candidata.

Node es **24**. Va en `.nvmrc` y en `engines.node` con valor `24.x`.

## Gestor

El gestor es **pnpm**. alexendros.me pasa de npm a pnpm en esta ola. No dejes `package-lock.json` en los sitios que ya usan pnpm.

## Transitivos

Un transitivo alto (`effect`, `minimatch`, `glob`) se tapa en el lock, en `pnpm.overrides` o en `overrides` de `pnpm-workspace.yaml`. Quédate en la misma major parcheada. No abras una campaña de majors para tapar un aviso.

- **effect.** Si el alta es la 3.x, pin `3.22.5` o superior dentro de la 3. No saltes a Effect 4.
- **minimatch.** Pin `11.0.10`.
- **glob.** Pin `14.0.6`. No uses la 15.

## Prisma

Prisma 8: hoy `latest` es candidata (`8.0.0-rc.36`). No se instala una candidata. Sin cambio de esquema.

## Vite

Vite 8 solo donde el repo aún esté en Vite 6. Eso es Gráficas Nasve. El pin usado es **8.1.6**.

## Renovate

La fase A ya se usa en Gráficas Nasve y atlaps: `config:recommended`, sin automerge, majors con 14 días.

No extiendas el preset `local>Soluciones-Alexendros/infraestructura-stack`. Ese repo no existe. Renovate se para.

## Verificación

Ejecuta con Node 24.

- afiladocs y Gráficas Nasve: `pnpm validate`.
- atlaps y alexendros.me: `pnpm typecheck && pnpm lint && pnpm test`.

## Astro

En esta ola se quedan en Next. No se les añade Astro.

- afiladocs: portal, pagos y webhooks.
- Gráficas Nasve: tienda y panel.
- atlaps: API y aplicación.

alexendros.me es el único sitio casi de contenido. Hay una rama `spike/astro-islands` aparte. No se fusiona salvo que conserve la función visible, Lighthouse igual o mejor, y menos dependencia de servidor.

## Qué no hacer

- Instalar Next 16.5 mientras sea candidata.
- Saltar a Effect 4 o a glob 15 para tapar un aviso.
- Instalar Prisma `8.0.0-rc.36` ni otra candidata.
- Dejar `package-lock.json` junto a pnpm.
- Extender el preset de `infraestructura-stack`.
- Fusionar `spike/astro-islands` si falta alguna de las tres condiciones.
