.PHONY: all build install clean test

PREFIX ?= /usr/local
BIN_DIR = $(PREFIX)/bin

all: build

build:
	cargo build --release

install: build
	install -d $(BIN_DIR)
	install -m 755 target/release/rvt-lint $(BIN_DIR)/rvt-lint

clean:
	cargo clean

test:
	cargo test --workspace
	cargo run -- test-scripts/cursed-bus.rvt
	cargo run -- test-scripts/invalid/double_on_death.rvt || true
