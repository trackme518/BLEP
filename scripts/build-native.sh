#!/usr/bin/env bash
# Builds the Rust JNI cdylib and copies it into library/<variant>/.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/detect-platform.sh
. "$ROOT/scripts/detect-platform.sh"

echo "==> cargo build --release -p blep-jni ($VARIANT)"
cargo build --release -p blep-jni --manifest-path "$ROOT/rust/Cargo.toml"

echo "==> native: library/$VARIANT/$LIB_NAME"
mkdir -p "$ROOT/library/$VARIANT"
cp "$ROOT/rust/target/release/$LIB_NAME" "$ROOT/library/$VARIANT/$LIB_NAME"
