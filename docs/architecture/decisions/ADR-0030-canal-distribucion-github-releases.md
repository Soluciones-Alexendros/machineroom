---
version: "1.0.0"
date: "2026-12-11"
status: "Accepted"
adr_id: "ADR-0030"
priority: "P2"
---

# ADR-0030: GitHub Releases como único canal de distribución en v11

**Fecha:** 2026-12-11
**Estado:** Accepted
**Prioridad:** P2

### Propósito de este documento

- **Objetivos:** Cerrar la decisión del spike #174 sobre canales de distribución;
  evitar que se añada npm o Homebrew sin cumplir los prerrequisitos.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Reabrir solo cuando se cumplan los
  disparadores del checklist.

## Contexto

El spike `docs/spikes/npm-distribution.md` comparó GitHub Releases, npm con
`optionalDependencies`, npm con `postinstall`, AUR y Homebrew tap. Hallazgos
verificados con Context7 y comprobaciones directas:

- Solo existe binario `linux-x64-musl`; no hay darwin-arm64 ni darwin-x64.
- `mr update` está cableado a `gh release list` + `gh attestation verify`.
- GitHub Releases ya ofrece `SHA256SUMS`, atestación, cosign y SBOM.
- Trusted publishing de npm exige npm CLI 11.5.1, Node 22.14, runners cloud,
  10 publishers por paquete y caducidad de 2 días; el nombre `mr` ya está ocupado
  en npm por otro paquete con `bin/mr`.
- No existe GitHub App/OIDC de flota; release-please sigue bloqueado por ello.

## Decisión

1. **GitHub Releases es el único canal de distribución** en la serie v11.
2. **No se adopta npm** (ni `optionalDependencies` ni `postinstall`): sin binarios
   macOS/arm64 el canal entrega poco y crea un hueco silencioso; `postinstall`
   además ejecuta red en instalación y se rompe con `--ignore-scripts`.
3. **No se adopta Homebrew tap**: no hay binario macOS que servir.
4. **AUR queda como opción posterior**, no como parte de v11.
5. Cualquier canal nuevo exige ADR propio y cumplir los disparadores del
   checklist; no se añade configuración de release-please ni de npm que simule
   un canal activo.

## Consecuencias

- Positivas: una sola ruta de distribución verificada; menos superficie de supply
  chain; `mr update` sigue siendo correcto por construcción.
- Trade-offs: usuarios fuera de Linux x86_64 no tienen canal nativo todavía.

## Prioridad

**P2**: no bloquea operación ni publicación; fija una decisión para no reabrirla
sin evidencia.

## Checklist de implementación

- [x] Spike comparativo con fuentes (`docs/spikes/npm-distribution.md`).
- [x] Decisión registrada en este ADR.
- [ ] Reabrir solo si se publican binarios darwin-arm64/x64 y una e2e por
      plataforma.
- [ ] Para AUR: cuenta con custodia de clave, PKGBUILD con `sha256` del release y
      workflow que lo valide.
- [ ] Para npm: cuenta con 2FA/trusted publisher, paquete con scope propio (el
      nombre `mr` está ocupado) y canal en `install`/`update`.

## Alternativas

- **Adoptar npm ya:** descartado; la matriz de plataformas no lo sostiene y el
  nombre está ocupado.
- **Homebrew tap:** descartado por ausencia de binario macOS.
- **No decidir:** descartado; deja el spike abierto y permite que alguien añada
  un canal a medias.

## Relacionados

- [ADR-0014](./ADR-0014-release-please-y-packaging-por-stack.md) — release-please.
- Issue #174 — spike de canales.
- `docs/spikes/npm-distribution.md`.
- `docs/release.md`.
