#!/usr/bin/env bash
# gate-husky.sh — Gate local integrado de project-status (etapa de cierre).
# Si falta .husky/pre-commit lo instala (husky+lint-staged+prettier) y luego
# ejecuta el gate: lint-staged, typecheck (si existe), test (si existe).
# Uso: bash gate-husky.sh <repo_path>
# Exit: 0 verde, 1 gate en rojo o error de entorno.

set -euo pipefail

REPO_PATH="${1:-.}"
[[ -d "$REPO_PATH" ]] || { echo "[gate-husky] ERROR: ruta invalida: $REPO_PATH" >&2; exit 1; }
cd "$REPO_PATH"

log() { echo "[gate-husky] $*"; }

# Mira solo la sección "scripts": "test" o "typecheck" pueden salir en otra parte.
has_script() {
  python3 -c '
import json, sys
sys.exit(0 if (json.load(open("package.json", encoding="utf-8")).get("scripts") or {}).get(sys.argv[1]) else 1)
' "$1"
}

if [[ -f "package.json" ]] && ! python3 -c 'import json; json.load(open("package.json", encoding="utf-8"))' 2>/dev/null; then
  echo "[gate-husky] ERROR: package.json no es JSON válido (o falta python3)." >&2
  exit 1
fi

# Detectar gestor de paquetes
if [[ -f "pnpm-lock.yaml" ]]; then PM="pnpm"; RUN="pnpm exec"
elif [[ -f "yarn.lock" ]]; then PM="yarn"; RUN="yarn"
elif [[ -f "bun.lock" || -f "bun.lockb" ]]; then PM="bun"; RUN="bunx"
else PM="npm"; RUN="npx"; fi
log "Gestor: $PM"

# Instalar hooks si faltan (pasos 1-7 de SKILL.md)
if [[ ! -f ".husky/pre-commit" ]]; then
  log "Sin .husky/pre-commit; instalando husky+lint-staged+prettier..."
  $PM add -D husky lint-staged prettier 2>/dev/null || $PM install -D husky lint-staged prettier 2>/dev/null || npm install -D husky lint-staged prettier
  if ! ($RUN husky init 2>/dev/null || npx husky init 2>/dev/null); then
    log "husky init fallo (p. ej. FS noexec); configuracion manual de .husky/..."
  fi
  mkdir -p .husky
  {
    echo "$RUN lint-staged"
    # Un script sin declarar haría fallar todos los commits.
    if [[ -f "package.json" ]]; then
      if has_script typecheck; then echo "$PM run typecheck"; fi
      if has_script test; then echo "$PM run test"; fi
    fi
  } > .husky/pre-commit
  chmod +x .husky/pre-commit
  [[ -f ".lintstagedrc" ]] || echo '{ "*": "prettier --ignore-unknown --write" }' > .lintstagedrc
  if [[ ! -f ".prettierrc" && ! -f ".prettierrc.json" && ! -f "prettier.config.js" ]]; then
    echo '{ "useTabs": false, "tabWidth": 2, "printWidth": 80, "singleQuote": false, "trailingComma": "es5", "semi": true, "arrowParens": "always" }' > .prettierrc
  fi
  if ! has_script prepare 2>/dev/null; then
    if ! python3 -c "
import json
p = 'package.json'
d = json.load(open(p))
d.setdefault('scripts', {})['prepare'] = 'husky'
json.dump(d, open(p, 'w'), indent=2, ensure_ascii=False)
open(p, 'a').write('\n')
" 2>/dev/null; then
      log "AVISO: anade manualmente \"prepare\": \"husky\" a scripts de package.json."
    fi
  fi
  log "Hooks instalados."
fi

# Gate: ejecutar sobre el head actual
log "Ejecutando lint-staged..."
$RUN lint-staged || { echo "[gate-husky] FAIL: lint-staged en rojo." >&2; exit 1; }

if [[ -f "package.json" ]] && has_script typecheck; then
  log "Ejecutando typecheck..."
  $PM run typecheck || { echo "[gate-husky] FAIL: typecheck en rojo." >&2; exit 1; }
else
  log "typecheck no declarado; se omite (anotado)."
fi

if [[ -f "package.json" ]] && has_script test; then
  log "Ejecutando tests unitarios..."
  $PM run test || { echo "[gate-husky] FAIL: tests en rojo." >&2; exit 1; }
else
  log "test no declarado; se omite (anotado)."
fi

log "OK: gate Husky en verde."
exit 0
