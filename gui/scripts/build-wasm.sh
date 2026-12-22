#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd)"
# shellcheck source=versions.env
source "$SCRIPT_DIR/versions.env"

MODE="release"
if [[ "${1:-}" == "--check" ]]; then
    MODE="check"
elif [[ "${1:-}" == "--dev" ]]; then
    MODE="dev"
elif [[ "${1:-}" == "--release" || -z "${1:-}" ]]; then
    MODE="release"
else
    echo "Usage: $0 [--check | --dev | --release]" >&2
    exit 2
fi

cd "$REPO_ROOT"

if [[ "$MODE" == "check" ]]; then
    echo "Checking core vanguard library for wasm32-unknown-unknown..."
    cargo check --manifest-path "$REPO_ROOT/engine/Cargo.toml" --lib --target wasm32-unknown-unknown
    cargo clippy --manifest-path "$REPO_ROOT/engine/Cargo.toml" --lib --target wasm32-unknown-unknown -- -D warnings
    exit 0
fi

WASM_MANIFEST="$REPO_ROOT/gui/wasm/Cargo.toml"
if [[ ! -f "$WASM_MANIFEST" ]]; then
    echo "gui/wasm/Cargo.toml not created yet; run '$0 --check' to verify core wasm32 compatibility."
    exit 0
fi

WASM_BINDGEN_BIN="$REPO_ROOT/gui/.tools/linux/bin/wasm-bindgen"
if [[ ! -x "$WASM_BINDGEN_BIN" ]]; then
    echo "Missing $WASM_BINDGEN_BIN — run gui/scripts/setup-tools.sh first." >&2
    exit 1
fi

actual_ver="$("$WASM_BINDGEN_BIN" --version)"
if [[ "$actual_ver" != "wasm-bindgen $WASM_BINDGEN_VERSION" ]]; then
    echo "wasm-bindgen version mismatch: got '$actual_ver', expected 'wasm-bindgen $WASM_BINDGEN_VERSION'" >&2
    exit 1
fi

OUT_DIR="$REPO_ROOT/gui/web/src/wasm-pkg"
mkdir -p "$OUT_DIR"

if [[ "$MODE" == "release" ]]; then
    cargo build --manifest-path "$WASM_MANIFEST" --target wasm32-unknown-unknown --release
    WASM_FILE="$REPO_ROOT/gui/wasm/target/wasm32-unknown-unknown/release/vanguard_wasm.wasm"
else
    cargo build --manifest-path "$WASM_MANIFEST" --target wasm32-unknown-unknown
    WASM_FILE="$REPO_ROOT/gui/wasm/target/wasm32-unknown-unknown/debug/vanguard_wasm.wasm"
fi

"$WASM_BINDGEN_BIN" --target web --out-dir "$OUT_DIR" "$WASM_FILE"

if [[ -f "$OUT_DIR/vanguard_wasm_bg.wasm" ]]; then
    bytes="$(wc -c < "$OUT_DIR/vanguard_wasm_bg.wasm")"
    echo "Generated $OUT_DIR/vanguard_wasm_bg.wasm ($bytes bytes)"
fi
