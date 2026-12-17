include tools/versions.env

export PATH := $(CURDIR)/.tools:$(PATH)

.PHONY: all setup fmt fmt-check lint test check build observer ebpf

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

build: observer ebpf

observer:
	cargo build --locked --release -p vera

ebpf:
	cargo +$(BPF_TOOLCHAIN) build --locked --release -p vera-ebpf --target bpfel-unknown-none -Z build-std=core
