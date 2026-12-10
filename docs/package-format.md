# Formato de artefacto de skills (`mr package`)

### Propósito

Contrato del empaquetado de skills del monolito Rust (M10, issue #169). Cada skill de
`skills/<name>/` se publica como un archivo `.tar.gz` reproducible con digest canónico y un
manifiesto agregado. **M11 (#170) consume este formato**: los adaptadores nativos de arnés
materializan estos paquetes en el destino en lugar de enlazar el checkout.

Esta fase solo construye el formato y el comando que produce los artefactos. La aceptación
funcional completa de #169 —«`mr install` no crea symlinks», digest verificable con
`mr doctor`, desinstalación sin restos— se mide al cerrar M11, cuando la instalación y el
manifiesto de instalación consuman estas APIs.

## Comando

```bash
mr package --root DIR --out DIR [--json] [--check]
```

| Flag      | Efecto                                                                              |
| --------- | ----------------------------------------------------------------------------------- |
| `--root`  | Checkout con `skills/`. Por defecto, el directorio actual.                          |
| `--out`   | Directorio de artefactos. Se crea si falta (salvo con `--check`).                   |
| `--check` | Deriva los artefactos y **no escribe nada**; falla si `--out` difiere del catálogo. |
| `--json`  | Reporte JSON en stdout; sin él, líneas humanas y errores en stderr.                 |

Salida (`--json`): `schema_version`, `outcome` (`pass`/`fail`), `skills` (número), `out` y
`generated_from` al escribir; `packages[]` con `name`, `version`, `archive`,
`archive_sha256` y `digest`. En `--check` se añade `errors[]` y no se emite `packages[]`.

Código de salida: `0` cuando `outcome=pass`; `1` en deriva o error de catálogo; `2` en uso
incorrecto.

## Disposición en disco

```text
<out>/
├── skills/
│   ├── <name>-<version>.tar.gz
│   └── ...
└── skills-packages.json
```

- Directorio de artefactos: `skills/`, relativo a `--out`.
- Nombre de archivo: `<name>-<version>.tar.gz`, con la versión de
  `skills/<name>/SKILL.md` (`metadata.version`).
- Entradas del tar siempre bajo el prefijo `<name>/` (`<name>/SKILL.md`,
  `<name>/references/...`), de modo que extraer en el directorio de skills produce
  `<destino>/<name>/...` sin colisiones entre skills.
- Los archivos obsoletos de versiones anteriores no se podan: el instalador decide qué
  materializar. `--check` tampoco falla por artefactos extra.

## Esquema de `skills-packages.json`

```json
{
  "schema_version": 1,
  "generated_from": "<commit git o cadena vacía>",
  "skills": [
    {
      "name": "role-back",
      "version": "8.0.0",
      "archive": "skills/role-back-8.0.0.tar.gz",
      "archive_sha256": "<sha256 del .tar.gz>",
      "digest": "<digest canónico del paquete>",
      "files": [{ "path": "SKILL.md", "sha256": "<sha256>", "mode": 420 }]
    }
  ]
}
```

- `schema_version`: entero, hoy `1`. Un manifiesto con otro valor no es compatible.
- `generated_from`: commit del checkout cuando `git rev-parse HEAD` funciona; si no,
  cadena vacía. Es informativo y **no** forma parte del digest ni de la comparación de
  `--check`, para que un commit nuevo no cuente como deriva.
- `skills[]`: ordenado por `name` (orden de bytes). Cada entrada lleva su inventario de
  ficheros ordenado por `path`.
- `archive`: ruta relativa a `--out`, con separador `/`.
- `mode`: bits de permiso unix (`0o777`), en decimal (p. ej. `420` = `0644`,
  `493` = `0755`).
- `digest` y `archive_sha256`: sha256 en minúsculas, 64 caracteres hex.

## Alcance del paquete

Se empaqueta `SKILL.md` más los subárboles existentes de `references/`, `scripts/` y
`evals/`. No se empaquetan `vendor/` ni `tests/` (no son payload de instalación). En ningún
nivel se empaquetan residuos: la regla `residue` de `runtime/src/packages.rs` replica
`tools/skill-index/generate.py::is_residue` — `__pycache__`, `.pytest_cache`, `.archivado*`,
`*.pyc`, `*.log`, `*.tmp`, `*.bak`, `clean-routine-*.json`, `audit-quick-*.json` y
`proteccion-*.{json,zip}` — para que un artefacto generado por `run-validation.sh` no cambie
el paquete ni el `skills/registry.yaml` commiteado. El descubrimiento de skills reutiliza la
misma regla del catálogo (`doctor::skills`): solo cuenta un directorio de `skills/` que
contenga `SKILL.md`; cualquier otra entrada de `skills/` es residuo y se ignora.

El registro commiteado `skills/registry.yaml` (M8) inventaría el árbol completo con el modo
en forma git (`100644`/`100755`) y sirve a la deriva de catálogo de `mr doctor`; el paquete
usa el subconjunto instalable y el modo unix decimal. Ambos derivan de `SKILL.md` como única
fuente de nombre y versión.

## Garantías

1. **Determinismo.** Dos ejecuciones sobre el mismo contenido producen bytes idénticos:
   entradas tar ordenadas por `path`, `mtime=0`, `uid=gid=0`, usuario/grupo vacíos y gzip
   sin nombre ni marca de tiempo. No depende de la ruta absoluta, del `umask` ni del
   sistema.
2. **Digest canónico.** `digest(package)` es sha256 sobre
   `machineroom-skill-package\0<name>\0<version>\0` seguido, por cada fichero ordenado, de
   `<path>\0<mode>\0<sha256>\n`. No incluye `schema_version`, `generated_from` ni el
   archivo: identifica el contenido lógico del paquete.
3. **Sin symlinks ni ficheros especiales.** Un symlink en el `SKILL.md`, en un subárbol
   empaquetado o en un subdirectorio raíz (`references/`, `scripts/`, `evals/`) aborta el
   empaquetado con error explícito. Dispositivos, FIFOs y sockets también se rechazan. El
   tar resultante solo contiene entradas regulares.
4. **Límites.** Los mismos del payload de release (`release.rs`): 100 MiB y 10 000
   entradas por skill. Superarlos es error, nunca truncamiento silencioso.
5. **Fail-closed.** `--check` compara byte a byte cada archivo y el manifiesto (ignorando
   `generated_from`). Un archivo ausente, un byte distinto o un JSON inválido fallan sin
   escribir; nunca repara en caliente.

## Integración con la validación

`mr package --check` **no** se integra en `run-validation.sh` todavía, por dos motivos:
(i) el gate no compila el binario `mr`, así que exigiría un `cargo run` adicional en cada
validación; (ii) los artefactos aún no se commitean, por lo que el check solo podría fallar
por ausencia. Cuando M11 conecte los paquetes al flujo de instalación/publicación y existan
artefactos versionados, el check entrará en el pipeline Rust como paso barato de deriva.

## Referencias

- `runtime/src/packages.rs` — `build`, `digest`, `archive`, `write`, `check`.
- `runtime/tests/packages.rs` — reproducibilidad, digest, modos, rechazo de symlink y
  deriva de `--check`.
- `tasks/plan-v11-monolito-rust-mr.md` — M10 y M11.
