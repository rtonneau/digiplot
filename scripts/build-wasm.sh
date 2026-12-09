#!/usr/bin/env bash
# Build the web page's binding (crates/digiplot-wasm) into web/pkg: digiplot_wasm.js,
# digiplot_wasm.d.ts and digiplot_wasm_bg.wasm.
#
# Needs the wasm32-unknown-unknown target (`rustup target add wasm32-unknown-unknown`) and
# `wasm-bindgen` (the CLI) at the version the crate pins: `wasm-bindgen = "=0.2.130"` in
# crates/digiplot-wasm/Cargo.toml (`cargo install wasm-bindgen-cli --version 0.2.130`). wasm-pack
# is not needed; this is what it would run.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p digiplot-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir web/pkg \
  target/wasm32-unknown-unknown/release/digiplot_wasm.wasm
