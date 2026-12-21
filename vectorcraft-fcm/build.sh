#!/bin/sh
# Builds the plug-ins, which VectorCraft installs with File › Open:
#   dist/scanncut-fcm.wasm                   the FCM exporter
#   dist/scanncut-registration-marks.wasm    the print-and-cut registration marks filter
# Needs the wasm32-unknown-unknown target: `rustup target add wasm32-unknown-unknown`.
set -eu
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
(cd marks && cargo build --release --target wasm32-unknown-unknown)
mkdir -p dist
cp target/wasm32-unknown-unknown/release/vectorcraft_fcm.wasm dist/scanncut-fcm.wasm
cp marks/target/wasm32-unknown-unknown/release/scanncut_marks.wasm dist/scanncut-registration-marks.wasm
for f in dist/scanncut-fcm.wasm dist/scanncut-registration-marks.wasm; do
    echo "built $f ($(wc -c < "$f" | tr -d ' ') bytes)"
done
