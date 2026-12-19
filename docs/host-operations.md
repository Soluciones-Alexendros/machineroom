# Operaciones de host nativas

Contrato de las operaciones `mutate-host` que `mr` ejecuta sin delegar en scripts de
skill. El registro canónico es `tools/execution/registry.yaml`; la implementación vive en
`runtime/src/registered/operator/`.

## Contrato de ejecución

Toda operación `operator-host` con `effect: mutate-host` sigue este orden y falla cerrada:

1. **Plan y digest.** `mr run OPERACION --repo DIR --params -` calcula un `plan_digest`
   SHA-256 sobre operación, destino, parámetros, efecto, alcance y timeout. El digest se
   devuelve en la respuesta `blocked`.
2. **Aprobación.** El `plan_digest` no es consentimiento: se publica en la respuesta
   `blocked` y cualquiera puede leerlo. La aprobación es
   `MR_OPERATOR_APPROVAL = HMAC-SHA256(clave, plan_digest)` en hexadecimal, con la clave
   del operador en `${XDG_CONFIG_HOME:-$HOME/.config}/machineroom/approval.key` (modo 0600,
   al menos 32 bytes). Sin clave, con modo abierto o con un token que no corresponde al
   digest, la operación no se ejecuta (exit 3). Los tokens débiles (`true`, `1`, `yes`,
   `approved`, vacío) nunca cuentan. En terminal interactiva se exige teclear el id exacto.
   El shell gate deniega cualquier comando que mencione `approval.key`. La clave debe ser
   tuya, no un enlace simbólico, y medir entre 32 y 4096 bytes. `mr plan-operation
OPERACION` informa `approval_key` (`configured`, `missing` o `unusable`) para comprobar
   la configuración sin leer la clave.

   Crear la clave (una vez):

   ```sh
   install -d -m 0700 "${XDG_CONFIG_HOME:-$HOME/.config}/machineroom"
   head -c 32 /dev/urandom > "${XDG_CONFIG_HOME:-$HOME/.config}/machineroom/approval.key"
   chmod 600 "${XDG_CONFIG_HOME:-$HOME/.config}/machineroom/approval.key"
   ```

   Calcular el token para un digest (lo hace el operador, no el agente):

   ```sh
   KEY="${XDG_CONFIG_HOME:-$HOME/.config}/machineroom/approval.key"
   HEX=$(od -An -tx1 -v "$KEY" | tr -d ' \n')
   printf %s "<digest>" | openssl dgst -sha256 -mac HMAC -macopt "hexkey:$HEX" | awk '{print $NF}'
   ```

3. **Ejecutor disponible.** Si no hay handler nativo, `mr run` devuelve `blocked` con
   `executor_available=false` y el motivo de `requires_real_host`.
4. **Snapshot.** Si el registro marca `snapshot_required: true`, el parámetro
   `snapshot_id` debe identificar un snapshot verificado (metadatos y digest del archivo)
   creado antes de la mutación.
5. **Alcance.** Cada ruta se declara explícitamente en los parámetros, se canonicaliza y
   debe quedar dentro de `MR_HOST_ROOT` (o `/` si no se inyecta). Nunca se sigue un
   symlink y el directorio raíz del alcance no puede ser el propio objetivo.
6. **Ejecución.** Los handlers no abren sockets ni invocan clientes remotos. El único
   binario externo es `systemctl` en `clean_needrestart`, resuelto por `PATH`.
7. **Evidencia.** Se escribe `.machineroom/evidence/<run_id>.json` con target, digests de
   entrada y salida, snapshot, resultado y verificaciones; `mr review OPERACION --repo DIR
--params -` con `{"run_id": "..."}` la revalida.

Códigos: `0` ejecutada, `3` bloqueada (aprobación, snapshot, alcance o motivo de host
real), `2` uso incorrecto.

## Confinamiento de fixtures

`MR_HOST_ROOT` es la frontera de rutas de todas las operaciones anteriores:

- Sin la variable, la raíz es `/` y el operador debe declarar el directorio exacto en los
  parámetros; el digest de aprobación liga esa ruta concreta.
- En tests, CI y ensayos se inyecta un directorio temporal; cualquier ruta fuera de él se
  rechaza antes de producir efecto con `escapes the approved host scope`.
- Las rutas son siempre absolutas y deben existir y canonicalizarse; no se aceptan
  enlaces simbólicos como objetivo ni se recorren durante la limpieza.

## Clasificación

| Operación             | Clase                     | Entorno                          | Efecto                                                                                                               |
| --------------------- | ------------------------- | -------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `clean_package_cache` | implementable             | `directory` inyectado            | Borra ficheros de caché más antiguos que `max_age_days` (7 por defecto).                                             |
| `clean_journal`       | implementable             | `directory` inyectado            | Borra `*.journal` antiguos y conserva siempre el más reciente.                                                       |
| `clean_orphans`       | implementable con límites | `database` + lista `orphans`     | Elimina solo los registros declarados; la base real del gestor de paquetes queda bloqueada con `requires_real_host`. |
| `clean_needrestart`   | implementable             | `report` inyectado + `systemctl` | Reinicia únicamente los servicios listados en el informe validado.                                                   |
| `update_firmware`     | requires_real_host        | —                                | Bloqueada: fwupd actúa sobre el firmware físico.                                                                     |
| `restore_snapshot`    | requires_real_host        | —                                | Bloqueada: reescribe sistemas de archivos del host.                                                                  |
| `apply_hardening`     | requires_real_host        | —                                | Bloqueada: cambia política y servicios de seguridad del host.                                                        |
| `install`             | requires_real_host        | —                                | Bloqueada: exige una transacción del gestor de paquetes de la distro.                                                |
| `clean_routine`       | compuesta, bloqueada      | —                                | No es ejecutor: cada paso se invoca por separado con su aprobación.                                                  |

Las operaciones `requires_real_host` y `clean_routine` permanecen `blocked` con
`executor_available=false`, motivo explícito en `detail`/`required_checks` y `not_run` en
CI; nunca se reportan como `pass`.

## Parámetros

| Operación             | Obligatorios                         | Opcionales                                |
| --------------------- | ------------------------------------ | ----------------------------------------- |
| `clean_package_cache` | `directory`, `snapshot_id`           | `max_age_days`, `dry_run`                 |
| `clean_journal`       | `directory`, `snapshot_id`           | `max_age_days`, `dry_run`                 |
| `clean_orphans`       | `database`, `orphans`, `snapshot_id` | `dry_run`                                 |
| `clean_needrestart`   | `report`, `snapshot_id`              | `restart` (por defecto `true`), `dry_run` |

`orphans` acepta hasta 256 nombres de paquete con `[a-z0-9@._+-]`, sin `.` inicial ni
separadores de ruta. `clean_needrestart` acepta hasta 128 unidades `*.service`; el
informe se limita a 1 MiB.

## Ejemplo

```sh
# 1. Plan (bloqueado: devuelve plan_digest)
mr run clean_package_cache --repo . --params - <<'JSON'
{"directory": "/var/cache/pacman/pkg", "max_age_days": 30}
JSON

# 2. Snapshot verificado previo
MR_OPERATOR_APPROVAL=<token-snapshot> mr run create_snapshot --repo . --params - <<'JSON'
{"snapshot_id": "snap-pre-cache", "sources": ["/var/cache/pacman/pkg"]}
JSON

# 3. Simulación y ejecución aprobadas
MR_OPERATOR_APPROVAL=<token-dry> mr run clean_package_cache --repo . --params - <<'JSON'
{"directory": "/var/cache/pacman/pkg", "max_age_days": 30, "snapshot_id": "snap-pre-cache", "dry_run": true}
JSON

# 4. Revisión de evidencia
mr review clean_package_cache --repo . --params - <<'JSON'
{"run_id": "<run_id>"}
JSON
```

## Pruebas

`runtime/tests/operator_host.rs` cubre, sobre fixtures con `MR_HOST_ROOT`:

- aprobación ausente y digest incorrecto no producen efecto;
- snapshot obligatorio antes de mutar;
- rechazo de rutas fuera del alcance y del propio directorio raíz;
- `dry_run` sin efecto;
- ejecución real sobre el fixture (caché, journal, base de paquetes y `systemctl` falso);
- evidencia verificable con `mr review`;
- `blocked` con `requires_real_host` para firmware, hardening, restauración, instalación
  y la rutina compuesta.

`runtime/tests/operator_preflight.rs` fija `executor_available` y el motivo reportado por
`mr plan-operation` (exit 3). La matriz de paridad con el núcleo anterior se mantiene en
`docs/architecture/mr-core-parity.md`.

## Alcance del aislamiento

- `mr run` de operaciones registradas, `init` y las recetas de toolchain se ejecutan dentro
  de bubblewrap, Landlock y un scope cgroup (`runtime/src/sandbox.rs`).
- El ejecutor de planes (`mr run PLAN`) lanza el agente con su propio `--sandbox enabled`
  (`runtime/src/plan_run.rs`). `mr` no envuelve ese proceso en bubblewrap: el aislamiento
  depende del CLI externo. Para un control del host, usa `run_registered`.
- El gate de shell (`extensions/machineroom/deny-list.json`) es una barrera adicional. Solo
  evalúa los comandos que coinciden con su `matcher`; no sustituye al sandbox.
