#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd)"
# shellcheck source=versions.env
source "$SCRIPT_DIR/versions.env"

TOOLS_DIR="$REPO_ROOT/gui/.tools/linux"
BIN_DIR="$TOOLS_DIR/bin"
WASM_BINDGEN_BIN="$BIN_DIR/wasm-bindgen"

echo "Ensuring rustup target wasm32-unknown-unknown..."
rustup target add wasm32-unknown-unknown

mkdir -p "$BIN_DIR"

need_install=1
if [[ -x "$WASM_BINDGEN_BIN" ]]; then
    current_ver="$("$WASM_BINDGEN_BIN" --version 2>/dev/null || true)"
    if [[ "$current_ver" == "wasm-bindgen $WASM_BINDGEN_VERSION" ]]; then
        need_install=0
    fi
fi

if [[ "$need_install" -eq 1 ]]; then
    tmp_dir="$TOOLS_DIR/tmp"
    rm -rf "$tmp_dir"
    mkdir -p "$tmp_dir"
    trap 'rm -rf "$tmp_dir"' EXIT

    tarball="wasm-bindgen-${WASM_BINDGEN_VERSION}-x86_64-unknown-linux-musl.tar.gz"
    url="https://github.com/rustwasm/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/${tarball}"

    echo "Installing wasm-bindgen-cli $WASM_BINDGEN_VERSION into $BIN_DIR..."
    if command -v curl >/dev/null 2>&1 && curl -fsSL "$url" -o "$tmp_dir/$tarball"; then
        tar -xzf "$tmp_dir/$tarball" -C "$tmp_dir"
        extracted="$(find "$tmp_dir" -type f -name wasm-bindgen | head -n 1)"
        if [[ -n "$extracted" ]]; then
            cp "$extracted" "$WASM_BINDGEN_BIN"
            chmod +x "$WASM_BINDGEN_BIN"
        fi
    fi

    if [[ ! -x "$WASM_BINDGEN_BIN" ]]; then
        echo "Prebuilt download unavailable; falling back to cargo install --root $TOOLS_DIR..."
        cargo install --root "$TOOLS_DIR" wasm-bindgen-cli --version "$WASM_BINDGEN_VERSION" --locked
    fi
fi

echo "--- Installed Rust targets ---"
rustup target list --installed
echo "--- Local wasm-bindgen ---"
"$WASM_BINDGEN_BIN" --version
