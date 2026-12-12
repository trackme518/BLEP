# shellcheck shell=bash
# Detects the Processing platform variant for the current OS/architecture and
# sets PLATFORM, CPU, VARIANT and LIB_NAME. Meant to be sourced.

case "$(uname -s)" in
  Darwin) PLATFORM="macos" ;;
  Linux) PLATFORM="linux" ;;
  MINGW* | MSYS* | CYGWIN*) PLATFORM="windows" ;;
  *)
    echo "unsupported OS: $(uname -s)" >&2
    exit 1
    ;;
esac

case "$(uname -m)" in
  arm64 | aarch64) CPU="aarch64" ;;
  x86_64 | amd64)
    # Processing uses x86_64 on macOS and amd64 everywhere else.
    if [ "$PLATFORM" = "macos" ]; then
      CPU="x86_64"
    else
      CPU="amd64"
    fi
    ;;
  *)
    echo "unsupported architecture: $(uname -m)" >&2
    exit 1
    ;;
esac

VARIANT="$PLATFORM-$CPU"

case "$PLATFORM" in
  macos) LIB_NAME="libblep.dylib" ;;
  linux) LIB_NAME="libblep.so" ;;
  windows) LIB_NAME="blep.dll" ;;
esac
