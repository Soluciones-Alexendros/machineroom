#!/usr/bin/env bats
# Product scripts in scripts/ and packaging/arch, run from a copy in a fake repo.
load helpers

# --- check-structure.sh ---

@test "check-structure: this repo passes and a bad template root fails" {
  run -0 bash "$ROOT/scripts/check-structure.sh"
  has "check-structure: OK"
  run -1 bash "$ROOT/scripts/check-structure.sh" templates/none
  has "FALTA directorio de plantilla"
}

@test "check-structure: an empty canon lists what is missing" {
  copy_script scripts/check-structure.sh
  mkdir -p "$FAKE/templates/product" "$FAKE/.github/workflows" "$FAKE/docs"
  echo 'jobs:' > "$FAKE/.github/workflows/ci.yml"
  touch "$FAKE/.github/dependabot.yml"
  echo x > "$FAKE/docs/REUTILIZACION.md"
  run -1 bash "$FAKE/scripts/check-structure.sh"
  has "FALTA archivo: templates/product/README.md"
  has "FALTA directorio: stacks"
  has "FALTA job 'ci-gate'"
  has "FALTA name: ci-gate"
  has "PROHIBIDO: dependabot.yml"
  has "en docs/REUTILIZACION.md"
  has "FALLO"
}

# --- cursor-user-rule.sh ---

@test "cursor rule: prints it, copies it and rejects bad input" {
  copy_script scripts/cursor-user-rule.sh
  local script="$FAKE/scripts/cursor-user-rule.sh" rule="$FAKE/.cursor/rules/machineroom.mdc"
  link_tools bash cat head dirname
  run -0 isolated bash "$script" --help
  run -2 isolated bash "$script" --nope
  run -1 isolated bash "$script"
  has "missing"
  mkdir -p "$FAKE/.cursor/rules"
  echo 'no frontmatter' > "$rule"
  run -1 isolated bash "$script"
  has "no frontmatter"
  printf -- '---\nalwaysApply: true\n---\nbody\n' > "$rule"
  run -0 isolated bash "$script"
  [ "$output" = "$(cat "$rule")" ]
  run -3 isolated bash "$script" --copy
  has "wl-copy"
  stub wl-copy "/bin/cat > '$BATS_TEST_TMPDIR/clip'"
  run -0 isolated bash "$script" --copy
  cmp "$rule" "$BATS_TEST_TMPDIR/clip"
}

# --- preflight.sh ---

@test "preflight: lists every missing tool and never passes without them" {
  link_tools bash
  run -2 isolated bash "$ROOT/scripts/preflight.sh"
  has "uv —"
  has "cargo —"
  has "node —"
  has "gh —"
  local tool
  for tool in uv cargo node gh; do stub "$tool" ''; done
  run -0 isolated bash "$ROOT/scripts/preflight.sh"
  has "disponibles"
}

@test "preflight: the skip says it skipped" {
  link_tools bash
  MR_PREFLIGHT_SKIP=1 run -0 isolated bash "$ROOT/scripts/preflight.sh"
  has "skipped"
  lacks "disponibles"
}

# --- smoke.sh ---

runtime() {
  export HOME="$BATS_TEST_TMPDIR/home"
  local payload="$HOME/.machineroom" n
  mkdir -p "$payload"/{extensions/machineroom,.cursor/agents,.cursor/hooks,.cursor/rules,tools/execution}
  touch "$payload"/{package.json,.cursor/hooks.json,tools/execution/__init__.py,tools/execution/deny_list.py}
  for n in $(seq 18); do mkdir -p "$payload/skills/s$n"; done
  echo '{"version": "1.2.3"}' > "$payload/.runtime-manifest.json"
}

@test "smoke: a complete runtime passes" {
  runtime
  run -0 bash "$ROOT/scripts/smoke.sh"
  has "runtime 1.2.3 OK (18 skills)"
}

@test "smoke: each defect fails" {
  runtime
  rmdir "$HOME/.machineroom/skills/s1"
  run -1 bash "$ROOT/scripts/smoke.sh"
  has "found 17"
  rm "$HOME/.machineroom/package.json"
  run -1 bash "$ROOT/scripts/smoke.sh"
  has "missing package.json"
  echo '{' > "$HOME/.machineroom/.runtime-manifest.json"
  run -1 bash "$ROOT/scripts/smoke.sh"
  has "manifest unreadable"
  rm "$HOME/.machineroom/.runtime-manifest.json"
  run -1 bash "$ROOT/scripts/smoke.sh"
  has "manifest missing"
  rm -r "$HOME/.machineroom"
  run -1 bash "$ROOT/scripts/smoke.sh"
  has "runtime not found"
}

@test "smoke: a corrupt manifest alone is not OK" {
  runtime
  echo '{}' > "$HOME/.machineroom/.runtime-manifest.json"
  run -1 bash "$ROOT/scripts/smoke.sh"
  lacks "OK"
}

# --- coverage.sh ---

coverage_repo() {
  copy_script scripts/coverage.sh
  # Fake uv and cargo: a lane fails when its name is in $RED.
  stub uv 'case "$*" in
    *pytest*) [[ "$RED" != *python* ]] ;;
    *"coverage json"*) echo "{}" > "${!#}" ;;
    *ratchet*) exit "${RATCHET:-0}" ;;
  esac'
  stub cargo '[[ "$*" == *--version* ]] && exit "${NO_LLVM:-0}"
    lane=runtime; [[ "$*" == *src-tauri* ]] && lane=ui
    [[ "$RED" != *$lane* ]] && echo "{}" > "${!#}"'
  PATH="$BATS_TEST_TMPDIR/bin:$PATH"
}

@test "coverage: green lanes leave three reports" {
  coverage_repo
  RED="" run -0 bash "$FAKE/scripts/coverage.sh"
  ls "$FAKE"/.coverage-reports/{python,runtime,ui}.json
  RED="" run -0 bash "$FAKE/scripts/coverage.sh" --update
  called 'ratchet.*--update'
  run -2 bash "$FAKE/scripts/coverage.sh" --nope
}

@test "coverage: a red lane leaves no report, even with leftovers" {
  coverage_repo
  local lane
  mkdir -p "$FAKE/.coverage-reports"
  for lane in python runtime ui; do
    touch "$FAKE/.coverage-reports/$lane.json" "$FAKE/.coverage-reports/$lane.json.tmp"
    RED="$lane" run -3 bash "$FAKE/scripts/coverage.sh"
    has "$lane lane failed"
    [ ! -e "$FAKE/.coverage-reports/$lane.json" ]
  done
}

@test "coverage: missing llvm-cov is not a pass and the ratchet result wins" {
  coverage_repo
  RED="" NO_LLVM=1 run -3 bash "$FAKE/scripts/coverage.sh"
  has "cargo-llvm-cov missing"
  RED="" RATCHET=1 run -1 bash "$FAKE/scripts/coverage.sh"
}

# --- diagrams.sh ---

diagrams_repo() {
  copy_script scripts/diagrams.sh
  local dir="$FAKE/docs/architecture/diagrams"
  mkdir -p "$dir/sources"
  echo '{}' > "$dir/sources/a.json"
  echo '{}' > "$dir/sources/b.json"
  cat > "$dir/catalog.json" <<'JSON'
{"renderer": {"repo": "example/archify", "sha": "abc"}, "diagrams": [
  {"id": "a", "type": "flow", "source": "docs/architecture/diagrams/sources/a.json"},
  {"id": "b", "type": "flow", "source": "docs/architecture/diagrams/sources/b.json"}]}
JSON
  CATALOG="$dir/catalog.json"
  stub git 'case "$*" in
    *rev-parse*) echo "${HEAD_SHA:-abc}" ;;
    clone*) mkdir -p "${!#}/.git" "${!#}/archify/bin"; touch "${!#}/archify/bin/archify.mjs" ;;
  esac'
  # Reads stdin like a real CLI could: it must not swallow the entry list.
  stub node 'cat > /dev/null'
  PATH="$BATS_TEST_TMPDIR/bin:$PATH"
}

@test "diagrams: clones the pinned renderer and renders every entry" {
  diagrams_repo
  run -0 bash "$FAKE/scripts/diagrams.sh"
  has "a ok"
  has "b ok"
  called 'clone --quiet https://github.com/example/archify.git .cache/archify'
  called 'checkout --quiet abc'
}

@test "diagrams: a custom clone at another commit is never deleted" {
  diagrams_repo
  mkdir -p "$BATS_TEST_TMPDIR/mine/.git"
  touch "$BATS_TEST_TMPDIR/mine/work"
  HEAD_SHA=other ARCHIFY_DIR="$BATS_TEST_TMPDIR/mine" run -1 bash "$FAKE/scripts/diagrams.sh"
  has "no está en abc"
  [ -e "$BATS_TEST_TMPDIR/mine/work" ]
}

@test "diagrams: broken catalogs fail" {
  diagrams_repo
  echo '{}' > "$FAKE/docs/architecture/diagrams/sources/huerfano.json"
  run -1 bash "$FAKE/scripts/diagrams.sh"
  has "fuera del catálogo"
  rm "$FAKE/docs/architecture/diagrams/sources/b.json"
  run -1 bash "$FAKE/scripts/diagrams.sh"
  has "que no existe"
  : > "$CALLS"
  echo '{}' > "$CATALOG"
  run ! bash "$FAKE/scripts/diagrams.sh"
  [ ! -s "$CALLS" ]
  rm "$CATALOG"
  run -1 bash "$FAKE/scripts/diagrams.sh"
  has "falta docs/architecture/diagrams/catalog.json"
}

@test "diagrams: a renderer without its CLI or a failing render stops" {
  diagrams_repo
  mkdir -p "$FAKE/.cache/archify/.git"
  run -1 bash "$FAKE/scripts/diagrams.sh"
  has "falta el CLI"
  rm -r "$FAKE/.cache"
  stub node 'exit 1'
  run ! bash "$FAKE/scripts/diagrams.sh"
  lacks " ok"
}

# --- package-standalone-skill.sh ---

package_repo() {
  copy_script scripts/package-standalone-skill.sh
  PACKAGE="$FAKE/scripts/package-standalone-skill.sh"
  mkdir -p "$FAKE/tools/execution/tests" "$FAKE/skills/demo/references" "$FAKE/docs"
  touch "$FAKE/tools/execution/ops.py" "$FAKE/tools/execution/tests/test_ops.py"
  echo canon > "$FAKE/docs/it's.md"
  echo private > "$FAKE/private.md"
  echo "[a](../../docs/it's.md#x) [b](../../private.md) [c](https://example.com)" > "$FAKE/skills/demo/SKILL.md"
  OUT="$BATS_TEST_TMPDIR/out"
}

@test "package: rejects bad arguments" {
  package_repo
  run -0 bash "$PACKAGE" --help
  run -2 bash "$PACKAGE"
  has "--skill required"
  run -2 bash "$PACKAGE" --skill
  has "--skill needs a value"
  run -2 bash "$PACKAGE" --nope
  local name
  for name in ../demo /demo 'a b' 'a\b'; do
    run -2 bash "$PACKAGE" --skill "$name"
    has "invalid skill name"
  done
  run -1 bash "$PACKAGE" --skill none
  run -2 bash "$PACKAGE" --skill demo --dest relative
  touch "$OUT"
  run -1 bash "$PACKAGE" --skill demo --dest "$OUT"
  has "not a directory"
  rm "$OUT"
  mkdir "$OUT"
  touch "$OUT/keep"
  run -1 bash "$PACKAGE" --skill demo --dest "$OUT"
  has "must be empty"
  [ -e "$OUT/keep" ]
  rm -r "$FAKE/tools/execution"
  run -1 bash "$PACKAGE" --skill demo
  has "missing"
}

@test "package: a dry run writes nothing" {
  package_repo
  run -0 bash "$PACKAGE" --skill demo --dest "$OUT" --dry-run
  has "[dry-run]"
  [ ! -e "$OUT" ]
}

@test "package: vendors execution and only the cited canon files" {
  command -v rsync > /dev/null || skip "rsync not installed"
  package_repo
  run -0 bash "$PACKAGE" --skill demo --dest "$OUT"
  [ -f "$OUT/demo/vendor/execution/ops.py" ]
  [ ! -e "$OUT/demo/vendor/execution/tests" ]
  [ "$(find "$OUT/demo/vendor/canon" -type f)" = "$OUT/demo/vendor/canon/docs/it's.md" ]
}

# --- packaging/arch ---

@test "release recipe: fills version and digest, rejects other names" {
  local script="$ROOT/packaging/arch/render-release-recipe.sh" archive="$BATS_TEST_TMPDIR/machineroom-1.2.3.tar.gz"
  echo data > "$archive"
  run -0 bash "$script" "$archive"
  has "1.2.3"
  has "$(sha256sum < "$archive" | cut -d' ' -f1)"
  lacks "@VERSION@"
  lacks "@SHA256@"
  run -2 bash "$script" "$BATS_TEST_TMPDIR/other-1.2.3.tar.gz"
  run ! bash "$script" "$BATS_TEST_TMPDIR/machineroom-9.9.9.tar.gz"
  lacks "pkgver"
  run ! bash "$script"
}

@test "arch doctor: runs the release check, the user runtime and the sandbox" {
  local pkg="$BATS_TEST_TMPDIR/usr"
  mkdir -p "$pkg/lib/machineroom" "$pkg/share/machineroom/bin" "$BATS_TEST_TMPDIR/home/.machineroom/bin"
  cp "$ROOT/packaging/arch/doctor.sh" "$pkg/lib/machineroom/doctor"
  printf '#!/bin/bash\necho "$1 $2"\n[ "$1" != "$RED" ]\n' > "$pkg/share/machineroom/bin/mr"
  chmod +x "$pkg/share/machineroom/bin/mr"
  export HOME="$BATS_TEST_TMPDIR/home"
  run -0 bash "$pkg/lib/machineroom/doctor"
  [ "$output" = "$(printf 'validate --release\ndoctor --sandbox')" ]
  cp "$pkg/share/machineroom/bin/mr" "$HOME/.machineroom/bin/mr"
  run -0 bash "$pkg/lib/machineroom/doctor"
  has "doctor --fast"
  RED=validate run -1 bash "$pkg/lib/machineroom/doctor"
  lacks "doctor"
}

@test "arch stage: installs the payload with relative links and needs both binaries" {
  local src="$BATS_TEST_TMPDIR/src" dst="$BATS_TEST_TMPDIR/dst"
  mkdir -p "$src/bin" "$src/packaging"
  cp -r "$ROOT/packaging/arch" "$src/packaging/arch"
  cp "$ROOT/LICENSE" "$src/"
  printf '#!/bin/sh\n' > "$src/bin/mr"
  chmod +x "$src/bin/mr"
  run ! bash "$ROOT/packaging/arch/stage.sh" "$src" "$dst"
  cp "$src/bin/mr" "$src/bin/mr-mcp"
  rm -r "$dst"
  run -0 bash "$ROOT/packaging/arch/stage.sh" "$src" "$dst"
  [ -x "$dst/usr/bin/mr" ]
  [ -x "$dst/usr/bin/mr-mcp" ]
  [ -x "$dst/usr/share/machineroom/bin/mr" ]
  [ -x "$dst/usr/lib/machineroom/doctor" ]
  [ -f "$dst/usr/share/licenses/machineroom/LICENSE" ]
  [ -f "$dst/usr/lib/systemd/user/machineroom-doctor.timer" ]
}
