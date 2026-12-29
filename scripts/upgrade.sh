#!/bin/bash
set -e

echo "=== ThinkUtils Upgrade ==="
echo ""

# Build the release binary and the .deb with plain cargo. There is no Tauri
# bundler in this project anymore; scripts/package-linux.sh assembles the
# package formats the release workflow publishes.
echo "Building..."
case "$(uname -m)" in
    x86_64) DEB_ARCH=amd64 ;;
    aarch64) DEB_ARCH=arm64 ;;
    *) echo "Error: unsupported architecture $(uname -m)"; exit 1 ;;
esac
# Only the .deb is needed for a local upgrade.
FORMATS=deb DEB_ARCH="$DEB_ARCH" ./scripts/package-linux.sh

VERSION="$(jq -r .version package.json)"
DEB="target/package/thinkutils_${VERSION}_${DEB_ARCH}.deb"

if [ ! -f "$DEB" ]; then
    echo "Error: No .deb package found at $DEB"
    exit 1
fi

echo "Installing ThinkUtils v${VERSION} (${DEB_ARCH})..."
echo ""

sudo dpkg -i "$DEB"

echo ""
echo "✓ ThinkUtils v${VERSION} installed successfully!"
echo "  Restart the app to use the new version."
