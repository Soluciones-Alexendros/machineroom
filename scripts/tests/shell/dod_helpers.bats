#!/usr/bin/env bats
# skills/project-definition-of-done/scripts/*.sh
load helpers

setup() {
  SCRIPTS="$ROOT/skills/project-definition-of-done/scripts"
  REPO="$BATS_TEST_TMPDIR/product"
  mkdir -p "$REPO"
  link_tools bash cat head tail grep python3
}

@test "dep-health: missing tools are not_run, never an empty section" {
  touch "$REPO"/{package.json,requirements.txt,Cargo.toml,go.mod}
  run -0 isolated bash "$SCRIPTS/dep-health.sh" "$REPO"
  local tool
  for tool in npm pip cargo-audit go govulncheck; do has "not_run: $tool"; done
  lacks "High/Critical"
}

@test "dep-health: an npm error is not zero vulnerabilities" {
  touch "$REPO/package.json"
  stub npm '[ "$1" = audit ] && echo "{\"error\": {\"code\": \"ENOLOCK\"}}"; exit 1'
  run -0 isolated bash "$SCRIPTS/dep-health.sh" "$REPO"
  has "not_run: npm audit"
  lacks "High/Critical"
}

@test "dep-health: counts high and critical findings" {
  touch "$REPO/package.json"
  stub npm '[ "$1" = audit ] && echo "{\"vulnerabilities\": {\"a\": {\"severity\": \"high\"}, \"b\": {\"severity\": \"critical\"}, \"c\": {\"severity\": \"low\"}}}"; exit 1'
  run -0 isolated bash "$SCRIPTS/dep-health.sh" "$REPO"
  has "High/Critical: 2"
}

@test "dep-health: runs each ecosystem's tool" {
  touch "$REPO"/{pyproject.toml,Cargo.toml,go.mod}
  stub pip-audit 'echo pip-audit-report'
  stub cargo-audit ''
  stub cargo 'echo cargo-report'
  stub go 'echo "example.com/x v1 [v2]"'
  stub govulncheck 'echo vuln-report'
  run -0 isolated bash "$SCRIPTS/dep-health.sh" "$REPO"
  has pip-audit-report
  has cargo-report
  has "example.com/x v1 [v2]"
  has vuln-report
  lacks not_run
}

@test "dep-health: an invalid path fails" {
  run ! isolated bash "$SCRIPTS/dep-health.sh" "$BATS_TEST_TMPDIR/none"
  lacks "=== Done"
}

@test "complexity: reports what it could not run and downloads no ESLint" {
  touch "$REPO/package.json"
  stub npx 'exit 1'
  run -0 isolated bash "$SCRIPTS/complexity-and-dup.sh" "$REPO"
  has "not_run: eslint"
  has "not_run: jscpd"
  not_called '^npx eslint'
  not_called '^npx --yes eslint'
  rm "$BATS_TEST_TMPDIR/bin/npx"
  run -0 isolated bash "$SCRIPTS/complexity-and-dup.sh" "$REPO"
  has "not_run: npx"
}

@test "complexity: shows each tool's report" {
  touch "$REPO"/{package.json,setup.py,go.mod}
  stub npx 'echo "npx-report $*"'
  stub radon 'echo radon-report'
  stub gocyclo 'echo gocyclo-report; exit 1'
  run -0 isolated bash "$SCRIPTS/complexity-and-dup.sh" "$REPO"
  has radon-report
  has gocyclo-report
  has "npx-report --no-install eslint ."
  has "npx-report --yes jscpd"
  lacks not_run
}
