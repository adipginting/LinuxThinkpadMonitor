#!/usr/bin/env bash
#
# Build the ThinkUtils Debian package for the current machine's architecture.
#
#   ./scripts/build-deb.sh
#   CARGO_FLAGS="--release --locked --offline" ./scripts/build-deb.sh
#
# Writes target/package/thinkutils_VERSION_ARCH.deb using the same staged files
# as release builds. Needs Rust from rust-toolchain.toml, the GPUI development
# libraries, jq and dpkg-deb.
set -euo pipefail

# A system cargo older than the pinned toolchain refuses to run rustup's shim
# in a clean environment. Prefer the installed pinned toolchain when available.
if [ -z "${CARGO_BIN:-}" ] && [ -d "$HOME/.rustup/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin" ]; then
    export PATH="$HOME/.rustup/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
fi

if [ "$#" -ne 0 ]; then
    echo "Usage: $0" >&2
    echo "Optional environment: CARGO_BIN, CARGO_FLAGS, VERSION, DEB_ARCH." >&2
    exit 2
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

missing=()
for tool in jq dpkg-deb; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
done
if ! command -v "${CARGO_BIN:-cargo}" >/dev/null 2>&1; then
    missing+=("${CARGO_BIN:-cargo}")
fi
if [ "${#missing[@]}" -gt 0 ]; then
    echo "ERROR: missing required command(s): ${missing[*]}" >&2
    echo "Install dpkg-dev (dpkg-deb), jq and the Rust toolchain first." >&2
    exit 1
fi

# The libxkbcommon-x11 development symlink may only be present under build/tools.
# Use it when available; package dependencies are unchanged.
dev_libs="$REPO_ROOT/build/tools/usr/lib/x86_64-linux-gnu"
if [ -L "$dev_libs/libxkbcommon-x11.so" ] && [ -d "$dev_libs/pkgconfig" ]; then
    case ":${LIBRARY_PATH:-}:" in
        *":$dev_libs:"*) ;;
        *) export LIBRARY_PATH="$dev_libs${LIBRARY_PATH:+:$LIBRARY_PATH}" ;;
    esac
    case ":${PKG_CONFIG_PATH:-}:" in
        *":$dev_libs/pkgconfig:"*) ;;
        *) export PKG_CONFIG_PATH="$dev_libs/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}" ;;
    esac
fi

VERSION="${VERSION:-$(jq -er .version package.json)}"
if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "ERROR: package version must be MAJOR.MINOR.PATCH: ${VERSION:-<empty>}" >&2
    exit 1
fi

case "$(uname -m)" in
    x86_64) default_arch=amd64 ;;
    aarch64) default_arch=arm64 ;;
    *)
        echo "ERROR: unsupported architecture $(uname -m); expected x86_64 or aarch64" >&2
        exit 1
        ;;
esac
DEB_ARCH="${DEB_ARCH:-$default_arch}"
if [ "$DEB_ARCH" != "$default_arch" ]; then
    # This script builds natively; use package-linux.sh for cross-packaging.
    echo "ERROR: DEB_ARCH=${DEB_ARCH} does not match this host (${default_arch})" >&2
    exit 1
fi

echo "==> Building ThinkUtils ${VERSION} (.deb for ${DEB_ARCH})"
export CARGO_BIN="${CARGO_BIN:-cargo}"
export CARGO_FLAGS="${CARGO_FLAGS:---release --locked}"
FORMATS=deb ./scripts/package-linux.sh

deb="$REPO_ROOT/target/package/thinkutils_${VERSION}_${DEB_ARCH}.deb"
if [ ! -f "$deb" ]; then
    echo "ERROR: package did not produce ${deb}" >&2
    exit 1
fi
if ! dpkg-deb --info "$deb" >/dev/null; then
    echo "ERROR: generated package is not valid: ${deb}" >&2
    exit 1
fi

echo "Built: ${deb}"
