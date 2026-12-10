# Actualización, delta y migraciones versionadas

Incremento v11.0, fase M7 ([#166](https://github.com/Soluciones-Alexendros/machineroom/issues/166)).
Contrato del comando `mr update`, del bloque `update` del manifiesto y del registro de
migraciones de estado ([ADR-0028](architecture/decisions/ADR-0028-migraciones-estado-versionadas.md)).

## Canales

`mr update --channel stable|beta` resuelve la última release del repositorio configurado
(`MR_BOOTSTRAP_REPOSITORY`, por defecto `Soluciones-Alexendros/machineroom`).

| Canal    | Etiquetas aceptadas                               | Orden                      |
| -------- | ------------------------------------------------- | -------------------------- |
| `stable` | releases sin prerelease y sin draft (por defecto) | mayor SemVer               |
| `beta`   | releases con o sin prerelease, sin draft          | mayor SemVer (precedencia) |

Un canal desconocido es un error de uso: exit `2`. `mr update --version VERSION` fija la
versión objetivo sin consultar el canal.

## Modos

| Modo      | Efecto                                                                                                            |
| --------- | ----------------------------------------------------------------------------------------------------------------- |
| `--check` | Descarga y verifica en un directorio temporal, informa `outcome: "checked"` y el delta. No escribe ni crea slots. |
| `--apply` | Modo por defecto. Instala, migra el estado del proyecto y postvalida.                                             |
| `--auto`  | Como `--apply`, pero solo dentro de `--maintenance-window HH:MM-HH:MM` (hora local).                              |

- `--check`, `--apply` y `--auto` son mutuamente excluyentes (exit `2`).
- `--maintenance-window` exige `--auto` (exit `2`). Sin ventana, `--auto` siempre aplica.
- La ventana es local (`localtime`), con inicio inclusivo y fin exclusivo. Si el inicio es
  posterior al fin, cruza medianoche. Inicio igual a fin significa «siempre abierta».
- Fuera de la ventana el comando sale `0` con `outcome: "deferred"` y no escribe nada.
- Si la versión instalada ya es la objetivo, sale `0` con `outcome: "up_to_date"` sin
  descargar ni activar nada.

## Delta por digest (decisión D2)

La release se descarga completa porque la atestación `gh attestation verify` y
`machineroom.lock` se verifican sobre el artefacto; no se usan parches binarios. El delta se
calcula comparando dos inventarios de digests por archivo:

1. inventario instalado: bloque `files` de `.runtime-manifest.json` si existe (M6) y, si no,
   `machineroom.lock` del runtime activo;
2. inventario destino: `machineroom.lock` de la release verificada.

El manifiesto final registra el bloque `update`:

```json
"update": {
  "from": "10.1.7",
  "to": "11.0.0",
  "downloaded_archive": true,
  "available": true,
  "installed_inventory": "manifest",
  "release_inventory": "lock",
  "added_files": ["skills/nueva/SKILL.md"],
  "changed_files": ["bin/mr"],
  "removed_files": ["skills/retirada/SKILL.md"],
  "unchanged_files": ["package.json"]
}
```

`downloaded_archive` es `true` cuando el artefacto se descargó de GitHub; el delta es
informativo y no implica descarga parcial. Si falta el inventario destino, `available` es
`false` y las listas quedan vacías (degradación a actualización completa). El bloque no
participa en el digest del runtime ni en la comparación de manifiestos equivalentes.

## Migraciones de estado

`runtime/src/migrations.rs` mantiene un registro ordenado. Cada entrada declara:

| Campo         | Significado                                                         |
| ------------- | ------------------------------------------------------------------- |
| `id`          | identificador estable, único y documentado                          |
| `file`        | fichero dentro de `<proyecto>/.machineroom`                         |
| `from_schema` | `schema_version` necesario para aplicar (`0` = clave ausente)       |
| `to_schema`   | `schema_version` resultante                                         |
| `apply`       | función idempotente que devuelve `applied`, `unchanged` o `skipped` |

Registro inicial:

| `id`               | Fichero        | Origen              | Destino |
| ------------------ | -------------- | ------------------- | ------- |
| `status-schema-2`  | `status.yaml`  | `1`                 | `2`     |
| `project-schema-1` | `project.yaml` | clave ausente (`0`) | `1`     |

`status-schema-2` conserva todos los campos guardados y completa los valores por defecto del
esquema 2 (los mismos que el lector añadía en memoria). `project-schema-1` inserta
`schema_version: 1` al principio del fichero y **no** reescribe el resto: comentarios, orden
y valores quedan byte a byte.

Ejecución:

- solo en `--apply`/`--auto`, cuando la actualización se aplica;
- en orden de registro, antes de la postvalidación (`mr doctor --fast` del runtime y lectura
  del `status.yaml` resultante);
- solo sobre `<cwd>/.machineroom`; nunca sobre `~/.machineroom` (si es un symlink o no
  existe, el informe devuelve `outcome: "skipped"`);
- un `schema_version` desconocido o superior no se reescribe: se informa como `skipped`.

Informe:

```json
"migrations": {
  "outcome": "pass",
  "applied": [
    {
      "id": "status-schema-2",
      "file": "status.yaml",
      "from_schema": 1,
      "to_schema": 2,
      "backup": "/ruta/.machineroom/status.yaml.bak"
    }
  ],
  "unchanged": [],
  "skipped": []
}
```

### Garantías y rollback

- **Copia previa obligatoria.** Antes de reescribir se guarda `<fichero>.bak` con los bytes
  originales. Si la escritura falla, el original queda intacto y el temporal se elimina; la
  actualización aborta con exit `1`.
- **Idempotencia.** Aplicar dos veces la misma migración produce el mismo contenido y la
  segunda pasada solo reporta `unchanged`.
- **Reversibilidad.** Para deshacer, restaurar el `.bak` sobre el fichero:
  `cp .machineroom/status.yaml.bak .machineroom/status.yaml`. El `mr rollback` restaura el
  runtime; el estado del proyecto se restaura con la copia.
- **Aislamiento.** Las migraciones no tocan binarios, manifiestos de instalación ni la
  configuración de usuario.

## Degradación

Actualizar a una versión menor que la instalada falla con exit `1` y el mensaje
`local runtime X is newer than latest release Y; use --version or --allow-downgrade`.
`--allow-downgrade` habilita la operación y el delta se calcula en sentido inverso.

## Códigos de salida

| Código | Situación                                                                   |
| ------ | --------------------------------------------------------------------------- |
| `0`    | `applied`, `checked`, `up_to_date` o `deferred`                             |
| `1`    | fallo de instalación/verificación, degradación sin flag o migración fallida |
| `2`    | uso inválido: canal, ventana, modos o flags mutuamente excluyentes          |

## Pruebas

`runtime/tests/update.rs` inyecta `gh` con `MR_GH_BIN` y publica releases locales:

- `--check` no escribe ni crea slots;
- `up_to_date` no descarga ni activa (sin atestación);
- delta de añadidos/cambiados/eliminados/sin cambios en el manifiesto;
- migración `status.yaml` 1 → 2 con `.bak` idempotente;
- degradación bloqueada sin flag y permitida con `--allow-downgrade`;
- `--auto` fuera de ventana → `deferred` sin escritura;
- `--channel beta` acepta prereleases con precedencia SemVer.
