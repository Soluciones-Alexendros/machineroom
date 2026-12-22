#!/usr/bin/env bats
# skills/project-status/scripts/*.sh
load helpers

setup() {
  SCRIPTS="$ROOT/skills/project-status/scripts"
  REPO="$BATS_TEST_TMPDIR/product"
  mkdir -p "$REPO"
}

# product P0|P1|P2: minimal tree that satisfies the profile.
product() {
  local file
  mkdir -p "$REPO"/.github/{workflows,ISSUE_TEMPLATE} "$REPO"/docs/{architecture,guides,runbooks}
  for file in README LICENSE CHANGELOG SECURITY CONTRIBUTING AGENTS ARCHITECTURE CODE_OF_CONDUCT docs/README; do
    echo '### Propósito de este documento' > "$REPO/$file.md"
  done
  mv "$REPO/LICENSE.md" "$REPO/LICENSE"
  touch "$REPO"/{Makefile,.env.example} "$REPO"/.github/{CODEOWNERS,PULL_REQUEST_TEMPLATE.md}
  echo '{}' > "$REPO/.github/renovate.json"
  printf 'jobs:\n  quality:\n  test:\n  smoke:\n' > "$REPO/.github/workflows/ci.yml"
}

@test "structure: usage errors exit 2" {
  local script="$SCRIPTS/check-product-structure.sh"
  run -0 bash "$script" -h
  run -2 bash "$script" --profile
  has "requiere un valor"
  run -2 bash "$script" --profile=P9
  has "perfil inválido"
  run -2 bash "$script" -x
  run -2 bash "$script" --nope
  run -2 bash "$script" a b
  has "demasiados argumentos"
  run -2 bash "$script" "$BATS_TEST_TMPDIR/none"
  has "No es un directorio"
}

@test "structure: a complete product passes every profile" {
  product
  local profile
  for profile in P0 P1 P2; do
    run -0 bash "$SCRIPTS/check-product-structure.sh" "$REPO" --profile "$profile"
    has "OK $profile"
  done
  has "AVISO (recomendado): falta SUPPORT.md"
}

@test "structure: each broken rule fails" {
  product
  rm "$REPO/LICENSE"
  rmdir "$REPO/docs/guides"
  : > "$REPO/.github/renovate.json"
  : > "$REPO/.github/dependabot.yml"
  echo sin > "$REPO/AGENTS.md"
  printf 'jobs:\n  quality:\n' > "$REPO/.github/workflows/ci.yml"
  run -1 bash "$SCRIPTS/check-product-structure.sh" "$REPO"
  has "FALTA archivo: LICENSE"
  has "FALTA directorio: docs/guides"
  has "FALTA o vacío: .github/renovate.json"
  has "PROHIBIDO: dependabot.yml"
  has "FALTA job 'test'"
  has "FALTA job 'smoke'"
  has "FALTA meta-sección '### Propósito de este documento' en AGENTS.md"
  has "faltantes=2 errores=5"
  run -1 bash "$SCRIPTS/check-product-structure.sh" "$REPO" --profile P0
  has "FALLO P0 (faltantes=1 errores=2)"
}

@test "audit: usage errors exit 2" {
  local script="$SCRIPTS/audit-repo.sh"
  run -0 bash "$script" --help
  run -2 bash "$script"
  has "falta <ruta_repo>"
  run -2 bash "$script" "$BATS_TEST_TMPDIR/none"
  run -2 bash "$script" "$REPO" --profile=X
  run -2 bash "$script" "$REPO" --out
  run -2 bash "$script" "$REPO" --profile
  run -2 bash "$script" "$REPO" otro
  run -2 bash "$script" -x
  run -2 bash "$script" --nope
}

@test "audit: writes the scan outside the repo and follows the structure result" {
  product
  git -C "$REPO" init -q
  run -0 bash "$SCRIPTS/audit-repo.sh" "$REPO" --out "$BATS_TEST_TMPDIR/out"
  has "audit-repo.sh: OK"
  python3 -m json.tool "$BATS_TEST_TMPDIR/out/scan.json" > /dev/null
  [ -s "$BATS_TEST_TMPDIR/out/scan.md" ]
  [ -z "$(find "$REPO" -name 'scan.*')" ]
  rm "$REPO/README.md"
  run -1 bash "$SCRIPTS/audit-repo.sh" "$REPO" --out="$BATS_TEST_TMPDIR/out"
  has "FALTA archivo: README.md"
  lacks "audit-repo.sh: OK"
}

# --- gate-husky: package managers are stubs, nothing is downloaded ---

husky() {
  link_tools bash cat mkdir chmod grep python3
  local tool
  for tool in npm npx pnpm yarn bun bunx; do stub "$tool" "$1"; done
  cd "$REPO"
}

@test "husky: installs hooks only for the declared scripts" {
  husky ''
  echo '{"scripts": {"test": "x"}, "keywords": ["typecheck"]}' > package.json
  run -0 isolated bash "$SCRIPTS/gate-husky.sh" .
  [ "$(cat .husky/pre-commit)" = "$(printf 'npx lint-staged\nnpm run test')" ]
  [ -x .husky/pre-commit ]
  has "typecheck no declarado"
  called '^npm run test$'
  not_called 'run typecheck'
  [ -f .lintstagedrc ]
  [ -f .prettierrc ]
  python3 -c 'import json; assert json.load(open("package.json"))["scripts"]["prepare"] == "husky"'
}

@test "husky: the package manager follows the lockfile" {
  husky ''
  mkdir .husky
  touch .husky/pre-commit
  echo '{"scripts": {"typecheck": "x"}}' > package.json
  local pair
  for pair in bun.lock=bunx bun.lockb=bunx yarn.lock=yarn pnpm-lock.yaml='pnpm exec'; do
    : > "$CALLS"
    touch "${pair%%=*}"
    run -0 isolated bash "$SCRIPTS/gate-husky.sh"
    called "^${pair#*=} lint-staged$"
    called '^(bun|yarn|pnpm) run typecheck$'
    rm "${pair%%=*}"
  done
}

@test "husky: every red step stops the gate" {
  husky 'case "$*" in *"$RED"*) exit 1 ;; esac'
  mkdir .husky
  touch .husky/pre-commit
  echo '{"scripts": {"typecheck": "x", "test": "x"}}' > package.json
  local red
  for red in lint-staged typecheck test; do
    RED="$red" run -1 isolated bash "$SCRIPTS/gate-husky.sh"
    has "FAIL: "
    lacks "OK: gate"
  done
}

@test "husky: bad path and unreadable package.json fail before installing" {
  husky ''
  run -1 isolated bash "$SCRIPTS/gate-husky.sh" ./none
  has "ruta invalida"
  echo '{' > package.json
  run -1 isolated bash "$SCRIPTS/gate-husky.sh"
  has "no es JSON válido"
  [ ! -e "$CALLS" ]
}
