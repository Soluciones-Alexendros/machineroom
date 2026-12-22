.PHONY: quality validate lint test test-shell coverage smoke diagrams help new-product new-harness validate-harnesses e2e-orchestration readiness

# Carga .env local si existe (sin commitear; ver .env.example / docs/USAGE.md).
ifneq (,$(wildcard .env))
include .env
export
endif

help:
	@echo "Targets:"
	@echo "  make validate  — run-validation.sh (canonical gate)"
	@echo "  make quality   — hygiene.py"
	@echo "  make lint      — hygiene (quality local)"
	@echo "  make test      — pytest (same suite as CI: tools/ + skills/)"
	@echo "  make test-shell — bats over the product shell scripts (needs npm ci)"
	@echo "  make coverage  — scripts/coverage.sh (Python, runtime, panel + ratchet)"
	@echo "  make smoke     — scripts/smoke.sh (canon contract)"
	@echo "  make validate-harnesses — Codex, Grok Build and OpenCode native discovery (exit 3 = blocked/not_run)"
	@echo "  make e2e-orchestration — native plan executor + Cursor discovery (exit 3 = blocked/not_run)"
	@echo "  make readiness — validate+test+smoke+typecheck+lint+native+e2e (blocks on exit 3)"
	@echo "  make new-product DEST=dir — copy templates/product/"
	@echo "  make new-harness DEST=dir — copy harness yaml into DEST/.machineroom/"

quality:
	uv run --project tools python3 tools/validate/hygiene.py

validate:
	uv run --project tools bash run-validation.sh

lint: quality

# Same collection as CI (`pytest` from the root): tools/ and every skills/ test.
test:
	uv run --project tools pytest -q

# Exit 3 = not_run, as in the other lanes: a missing tool is never a pass.
test-shell:
	@test -x node_modules/.bin/bats || { echo "test-shell: not_run (bats missing: npm ci)" >&2; exit 3; }
	node_modules/.bin/bats scripts/tests/shell

coverage:
	bash scripts/coverage.sh

smoke:
	@if [ "$${CI:-}" = "true" ] || [ "$${MR_SMOKE_FIXTURE:-}" = "1" ]; then \
		MR_SMOKE_FIXTURE=1 bash scripts/smoke.sh; \
	else \
		bash scripts/smoke.sh; \
	fi

validate-harnesses:
	bash scripts/tests/test_codex_native.sh
	bash scripts/tests/test_grok_native.sh
	bash scripts/tests/test_opencode_native.sh

# Native plan execution is owned by `mr run`; the Python orchestrator was
# retired (#207). Core coverage comes from runtime/tests/plan_exec.rs and the
# still-native Cursor discovery/policy lane.
e2e-orchestration:
	cargo test --locked --quiet --manifest-path runtime/Cargo.toml --test plan_exec
	@cstatus=0; \
	bash scripts/tests/test_cursor_native.sh || cstatus=$$?; \
	if [ $$cstatus -ne 0 ] && [ $$cstatus -ne 3 ]; then exit $$cstatus; fi; \
	if [ $$cstatus -eq 3 ]; then \
	  echo "e2e-orchestration: native core pass; Cursor lane not_run/blocked" >&2; \
	  exit 3; \
	fi

# Aggregate release readiness. Exit 3 from native/e2e lanes is a hard block here
# (unlike casual local runs): missing opt-in, auth, or capability C ≠ PASS.
readiness:
	$(MAKE) validate
	$(MAKE) test
	$(MAKE) smoke
	npm run typecheck
	npm run lint
	$(MAKE) validate-harnesses
	$(MAKE) e2e-orchestration

diagrams:
	bash scripts/diagrams.sh

new-product:
	@test -n "$(DEST)" || (echo "DEST is required" && exit 2)
	mkdir -p "$(DEST)"
	cp -a templates/product/. "$(DEST)/"

new-harness:
	@test -n "$(DEST)" || (echo "DEST is required" && exit 2)
	mkdir -p "$(DEST)/.machineroom"
	cp -a templates/harness/project.yaml templates/harness/status.yaml "$(DEST)/.machineroom/"
