#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# Pinned Rust/BPF tool versions shared with the build and CI.
source "$ROOT/tools/versions.env"
RUST_TOOLCHAIN="$(awk -F '"' '/^channel =/ { print $2 }' "$ROOT/rust-toolchain.toml")"

for tool in rustup curl tar; do
  command -v "$tool" >/dev/null || { echo "Missing tool: $tool" >&2; exit 1; }
done

rustup toolchain install "$RUST_TOOLCHAIN" --profile minimal --component rustfmt,clippy
rustup toolchain install "$BPF_TOOLCHAIN" --profile minimal --component rust-src

LINKER="$ROOT/.tools/bpf-linker"
if [ -x "$LINKER" ] && [ "$("$LINKER" --version)" = "bpf-linker $BPF_LINKER_VERSION" ]; then
  exit 0
fi

case "$(uname -sm)" in
  'Linux x86_64') TARGET=x86_64-unknown-linux-musl ;;
  'Linux aarch64') TARGET=aarch64-unknown-linux-musl ;;
  *) echo "Setup supports x86_64 and aarch64 Linux." >&2; exit 1 ;;
esac

TEMP_DIR="$(mktemp -d)"
trap 'rm -rf -- "$TEMP_DIR"' EXIT
URL="https://github.com/aya-rs/bpf-linker/releases/download/v${BPF_LINKER_VERSION}/bpf-linker-${TARGET}.tar.zst"
curl --fail --location --silent --show-error --retry 3 "$URL" -o "$TEMP_DIR/bpf-linker.tar.zst"
tar -xf "$TEMP_DIR/bpf-linker.tar.zst" -C "$TEMP_DIR"
mkdir -p "$ROOT/.tools"
install -m 755 "$TEMP_DIR/bpf-linker" "$LINKER"
"$LINKER" --version
