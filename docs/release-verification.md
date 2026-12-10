# Release verification

One verifier authenticates every installation path. It lives in
`runtime/src/release.rs` and `mr validate --release` calls it through
`machineroom_runtime::validate_release`, so the CLI, `mr install` and
`scripts/bootstrap.sh` cannot drift.

## Paths

| Path                          | Entry point                                                       |
| ----------------------------- | ----------------------------------------------------------------- |
| Downloaded release            | `release::install` → `release::verify` during `fetch`             |
| `mr install --source DIR`     | `release::verify(&DIR)` before any activation state is created    |
| `mr validate --release DIR`   | `validate_release` → `release::verify(&DIR)`                      |
| `mr validate --release FILE`  | `release::verify` authenticates and inspects the archive in a tmp |
| `scripts/bootstrap.sh`        | `"$PACKAGE/bin/mr" validate --release "$PACKAGE"` (native lane)   |

`release::verify` dispatches on the path type:

- **Directory** — checks the payload against `machineroom.lock`. When the release tree
  was unpacked next to its `machineroom-<version>.tar.gz` and `SHA256SUMS` (the bootstrap
  layout), it also authenticates the artifact.
- **File** — requires `SHA256SUMS` next to the archive, verifies the digest, runs
  `gh attestation verify`, unpacks into a temporary directory and validates the payload.

## Fail-closed sequence

Before `release::install` opens the activation store or allocates a slot:

1. The archive is a regular file within the size limit.
2. `SHA256SUMS` lists the artifact exactly once (missing, duplicated or malformed entries
   are errors) and the computed SHA-256 matches.
3. `gh attestation verify <archive> -R <repo>` succeeds.
4. The unpacked payload matches every `machineroom.lock` entry (mode and SHA-256) with no
   extra or missing files.

Validation failures return before `open_store`/`new_slot`, so a rejected release leaves no
`current`, no home alias and no `.activation-*` slot behind. The download temporary
directory is a `tempfile` that is dropped on every error path.

## Recorded evidence

`.runtime-manifest.json` gains a `verified` block:

```json
{
  "verified": {
    "source": "release",
    "archive_sha256": "…",
    "attestation": "gh-attestation-verify",
    "inventory_sha256": "…",
    "at": "2026-12-10T12:00:00Z"
  }
}
```

- `source` is `release` (authenticated archive) or `local` (`--source` checkout).
- `archive_sha256` and `attestation` are present only for authenticated archives.
- `inventory_sha256` is the digest of the installed `machineroom.lock`, written into the
  runtime so `mr doctor --fast` can revalidate the payload offline.
- `at` is UTC ISO-8601.

Old manifests without `verified` remain valid: the block is optional and `doctor_fast`
only performs the inventory cross-check when it is present.

`doctor_fast` always recomputes the runtime digest. When `verified.archive_sha256` exists
it additionally requires an installed inventory, compares its digest with
`verified.inventory_sha256` and revalidates every installed file against
`machineroom.lock`, reporting an explicit error on any mismatch.

## Injecting `gh` in tests

`gh` is resolved from `MR_GH_BIN` when set and from `PATH` otherwise. `runtime/tests/verify.rs`
points `MR_GH_BIN` at a shell fixture that copies the local archive and `SHA256SUMS`,
records each attestation call and exits non-zero when `APPROVED` is not `true`. No test
needs network access or a real GitHub CLI.

## Legacy fixtures

`scripts/bootstrap.sh` keeps the shell checksum/attestation path for development fixtures
that predate the Rust binary (`bin/mr` absent). There is no Rust verifier to delegate to in
that lane; production releases always take the native path.
