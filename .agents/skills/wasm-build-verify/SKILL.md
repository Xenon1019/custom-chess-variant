---
name: wasm-build-verify
description: Use when building or verifying gui/wasm/ or core wasm32 compatibility to validate workspace-local wasm-bindgen output, Rust/WASM parity tests, bundle size, and core zero-dep invariants.
---

# WASM Build & Verification Runbook

1. Confirm workspace-local `gui/.tools/linux/bin/wasm-bindgen --version` matches the pinned `wasm-bindgen` crate version in `gui/wasm/Cargo.toml`.
2. Build the WASM package: `gui/scripts/build-wasm.sh` and inspect the `.wasm` bundle size for unexpected bloat.
3. Run wrapper lints and unit tests: `cargo clippy --manifest-path gui/wasm/Cargo.toml --all-targets -- -D warnings && cargo test --manifest-path gui/wasm/Cargo.toml`.
4. When `gui/web/` exists, run Node/Vitest WASM parity tests (`npm --prefix gui/web run test -- wasm`).
5. Verify core `vanguard` remains untouched and 0-dep: `cargo clippy --manifest-path engine/Cargo.toml --all-targets -- -D warnings && cargo test --manifest-path engine/Cargo.toml --quiet` (and run `cargo run --manifest-path engine/Cargo.toml --release --example bench` if any file under `engine/src/` changed).
