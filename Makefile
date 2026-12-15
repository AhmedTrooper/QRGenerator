MANIFEST := desktop/Cargo.toml
PORT ?= 7878

.PHONY: help hooks run run-headless build release fmt fmt-check lint test smoke tracker-check check clean

help:
	@echo "QRGenerator Makefile targets:"
	@echo "  make hooks         Install active repository git hooks (.githooks)"
	@echo "  make run           Run native GPUI desktop app + embedded Axum server"
	@echo "  make run-headless  Run pure Axum LAN streaming server without GUI (PORT=$(PORT))"
	@echo "  make build         Build debug binary"
	@echo "  make release       Build optimized release binary"
	@echo "  make fmt           Format Rust sources with rustfmt"
	@echo "  make fmt-check     Check formatting without modifying files"
	@echo "  make lint          Run cargo clippy with -D warnings"
	@echo "  make test          Run all unit and Axum streaming integration tests"
	@echo "  make smoke         Run GPUI native frameless window smoke test"
	@echo "  make tracker-check Verify PROJECT.md completeness tracker is present & non-empty"
	@echo "  make check         Run fmt-check, lint, test, and tracker-check"
	@echo "  make clean         Clean Cargo target artifacts"

hooks:
	@chmod +x .githooks/pre-commit .githooks/commit-msg
	@git config core.hooksPath .githooks
	@echo "Configured git core.hooksPath -> .githooks"

run:
	cargo run --manifest-path $(MANIFEST) -- --port $(PORT)

run-headless:
	cargo run --manifest-path $(MANIFEST) -- --headless --port $(PORT)

build:
	cargo build --manifest-path $(MANIFEST)

release:
	cargo build --manifest-path $(MANIFEST) --release

fmt:
	cargo fmt --manifest-path $(MANIFEST) --all

fmt-check:
	cargo fmt --manifest-path $(MANIFEST) --all -- --check

lint:
	cargo clippy --manifest-path $(MANIFEST) --all-targets -- -D warnings

test:
	cargo test --manifest-path $(MANIFEST) --all-targets

smoke:
	cargo run --manifest-path $(MANIFEST) -- --smoke-test

tracker-check:
	@test -f PROJECT.md || (echo "ERROR: PROJECT.md missing!" && exit 1)
	@grep -q "## Approach & Completeness Tracker" PROJECT.md || (echo "ERROR: Completeness tracker section missing from PROJECT.md" && exit 1)
	@grep -q "Last Updated:" PROJECT.md || (echo "ERROR: Last Updated timestamp missing from PROJECT.md" && exit 1)
	@echo "PROJECT.md tracker verified."

check: fmt-check lint test tracker-check

clean:
	cargo clean --manifest-path $(MANIFEST)
