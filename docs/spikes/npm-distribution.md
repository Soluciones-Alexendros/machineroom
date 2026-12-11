# Distribución por npm y otros registros

### Propósito de este documento

- **Objetivos:** Decidir con evidencia si `mr` se publica además en npm (y en AUR o un tap de Homebrew) o si GitHub Releases sigue siendo el canal único. Cierra el spike [#174](https://github.com/Soluciones-Alexendros/machineroom/issues/174) sin escribir código de distribución.
- **Estructura:** Esta meta-sección → pregunta → criterios → hechos verificados → opciones → tabla comparativa → verificación y atestación → comprobación de la App/OIDC de flota → recomendación → coste → cambios en el circuito → riesgos → qué falta para decidir → fuentes.
- **Contenido a integrar según contexto:** La decisión final vive en un ADR posterior; este documento solo aporta la comparación y la recomendación. El circuito vigente está en [release.md](../release.md) y [ci.md](../ci.md).

## Pregunta

¿Debe machineroom publicar su binario `mr` en npm y en otros registros de paquetes, además de GitHub Releases? Si la respuesta es «todavía no», ¿qué condiciones concretas harían rentable el canal y qué coste tendría?

Alcance del spike: solo documentación. No se toca `.github/**`, `package.json`, código ni `skills/**`.

## Criterios

Los tres primeros son **gates** (si fallan, la opción queda descartada para el estado actual del producto). Los demás ordenan las opciones que sobreviven.

| Criterio          | Qué mide                                                                                                                         | Tipo  |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------- | ----- |
| C1 binarios       | Que el registro entregue el binario nativo real, sin compilar en el cliente y sin dejar el sistema con un ejecutable inservible. | gate  |
| C2 verificación   | Integridad y atestación equiparables o mejores que el circuito actual (`SHA256SUMS`, `gh attestation verify`, cosign, SBOM).     | gate  |
| C3 cobertura      | Que la plataforma del usuario esté cubierta por un artefacto publicado.                                                          | gate  |
| C4 coste de CI    | Minutos de runner y superficie de workflow añadida por release.                                                                  | orden |
| C5 mantenimiento  | Trabajo humano recurrente y automatizable por release.                                                                           | orden |
| C6 supply chain   | Tokens, ejecución de scripts en la instalación, typosquatting y colisión de nombres.                                             | orden |
| C7 reversibilidad | Poder retirar el canal sin dejar a usuarios instalados sin ruta de actualización.                                                | orden |

## Hechos verificados (2026-12-11)

| Hecho                                                                                                                | Evidencia                                                                                                                          |
| -------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Solo existe un binario: `x86_64-unknown-linux-musl`.                                                                 | `release.yml` compila ese único `target`; `packaging/arch/PKGBUILD.release.in` declara `arch=('x86_64')`.                          |
| El archivo de release pesa 3,9 MB (10,7 MB expandido, 1143 ficheros); `mr` 3,7 MB y `mr-mcp` 1,5 MB.                 | `gh release view v11.2.1` y `tar -tzvf` del artefacto.                                                                             |
| La verificación actual es por artefacto: `SHA256SUMS`, `gh attestation verify`, dos bundles cosign y SBOM CycloneDX. | [release.md](../release.md) y trabajos `provenance`/`post-release-smoke` de `release.yml`.                                         |
| `mr update` resuelve el canal con `gh release list` y exige `gh attestation verify` antes de activar.                | `runtime/src/release.rs` (`latest`, `repository`, verificación de archivo).                                                        |
| El manifiesto raíz es `private: true`, sin `bin`, sin `engines` y sin `os`/`cpu`.                                    | `package.json`.                                                                                                                    |
| npm rechaza publicar un manifiesto con `private: true` (`EPRIVATE`), también con un tarball preconstruido.           | npm CLI, `libnpmpublish` y `package.json` (Context7).                                                                              |
| El nombre `machineroom` está libre en el registro público; `@soluciones-alexendros/machineroom` también.             | `npm view` y `https://registry.npmjs.org/machineroom` devuelven 404.                                                               |
| El nombre de binario `mr` ya lo publica un paquete npm ajeno (`mr@17.0.14`, `bin: { mr: "bin/mr" }`).                | `npm view mr bin`.                                                                                                                 |
| No hay repositorio `homebrew-*` en la organización (14 repos).                                                       | `gh api /orgs/Soluciones-Alexendros/repos`.                                                                                        |
| No hay paquete en AUR con ese nombre.                                                                                | RPC v5 de AUR: 0 resultados para `machineroom`, `machineroom-git` y `machineroom-bin`.                                             |
| Ningún workflow ejecuta `makepkg`: la receta de Arch no se prueba en CI.                                             | `grep` de `makepkg`/`PKGBUILD` sobre `.github/workflows` y `scripts/tests` sin resultados.                                         |
| No hay GitHub App de flota instalada; `release-please` sigue bloqueado por ese prerrequisito.                        | Instalaciones de la organización (renovate, coderabbitai, vercel y otras; ninguna app de CI propia) y [release.md](../release.md). |
| El repositorio es público y MIT, así que los runners estándar son gratis e ilimitados.                               | Documentación de facturación de GitHub Actions (Context7).                                                                         |
| Un release reciente consume: `publish` 29 s, `provenance` 55 s, `post-release-smoke` 35 s; `arch-canary` 7,5 min.    | Jobs del run `48721053344`.                                                                                                        |

## Opciones

### A. GitHub Releases (vigente)

Archivo `machineroom-X.Y.Z.tar.gz` con el catálogo, `machineroom.lock` y los dos binarios; `SHA256SUMS`, bundles cosign, atestación de build y SBOM. Es el canal que `mr install`/`mr update` ya consumen y verifican.

### B. npm con `optionalDependencies` por plataforma

Paquete principal mínimo (launcher) más un paquete por plataforma con `os`/`cpu`/`libc`, siguiendo el patrón de `esbuild`, `@biomejs/biome`, `@opencode/cli` y `@openai/codex`. La evidencia del patrón es directa: `@opencode/cli@2.5.1` publica 12 paquetes por plataforma con un paquete principal de 8 KB expandidos, y `@openai/codex@0.177.0` resuelve su plataforma con alias `npm:` y un `bin/codex.js` de 13 KB. No se ejecuta ningún script de instalación.

### C. npm con `postinstall` que descarga la release

Paquete único con un `postinstall` que descarga el archivo de GitHub Releases y lo verifica. Añade código de red en la instalación y depende de que los scripts no estén desactivados.

### D. AUR

`PKGBUILD` que consume el mismo archivo de release con `sha256` fijado, más los hooks y unidades systemd que ya existen en `packaging/arch/`. `render-release-recipe.sh` genera la receta desde un archivo verificado.

### E. Tap de Homebrew

Repositorio `homebrew-tap` con una fórmula que descarga el archivo de release y lo instala. En Linux instala el binario estático; en macOS no hay binario que instalar.

## Tabla comparativa

| Criterio               | A. GitHub Releases                                      | B. npm `optionalDependencies`                                                                                                      | C. npm `postinstall`                                                                                                  | D. AUR                                                                         | E. Homebrew tap                                          |
| ---------------------- | ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ | -------------------------------------------------------- |
| C1 binarios            | Sí: binario nativo en el archivo.                       | Sí, un paquete por plataforma; con una sola plataforma, macOS instala un launcher sin binario.                                     | Sí, pero descarga en la instalación.                                                                                  | Sí, desde el archivo verificado.                                               | No: sin binario macOS, la fórmula no tiene destinatario. |
| C2 verificación        | `SHA256SUMS` + cosign + `gh attestation verify` + SBOM. | Integridad `sha512` del registro + provenance npm automática; sin `SHA256SUMS` ni cosign.                                          | Igual que B para el paquete; la descarga podría reutilizar la verificación actual.                                    | `sha256` del `PKGBUILD`; la atestación la comprueba el mantenedor, no pacman.  | Solo `sha256` de la fórmula.                             |
| C3 cobertura           | `linux-x64`.                                            | `linux-x64`; el resto de plataformas queda como hueco silencioso.                                                                  | `linux-x64` con fallo explícito si se hace fallar cerrado.                                                            | Arch `x86_64`.                                                                 | Ninguna hoy.                                             |
| C4 coste de CI         | 0 (ya existe).                                          | +1 job de 2–4 min por release (sin coste monetario en repo público).                                                               | +1 job de 2–4 min con más lógica y más modos de fallo.                                                                | 0 si es manual; +1 job de ~1 min si se automatiza.                             | +1 job de ~1 min.                                        |
| C5 mantenimiento       | Bajo y ya asumido.                                      | Medio: launcher JS nuevo, matriz de paquetes, versiones en lockstep, `release_coherence` ampliado.                                 | Medio-alto: red en la instalación y soporte de proxies y espejos.                                                     | Bajo: la receta ya existe; falta cuenta AUR, clave y probarla en CI.           | Medio: repo nuevo y fórmula por release.                 |
| C6 supply chain        | Fuerte y con `gh` como dependencia.                     | Mejor postura de scripts (ninguno), pero confianza en el CDN de npm, nombre libre expuesto a typosquatting y colisión de `bin/mr`. | Ejecuta código de red en la instalación; se rompe con `--ignore-scripts`, práctica extendida en entornos endurecidos. | Confianza en el mantenedor y en el `sha256` de la receta; paquete del sistema. | Confianza en el mantenedor del tap.                      |
| C7 reversibilidad      | No aplica.                                              | Alta (`npm deprecate` y retirada del canal).                                                                                       | Alta.                                                                                                                 | Alta (borrado del paquete en AUR).                                             | Alta.                                                    |
| Cambios en `mr update` | Ninguno.                                                | Canal nuevo en `release.rs` y en la verificación.                                                                                  | Igual que B.                                                                                                          | Ninguno (`pacman`).                                                            | Ninguno (`brew`).                                        |
| Veredicto              | Base.                                                   | Adoptar después.                                                                                                                   | No adoptar.                                                                                                           | Adoptar después.                                                               | No adoptar.                                              |

## Verificación y atestación: qué se gana y qué se pierde

- **npm trusted publishing** sustituye el token de larga duración por la identidad OIDC del workflow. Requiere npm CLI 11.5.1 o superior y Node 22.14.0 o superior, y solo admite runners en la nube del proveedor (GitHub-hosted). Cada paquete admite hasta 10 trusted publishers; una conexión existente no se edita: se borra y se crea otra. La configuración se hace en los ajustes del paquete en npmjs.com con organización, repositorio, nombre del workflow (solo el nombre, con extensión) y, opcionalmente, el entorno.
- **Caducidad:** una configuración nueva debe completar su primer publish correcto en 2 días o expira y hay que recrearla. Ese primer publish es el que valida la configuración y la liga a la identidad inmutable del repositorio.
- **Provenance automática:** al publicar con trusted publishing desde un repositorio público y un paquete público, npm genera y publica la atestación sin `--provenance`. No ocurre con repositorios privados ni en CircleCI.
- **Staged publishing** (`npm stage publish`, npm CLI 11.15.0 o superior) está siempre permitido a un trusted publisher, no exige 2FA en CI y funciona también con paquetes nuevos: crea un placeholder `0.0.0-stage` y el mantenedor aprueba con 2FA. Esto elimina el problema del primer publish manual, pero añade un paso humano por versión.
- **Verificación del consumidor:** `npm audit signatures` comprueba firmas del registro y atestaciones de provenance. No hay un `SHA256SUMS` por archivo ni una firma cosign por binario, así que la garantía es más débil que la del circuito actual: la atestación cubre el tarball del paquete, no cada fichero del payload, y `mr` no puede exigir `npm audit signatures` desde `mr update`.
- **`optionalDependencies`:** npm marca como `inert` la dependencia opcional cuya `os`/`cpu`/`libc` no coincide y no la instala, ignorando `--force` y `--engine-strict`. Con una sola plataforma, la instalación en macOS termina en éxito sin binario: el launcher tiene que fallar cerrado con un mensaje explícito.
- **`postinstall`:** los scripts de ciclo de vida de las dependencias solo se ejecutan si `ignoreScripts` es falso. Con `--ignore-scripts`, el canal deja de instalar el binario sin avisar.

## GitHub App y OIDC de flota

- **No existe** una GitHub App de flota instalada: la lista de instalaciones de la organización no incluye ninguna app propia de CI o release. `release-please` sigue bloqueado por ese prerrequisito humano.
- **No es un prerrequisito para npm.** Trusted publishing usa la identidad OIDC de GitHub Actions (`id-token: write`) y la configuración del paquete en npmjs.com; no consume tokens de una GitHub App.
- **Sí faltan**, si algún día se adopta el canal: una cuenta npm con 2FA y, si se prefiere nombre con scope, una organización npm. No se pudo comprobar su existencia sin credenciales; se trata como prerrequisito humano.

## Recomendación

**No adoptar npm ahora. No adoptar el tap de Homebrew. Adoptar AUR después, como canal secundario de bajo coste.**

Motivos, en orden de peso:

1. **El cuello de botella es la matriz de plataformas, no el registro.** Hoy solo existe `linux-x64-musl`. npm sirve sobre todo a usuarios de macOS y Windows; sin esos binarios, el canal entrega poco y añade un hueco silencioso (C1 y C3).
2. **La verificación actual es más fuerte que la de npm** (`SHA256SUMS`, cosign y SBOM por artefacto frente a la atestación del tarball) y `mr update` ya la exige. Cambiar de canal debilita la garantía o duplica la lógica (C2).
3. **npm no es «un job más»:** exige un launcher JS nuevo, paquetes por plataforma en lockstep con la versión del producto, ampliar `release_coherence.py` y añadir un canal a `release.rs`. Es un componente de distribución nuevo (C5).
4. **Riesgos concretos y baratos de evitar:** el nombre `machineroom` está libre (typosquatting) y el binario `mr` ya lo publica un paquete npm ajeno, lo que puede pisar el enlace global (C6).
5. **AUR es el mejor coste-beneficio cuando haya hueco:** la receta existe y solo falta cuenta, clave y una lane que ejecute `makepkg`. Es el canal natural para el único binario que se publica hoy.
6. **Homebrew no tiene destinatario:** sin binario macOS, una fórmula solo serviría en Linux, donde ya están GitHub Releases y AUR.

**Disparadores para reabrir npm** (todos, no uno):

- Existe binario para `darwin-arm64` y `darwin-x64`, además de `linux-x64`.
- Al menos dos plataformas tienen e2e de instalación propio, al estilo de la matriz de [#175](https://github.com/Soluciones-Alexendros/machineroom/issues/175).
- ADR aceptado, cuenta npm con 2FA y trusted publisher configurado con caducidad controlada.
- `mr` tiene canal npm en `install`/`update` con verificación equivalente a la actual, no solo `npm i -g`.

## Coste estimado

| Opción                        | Implementación                                                               | Por release                                               | Recurrente                                             |
| ----------------------------- | ---------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------ |
| B. npm `optionalDependencies` | ~1 jornada (launcher, generación de paquetes, job, e2e por plataforma).      | +2–4 min de runner (sin coste monetario en repo público). | ~15 min/release y un paquete más por plataforma nueva. |
| C. npm `postinstall`          | ~media jornada menos de código nuevo, pero postura peor.                     | +2–4 min de runner.                                       | Soporte de proxies, espejos e `--ignore-scripts`.      |
| D. AUR                        | ~2–4 h la primera vez (cuenta, clave SSH, publicar `PKGBUILD` y `.SRCINFO`). | 0 si es manual; +1 min si se automatiza.                  | ~10–15 min/release manual; añadir lane `makepkg`.      |
| E. Homebrew tap               | ~4–6 h (repo, fórmula, actualización).                                       | +1 min.                                                   | Cobertura nula hasta que exista binario macOS.         |

## Qué cambiaría en el circuito de release

- **npm (si se adopta después):** un job `publish-npm` después de `provenance` que consume el archivo ya verificado en lugar de reconstruirlo; paquetes de distribución fuera del manifiesto raíz (la raíz sigue `private`); versiones de los paquetes npm en lockstep validadas por `release_coherence.py`; una fase nueva en [release.md](../release.md); `post-release-smoke` con `npm i -g`, `npm audit signatures` y `mr doctor`; y un canal `npm` en `runtime/src/release.rs`.
- **AUR:** publicar lo que ya genera `render-release-recipe.sh` y añadir una lane que ejecute `makepkg --verifysource` y `makepkg` sobre el archivo de la release, hoy sin cobertura.
- **Homebrew:** repo `homebrew-tap` y fórmula con `sha256`; el circuito de este repositorio no cambia más allá de documentar la URL.

## Riesgos

| Riesgo                                                           | Dónde pega                                  | Mitigación                                                                   |
| ---------------------------------------------------------------- | ------------------------------------------- | ---------------------------------------------------------------------------- |
| Typosquatting de `machineroom` al seguir libre.                  | Usuarios que instalan el nombre equivocado. | Reservar el nombre cuando se decida el canal; no antes.                      |
| Colisión del `bin` `mr` con un paquete npm ajeno.                | Instalación global.                         | Nombre de paquete distinto del nombre de binario, o binario con prefijo.     |
| Atestación más débil en npm.                                     | Confianza del usuario y de `mr update`.     | Mantener `SHA256SUMS` y cosign en la release; el canal npm no los sustituye. |
| Instalación silenciosa sin binario en plataformas no publicadas. | macOS y Windows.                            | Fallar cerrado en el launcher con un mensaje que indique el canal correcto.  |
| Rotura con `--ignore-scripts`.                                   | Cualquier usuario endurecido.               | Descartar `postinstall`; usar `optionalDependencies`.                        |
| Receta AUR sin CI.                                               | Publicación de un paquete que no compila.   | Añadir lane `makepkg` antes de publicar en AUR.                              |

## Qué falta para decidir

- Un ADR que registre la decisión; el issue pide ADR antes de implementar.
- Confirmar si habrá binarios macOS y arm64: es lo que decide el valor real de npm.
- Cuenta npm con 2FA (y organización, si se prefiere scope) y trusted publisher; prerrequisito humano.
- Cuenta AUR y decisión sobre la custodia de la clave, que hoy no existe en el circuito.
- Demanda por plataforma: no se mide. `mr doctor` no envía telemetría y no hay datos de instalaciones por sistema operativo.

## Fuentes

- Context7 (`/websites/npmjs`): trusted publishing (versiones mínimas, runners en la nube, límite de 10 trusted publishers, caducidad de 2 días, configuración por repositorio y workflow), provenance automática, staged publishing y `npm audit signatures`.
- Context7 (`/npm/cli`): `EPRIVATE`, `ignore-scripts` y el marcado `inert` de `optionalDependencies` por `os`/`cpu`/`libc` en Arborist, y la opción `provenance` de `libnpmpublish`.
- Context7 (`/websites/github_en_actions`): runners estándar gratuitos e ilimitados en repositorios públicos.
- Consultas directas: `npm view` y el registro público (404 de `machineroom` y `@soluciones-alexendros/machineroom`), `npm view mr bin`, `npm view @opencode/cli optionalDependencies`, RPC v5 de AUR, `gh release view v11.2.1`, `gh api` de instalaciones y repositorios de la organización.
- Internos: [release.md](../release.md), [ci.md](../ci.md), [ADR-0014](../architecture/decisions/ADR-0014-release-please-y-packaging-por-stack.md), `package.json`, `runtime/Cargo.toml`, `.github/workflows/release.yml` y `packaging/arch/`.

## Decisión

Registrada en [ADR-0030](../architecture/decisions/ADR-0030-canal-distribucion-github-releases.md): GitHub Releases es el único canal en v11; npm y Homebrew no se adoptan, AUR queda para después de cumplir los disparadores.
