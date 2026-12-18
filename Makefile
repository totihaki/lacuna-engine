SHELL := /bin/bash
ENGINE ?= sec-disclosure-audit
PORT ?= 8099

.PHONY: test build demo dry-run run audit

test:
	cargo test -- --nocapture

build:
	cargo build --release

# Launch interactive HTML viewer over all prebuilt bundles (zero API key required)
demo:
	@echo "Opening static bundle viewer on http://127.0.0.1:$(PORT)"
	cd viewer && python3 -m http.server $(PORT)

# Zero-cost token & spend preflight on the sample corpus
dry-run: build
	./target/release/lacuna-engine showcase --engine $(ENGINE) --dry-run-tokens

# Execute a live 3-pass SubQ showcase run (requires SUBQ_API_KEY in .env or env)
run: build
	./target/release/lacuna-engine showcase --engine $(ENGINE) --max-tokens 3850000

# Verify verbatim primary quotes, chronology invariants, and token-span distribution across flagship bundles
audit:
	python3 scripts/audit_bundle.py --self-check --check
