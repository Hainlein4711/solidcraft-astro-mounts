#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/astro_mounts.wasm -o astro-mounts/astro-mounts.wasm
"$CLI" plugin check astro-mounts
"$CLI" plugin test astro-mounts --require-cases
SOLIDCRAFT_CLI="$CLI" node scripts/check-reuse.mjs astro-mounts
rm -f astro-mounts.zip
(cd astro-mounts && zip -rq ../astro-mounts.zip plugin.json astro-mounts.wasm icons)
echo "done: astro-mounts.zip"