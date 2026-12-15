#!/usr/bin/env bash
# Compiles the Java sources, jars them with the third-party notices, and
# regenerates the Javadoc reference. Native libraries are not touched; put them
# in library/<variant>/ before running this (see build-native.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CLASSES="$ROOT/rust/target/java-classes"

echo "==> javac (release 17)"
rm -rf "$CLASSES"
mkdir -p "$CLASSES"
javac --release 17 -Xlint:all -d "$CLASSES" "$ROOT"/src/blep/*.java

echo "==> third-party notices (inside jar)"
mkdir -p "$CLASSES/blep"
cp "$ROOT/THIRD_PARTY.md" "$CLASSES/blep/THIRD_PARTY.md"
cp "$ROOT/third_party/btleplug-LICENSE.md" "$CLASSES/blep/btleplug-LICENSE.md"

echo "==> jar"
mkdir -p "$ROOT/library"
jar cf "$ROOT/library/BLEP.jar" -C "$CLASSES" .

echo "==> reference (javadoc)"
rm -rf "$ROOT/reference"
javadoc --release 17 -quiet -Xdoclint:none \
  -d "$ROOT/reference" -sourcepath "$ROOT/src" blep >/dev/null
