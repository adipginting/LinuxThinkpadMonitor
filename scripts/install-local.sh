#!/usr/bin/env bash
#
# Build and install ThinkUtils. The default installs the Debian package
# system-wide. With --user, install this release binary and desktop integration
# under XDG directories owned by the current user; no sudo or system fan helper
# is installed.
#
#   ./scripts/install-local.sh                 # system package (Debian/Ubuntu)
#   DEB=target/package/thinkutils_VERSION_ARCH.deb ./scripts/install-local.sh
#   ./scripts/install-local.sh --user          # build and install in ~/.local
#   BIN=target/release/thinkutils ./scripts/install-local.sh --user
#
# User installs use XDG_BIN_HOME (default ~/.local/bin) and XDG_DATA_HOME
# (default ~/.local/share). New installations take effect in the next shell if
# ~/.local/bin was not already on PATH. Close ThinkUtils before replacing it;
# normal shutdown is also when active cooling returns to automatic control.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

usage() {
    echo "Usage: $0 [--user]"
    echo "Without --user, build/install a .deb; DEB selects an existing package."
    echo "With --user, the binary and desktop files go in XDG user directories."
    echo "Optional environment: BIN (--user), DEB (package), CARGO_FLAGS."
}

mode=system
case "${1:-}" in
    "") ;;
    --user) mode=user ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
esac
if [ "$#" -gt 1 ]; then
    usage >&2
    exit 2
fi

# A system cargo older than the pinned toolchain refuses to run rustup's shim
# in a clean environment. Prefer the installed pinned toolchain when available.
if [ -z "${CARGO_BIN:-}" ] && [ -d "$HOME/.rustup/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin" ]; then
    export PATH="$HOME/.rustup/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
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

# A running instance could own the fan controller, and its binary cannot safely
# be replaced under it. Work out whether it is running before the build so the
# user does not wait through a release compile only to be told to quit.
if [ "$mode" = user ] && command -v pgrep >/dev/null 2>&1 && pgrep -x thinkutils >/dev/null 2>&1; then
    echo "ERROR: ThinkUtils is running. Close it (including its tray icon), then rerun." >&2
    exit 1
fi

if [ "$mode" = user ]; then
    xdg_dir() {
        local value="$1"
        if [ -n "$value" ]; then
            if [ "${value#/}" = "$value" ]; then
                echo "ERROR: $2 must be an absolute path: $value" >&2
                return 1
            fi
            printf '%s\n' "$value"
        else
            printf '%s\n' "$HOME/$3"
        fi
    }
    bin_dir="$(xdg_dir "${XDG_BIN_HOME:-}" XDG_BIN_HOME .local/bin)"
    data_dir="$(xdg_dir "${DATA_HOME:-${XDG_DATA_HOME:-}}" XDG_DATA_HOME .local/share)"
    if [ -n "${BIN:-}" ]; then
        bin="$BIN"
        case "$bin" in
            /*) ;;
            *) bin="$REPO_ROOT/$bin" ;;
        esac
        if [ ! -x "$bin" ]; then
            echo "ERROR: BIN is not an executable file: $BIN" >&2
            exit 1
        fi
    else
        export CARGO_FLAGS="${CARGO_FLAGS:---release --locked}"
        echo "==> Building ThinkUtils (release)"
        # shellcheck disable=SC2086 # CARGO_FLAGS is explicitly a flag list
        cargo build ${CARGO_FLAGS}
        bin="$REPO_ROOT/target/release/thinkutils"
    fi
    if [ ! -f "$bin" ] || [ ! -x "$bin" ]; then
        echo "ERROR: binary not found or not executable: $bin" >&2
        exit 1
    fi
    if [ "$(id -u)" -eq 0 ] && [ -z "${XDG_BIN_HOME:-}" ] && [ -z "${XDG_DATA_HOME:-}" ] && [ -z "${DATA_HOME:-}" ]; then
        echo "ERROR: --user as root installs in root's home. Set XDG_BIN_HOME and XDG_DATA_HOME or omit --user." >&2
        exit 1
    fi

    umask 022
    applications="$data_dir/applications"
    icon_dir="$data_dir/icons/hicolor/128x128/apps"
    mkdir -p "$bin_dir" "$applications" "$icon_dir"

    # Create every source file before replacing the installed files. The three
    # install calls then copy each staged file to its user-owned destination.
    stage="$(mktemp -d "${TMPDIR:-/tmp}/thinkutils-user-install.XXXXXX")"
    trap 'rm -rf "$stage"' EXIT
    install -m 0755 "$bin" "$stage/thinkutils"
    install -m 0644 icons/128x128.png "$stage/thinkutils.png"
    desktop_entry="$applications/thinkutils.desktop"
    desktop_target="$desktop_entry"
    custom_launcher=false
    if [ -e "$desktop_entry" ] &&
       ! grep -qE '^Exec=(/usr/bin/|/home/[^/]+/\.local/bin/)?thinkutils([[:space:]]|$)' "$desktop_entry"; then
        custom_launcher=true
    fi
    if "$custom_launcher"; then
        # An existing launcher that points elsewhere is user-managed. Do not
        # overwrite it; the new binary is still installed at $bin_dir.
        desktop_target=""
    else
        {
            echo "[Desktop Entry]"
            echo "Name=ThinkUtils"
            echo "Comment=ThinkPad utilities for Linux - Fan control, battery management, and system monitoring"
            # Exec accepts quoting for spaces. Absolute paths keep private
            # XDG directories usable without changing PATH or icon search.
            printf 'Exec="%s/thinkutils"\n' "${bin_dir%/}"
            if [[ "$bin_dir" == *'"'* || "$bin_dir" == *\\* ]]; then
                echo "ERROR: bin directory contains unsupported quoting characters: $bin_dir" >&2
                exit 1
            fi
            icon_path="$(realpath -m "$icon_dir/thinkutils.png")"
            echo "Icon=$icon_path"
            echo "Terminal=false"
            echo "Type=Application"
            echo "Categories=System;Utility;Settings;"
            echo "Keywords=thinkpad;fan;battery;performance;monitor;"
            echo "StartupNotify=true"
            echo "StartupWMClass=thinkutils"
        } > "$stage/thinkutils.desktop"
    fi

    # Recheck directly before replacing an executable (the build can take time).
    if command -v pgrep >/dev/null 2>&1 && pgrep -x thinkutils >/dev/null 2>&1; then
        echo "ERROR: ThinkUtils started during the build. Close it, then rerun." >&2
        exit 1
    fi
    install -m 0755 "$stage/thinkutils" "$bin_dir/thinkutils"
    install -m 0644 "$stage/thinkutils.png" "$icon_dir/thinkutils.png"
    if [ -n "${desktop_target:-}" ]; then
        install -m 0644 "$stage/thinkutils.desktop" "$desktop_target"
        if command -v desktop-file-validate >/dev/null 2>&1; then
            desktop-file-validate "$desktop_target"
        fi
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database -q "$applications" >/dev/null 2>&1 || true
        fi
        if command -v gtk-update-icon-cache >/dev/null 2>&1 &&
           [ -f "$data_dir/icons/hicolor/index.theme" ]; then
            gtk-update-icon-cache -q -t "$data_dir/icons/hicolor" >/dev/null 2>&1 || true
        fi
    fi
    echo "Installed ThinkUtils locally: $bin_dir/thinkutils"
    echo "Desktop integration: ${desktop_target:-unchanged (existing launcher uses another path)}"
    case ":${PATH:-}:" in
        *":$bin_dir:"*|*":$bin_dir/"*) ;;
        *) echo "Note: run \"$bin_dir/thinkutils\", or add $bin_dir to PATH to run thinkutils directly." ;;
    esac
    echo "System fan permissions are not installed by --user; use the app's setup action if needed."
    exit 0
fi

for tool in dpkg dpkg-deb apt-get jq; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "ERROR: missing required command: $tool (this installer is for Debian/Ubuntu)" >&2
        exit 1
    }
done
if [ -n "${BIN:-}" ]; then
    echo "ERROR: BIN is only used with --user; use DEB to install an existing package." >&2
    exit 1
fi

if [ -n "${DEB:-}" ]; then
    deb="$DEB"
    case "$deb" in
        /*) ;;
        *) deb="$REPO_ROOT/$deb" ;;
    esac
    if [ ! -f "$deb" ]; then
        echo "ERROR: package not found: $DEB" >&2
        exit 1
    fi
else
    ./scripts/build-deb.sh
    version="$(jq -er .version package.json)"
    case "$(uname -m)" in
        x86_64) deb_arch=amd64 ;;
        aarch64) deb_arch=arm64 ;;
        *) echo "ERROR: unsupported architecture $(uname -m)" >&2; exit 1 ;;
    esac
    deb="$REPO_ROOT/target/package/thinkutils_${version}_${deb_arch}.deb"
fi

deb_arch="$(dpkg-deb --field "$deb" Architecture)"
host_arch="$(dpkg --print-architecture)"
if [ "$deb_arch" != "$host_arch" ]; then
    echo "ERROR: package architecture '${deb_arch}' does not match host '${host_arch}'" >&2
    exit 1
fi
version="$(dpkg-deb --field "$deb" Version)"
echo "Installing ThinkUtils ${version} (${deb_arch}) from ${deb}"

sudo=""
if [ "$(id -u)" -ne 0 ]; then
    command -v sudo >/dev/null 2>&1 || {
        echo "ERROR: run this as root or install sudo to use the package installer" >&2
        exit 1
    }
    sudo="sudo"
fi

# A running instance could own the fan controller, and its binary cannot safely
# be replaced under it. A package install replaces the one binary used by any
# desktop launcher.
if command -v pgrep >/dev/null 2>&1 && pgrep -x thinkutils >/dev/null 2>&1; then
    echo "ERROR: ThinkUtils is running. Close it (including its tray icon), then rerun." >&2
    exit 1
fi

# apt runs as root and resolves runtime packages before installing the local
# .deb as one operation. Resolve the path first: an existing absolute .deb path
# tells apt to install a file instead of searching package names.
deb="$(realpath "$deb")"
# shellcheck disable=SC2086 # sudo is either empty or one argument
$sudo apt-get install -y "$deb"

echo "Installed ThinkUtils ${version}. Launch it with: thinkutils"
