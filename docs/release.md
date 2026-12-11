# Circuito de release

Documento único del circuito de publicación. Complementa [ci.md](ci.md), que
describe el pipeline de validación.

## Un solo circuito

```text
push a main con versión por delante del último tag
  → release.yml (job publish)
      1. Validate: skill_spec, skill_links, release_coherence (con MR_BIN)
      2. private_denylist
      3. cut_tag --check-readiness   ← sin sección de CHANGELOG, no hay tag
      4. cut_tag --apply             ← crea el tag anotado vX.Y.Z
      5. push del tag + gh release create (con notas del CHANGELOG)
      6. ensure-release idempotente en pushes de tag manuales
  → job provenance: atestación del archivo fuente
  → job build: binarios musl, tar.gz, SHA256SUMS y SBOM
  → job smoke: instalación real desde la release publicada
```

No existe un segundo circuito. `release.yml` es el único workflow que publica;
`ci.yml` solo valida. Un push de tag hecho a mano entra por la misma ruta de
verificación y por la creación idempotente de la release.

## Reglas

- **Versión única.** `package.json`, `package-lock.json`, `runtime/Cargo.toml`,
  `runtime/Cargo.lock`, `tools/pyproject.toml`, `.cursor-plugin/plugin.json`,
  `README.md` y `skill-index.json` deben coincidir. Lo comprueba
  `tools/validate/release_coherence.py`.
- **Changelog obligatorio.** `cut_tag --check-readiness` exige una sección
  `## [X.Y.Z] - fecha` antes de cortar el tag. Publicar una versión sin notas es
  imposible.
- **Solo con autorización.** El operador autoriza la publicación; el merge a
  `main` no publica por sí mismo si la versión no está por delante del tag.
- **Nunca `--admin` ni bypass.** El tag se crea con el `GITHUB_TOKEN` del
  workflow; los tags manuales pasan por la misma verificación.

## Bump

Un cambio que toca `.github/**` o las rutas de release obliga a subir versión en
el mismo PR: el job `gates` de `ci.yml` exige `package.json` por delante del
último tag cuando el diff incluye el circuito de release.

## release-please (bloqueado)

ADR-0014 prevé release-please para generar el PR de release y el changelog. Hoy
**no está conectado**: no hay workflow ni configuración, y el glosario lo marca
como prerrequisito humano (GitHub App de flota). Hasta que se conecte, el circuito
anterior es la única verdad y `cut_tag`/`CHANGELOG` manual siguen siendo
obligatorios. No añadir configuración que simule que está activo.
