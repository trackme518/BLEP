#!/usr/bin/env bash
# Builds the BLEP Processing library for the current platform: Rust cdylib,
# Java classes, jar, native library and the Javadoc reference.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/detect-platform.sh
. "$ROOT/scripts/detect-platform.sh"

"$ROOT/scripts/build-native.sh"
"$ROOT/scripts/package.sh"

echo
echo "Done. Library at $ROOT"
find "$ROOT/library" "$ROOT/reference" -type f -print | sed "s|$ROOT/||"
