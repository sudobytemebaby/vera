export PATH := $(CURDIR)/.tools:$(PATH)

.PHONY: all setup fmt fmt-check lint test check build

all: build

setup:
	bash scripts/setup-tools.sh
	git config core.hooksPath .githooks

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

lint:
	cargo clippy --locked -p vera -p vera-common --all-targets -- -D warnings

test:
	cargo test --locked -p vera -p vera-common

check: fmt-check lint test

build:
	cargo build --locked --release -p vera
