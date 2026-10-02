.PHONY: all build install clean test grammar regression

PREFIX ?= /usr/local
BIN_DIR = $(PREFIX)/bin

all: build

grammar:
	cd crates/tree-sitter-rvt && npm install && npx tree-sitter generate

build:
	cargo build --release

regression: build
	cargo run --example regression

install: build
	install -d $(BIN_DIR)
	install -m 755 target/release/rvt-lint $(BIN_DIR)/rvt-lint

clean:
	cargo clean

test:
	cargo test --workspace
	cargo run -- test-scripts/cursed-bus.rvt
	cargo run -- test-scripts/invalid/double_on_death.rvt || true
