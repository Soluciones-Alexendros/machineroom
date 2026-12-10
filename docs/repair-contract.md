# Contrato de autorreparación del runtime (`mr diagnose` / `mr repair` / `mr verify`)

Contrato de la fase M6 (#165) del plan v11.0. Cubre el manifiesto de instalación
con digest por archivo, los estados de diagnóstico, las garantías de
no-destrucción y los códigos de salida. El objetivo es que una instalación se
pueda auditar y restaurar sin volver a instalar el producto y sin tocar la
configuración del operador.

## 1. Ámbito

- **Runtime instalado:** árbol materializado por `mr install` / `mr update`
  (`${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`, o `--runtime DIR`).
  `$HOME/.machineroom` es un alias de compatibilidad.
- **Payload de release:** directorio verificado (`--source DIR`) del que se
  restauran los archivos. Sin `--source`, `diagnose` y `verify` solo comparan el
  disco contra el manifiesto; `repair` queda bloqueado.
- **Fuera de ámbito:** enlaces de arnés (los gobierna el instalador y, desde M11,
  los adaptadores nativos) y los datos de usuario.

### Garantías de no-destrucción

`mr repair`:

1. solo escribe rutas relativas listadas en `files` del manifiesto del runtime
   instalado; rechaza rutas absolutas, `..`, enlaces simbólicos como destino
   final (los desenlaza, nunca los sigue) y cualquier escritura fuera del runtime;
2. **nunca** modifica `~/.machineroom` como configuración del usuario, ni
   `.machineroom/project.yaml`, `.machineroom/status.yaml` u otro estado del
   proyecto;
3. **nunca** borra archivos no registrados (`untracked`): solo los informa;
4. `--dry-run` no crea ni modifica ningún archivo, directorio, temporal o
   manifiesto (tampoco el directorio de activación ni el `lock`);
5. es idempotente: una segunda ejecución sobre un runtime sano no escribe nada y
   devuelve `0`.

## 2. Manifiesto de instalación

`mr install` / `mr update` escriben en el runtime `.runtime-manifest.json` con un
bloque `files` por archivo:

```json
{
  "schema_version": 1,
  "version": "11.0.0",
  "digest": "<sha256 global del payload, excluyendo el manifiesto>",
  "origin": "release:11.0.0",
  "source": "release:11.0.0",
  "operator_bundle": "<fingerprint opcional>",
  "files": {
    "package.json": { "sha256": "<64 hex>", "mode": 420 },
    "skills/rol-back/SKILL.md": { "sha256": "<64 hex>", "mode": 420 },
    ".cursor/hooks.json": { "sha256": "<64 hex>", "mode": 420 }
  }
}
```

- `mode` es el modo Unix completo en decimal (`420` = `0o644`, `493` = `0o755`).
  Se compara con `st_mode & 0o7777`.
- `files` **excluye** `.runtime-manifest.json`; así `digest` (calculado sin el
  manifiesto) sigue siendo estable cuando `repair` reescribe el manifiesto.
- Las rutas son relativas, con `/` y UTF-8.
- `machineroom.lock` (inventario instalado de M3) se registra como un archivo
  más, pero es **generado**: `repair` lo reconstruye desde los archivos
  registrados y actualiza `verified.inventory_sha256`. Se excluye de la
  comparación manifiesto ↔ payload porque su contenido instalado difiere del
  lock de la release.
- `.cursor/hooks.json` se registra con el digest **post-reescritura** (el
  instalador convierte los comandos de hooks en rutas absolutas). Es el único
  archivo exento de la comparación manifiesto ↔ payload; `repair` lo reescribe
  con `absolute_hooks` después de copiarlo.

### Compatibilidad

- Manifiestos antiguos sin `files` se consideran **degradados**: `diagnose` y
  `verify` devuelven `not_run` (exit `3`) con el motivo
  `runtime manifest has no per-file digests ...`; `repair` no inventa un fallo
  ni reescribe nada. Reinstalar (`mr install` / `mr update`) habilita la
  reparación.
- Manifiesto ausente o con `schema_version` distinto de `1`: `not_run` (exit `3`).
- La verificación del payload usa el verificador único `release::verify` (M3) y
  el `machineroom.lock` para obtener el digest esperado de cada archivo. Una
  release sin inventario verificable bloquea `repair` (exit `3`), porque no hay
  bytes de confianza que restaurar.

## 3. Semántica

### `mr diagnose`

Compara, por archivo registrado:

| Estado       | Significado                                                       |
| ------------ | ----------------------------------------------------------------- |
| `ok`         | Existe, es regular, digest y modo coinciden con el manifiesto.    |
| `missing`    | La ruta registrada no existe.                                     |
| `corrupt`    | Existe pero no es un archivo regular, o el digest no coincide.    |
| `mode_drift` | Digest correcto y modo distinto (`st_mode & 0o7777`).             |
| `untracked`  | Archivo en disco que no está en `files`. **No falla** (advisory). |

Además:

- `payload`: si se pasa `--source`, se valida el inventario de release y se
  compara cada digest del manifiesto con el payload
  (`matches: true|false`, `mismatched`). Una diferencia bloquea `repair`
  (exit `3`) para no restaurar bytes de otra release.
- `harnesses`: estado informativo de los enlaces de cada arnés solicitado
  (`ok`, `drift`, `not_run`). Es advisory (`advisory: true`) y no altera el
  código de salida; el relink pertenece a M11.
- `version`: versión registrada en el manifiesto.

`outcome`: `pass` (sin desviaciones reparables ni desajuste de payload), `fail`
(alguna entrada `missing|corrupt|mode_drift` o payload que no coincide),
`not_run` (manifiesto ausente, ilegible, sin `files` o esquema no soportado).

### `mr repair`

1. Ejecuta el mismo diagnóstico.
2. Si no hay desviaciones, devuelve `ok` sin escribir nada.
3. Si hay `missing|corrupt|mode_drift`, exige `--source` verificado y un payload
   que coincida con el manifiesto. En caso contrario: `blocked` (exit `3`), sin
   escrituras.
4. Con `--dry-run`: informa `status: simulated` y `planned: [rutas]`, no escribe
   nada y devuelve `1` si había desviaciones (señal de que hay trabajo).
5. Si no es dry-run: toma el `lock` de activación, re-diagnostica, copia solo las
   entradas desviadas desde el payload (padre creado con `create_dir_all`,
   escritura `O_NOFOLLOW`, modo del payload, `fsync` de archivo y directorio),
   reescribe `hooks.json` si aplica, regenera `machineroom.lock` si estaba
   desviado (manteniendo `verified.inventory_sha256` coherente), actualiza los
   `sha256`/`mode` en `files`, recalcula `digest` y escribe el manifiesto de
   forma atómica (temporal + `rename` + `fsync`).
6. Post-valida y devuelve `0` solo si el estado final es limpio.

### `mr verify`

Postvalidación: mismo diagnóstico con `command: "verify"` y `status`
`ok|failed|not_run`. Exit `0` únicamente si `diagnose` sale limpio; pensado para
CI/bootstrap y para encadenar tras `repair`.

## 4. Interfaz

```text
mr diagnose [--repo DIR] [--harness all|grok-build|codex|opencode]
            [--source DIR] [--runtime DIR] [--json]
mr repair   [--repo DIR] [--harness all|grok-build|codex|opencode]
            [--source DIR] [--runtime DIR] [--dry-run] [--json]
mr verify   [--repo DIR] [--harness all|grok-build|codex|opencode]
            [--source DIR] [--runtime DIR] [--json]
```

- `--runtime DIR`: runtime instalado. Por defecto, `current` bajo
  `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom` si tiene manifiesto; si no,
  `$HOME/.machineroom`.
- `--repo DIR`: raíz del proyecto para inspeccionar enlaces de arnés (por defecto
  el directorio actual).
- `--harness`: limita el informe de enlaces; no modifica el diagnóstico de
  archivos. Valor inválido: exit `2`.
- `--dry-run`: solo `repair`. En `diagnose`/`verify` es error de uso (exit `2`).
- `--json`: salida JSON; sin él, resumen legible.

### Códigos de salida

| Código | Significado                                                                                                    |
| ------ | -------------------------------------------------------------------------------------------------------------- |
| `0`    | Limpio / reparado y post-validado.                                                                             |
| `1`    | Desviación (`diagnose`/`verify`) o reparación que no queda limpia.                                             |
| `2`    | Uso incorrecto (flag desconocido, valor inválido, `--dry-run` fuera de `repair`).                              |
| `3`    | `not_run` / bloqueado (manifiesto degradado o ausente, sin payload verificado, payload que no coincide, lock). |

## 5. Esquema JSON

Todas las salidas llevan `schema_version: 1`:

```json
{
  "schema_version": 1,
  "command": "diagnose|repair|verify",
  "outcome": "pass|fail|not_run",
  "status": "ok|failed|not_run|simulated|blocked",
  "runtime": "/abs/runtime",
  "version": "11.0.0",
  "manifest": {
    "path": "/abs/runtime/.runtime-manifest.json",
    "schema_version": 1,
    "per_file": true
  },
  "payload": {
    "source": "/abs/source",
    "verified": true,
    "files": 120,
    "matches": true
  },
  "files": [
    {
      "path": "skills/x/SKILL.md",
      "status": "corrupt",
      "expected": "<sha256>",
      "observed": "<sha256>",
      "mode": 420,
      "observed_mode": 420
    },
    { "path": "skills/y/SKILL.md", "status": "ok" },
    { "path": "notes.txt", "status": "untracked" }
  ],
  "summary": {
    "total": 120,
    "ok": 118,
    "missing": 1,
    "corrupt": 1,
    "mode_drift": 0,
    "untracked": 1
  },
  "harnesses": {
    "grok-build": {
      "status": "ok|drift|not_run",
      "target": "/abs/repo/.cursor",
      "manifest": ".machineroom-install-manifest.json",
      "checked": 18,
      "advisory": true,
      "deviations": []
    }
  },
  "dry_run": false,
  "reason": null
}
```

- `files` incluye **todas** las entradas registradas (orden alfabético) y los
  `untracked`; los campos `observed`/`observed_mode` solo aparecen cuando se
  conocen.
- `repair` añade `repaired: [{path, action: "restored"}]` o, en dry-run,
  `planned: [path]`.
- `reason` explica `not_run`/`blocked`; `status` distingue reparación de
  diagnóstico cuando `outcome` no basta.

## 6. Evidencia de aceptación

- `runtime/tests/repair.rs`:
  - corromper `skills/example/SKILL.md` → `corrupt` (exit `1`) → `repair` lo
    restaura → `verify` exit `0`;
  - borrar un archivo → `missing` → `repair` lo repone;
  - `repair --dry-run` deja idénticos bytes, modos y mtimes de todo el árbol;
  - `.machineroom/project.yaml` y `status.yaml` del repo objetivo quedan
    intactos (bytes y mtimes);
  - manifiesto sin `files` → `not_run` (exit `3`) con motivo, sin fallo inventado.
- Manifiesto por archivo verificado en la instalación real (`runtime`,
  `digest`, `files`, modos decimales).
