#!/usr/bin/env bash
#
# Build the native (GPUI) ThinkUtils binary with plain cargo and assemble the
# three Linux package formats the release workflow publishes:
#
#   target/package/thinkutils_${V}_${DEB_ARCH}.deb
#   target/package/thinkutils-${V}.${RPM_ARCH}.rpm
#   target/package/thinkutils_${V}_${APPIMAGE_ARCH}.AppImage
#
# GPUI is a native renderer (X11/Wayland + Vulkan via Mesa); there is no
# webview, no Tauri bundler and no npm build step. Everything is staged from
# the repository's own packaging/helper, packaging/polkit, thinkutils.desktop
# and icons/ directories, so the helper and polkit rule paths stay in lockstep
# with the tests in tests/packaging.rs.
#
# VERSION            package version (default: package.json .version)
# DEB_ARCH           amd64 | arm64                  (default: from uname -m)
# RPM_ARCH           x86_64 | aarch64               (default: from uname -m)
# APPIMAGE_ARCH      amd64 | aarch64                (default: from uname -m)
# CARGO_BIN          cargo executable (default: cargo)
# CARGO_FLAGS        extra flags for cargo build (default: --release --locked)
# FORMATS            space-separated subset of "deb rpm appimage"
#                    (default: all three)
#
# AppImage note: the AppImage ships the application binary only. GPUI links the
# host's Vulkan/EGL/GL, X11/xcb, Wayland, xkbcommon, fontconfig and OpenSSL at
# runtime; those are not bundled here. scripts/test-gui-packages-docker.sh
# installs them before extracting and launching the AppImage.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

VERSION="${VERSION:-$(jq -r .version package.json)}"
if [ -z "${VERSION}" ] || [ "${VERSION}" = "null" ]; then
    echo "ERROR: could not read .version from package.json" >&2
    exit 1
fi

ARCH="$(uname -m)"
case "${ARCH}" in
    x86_64)  default_deb=amd64; default_rpm=x86_64;  default_appimage=amd64 ;;
    aarch64) default_deb=arm64; default_rpm=aarch64; default_appimage=aarch64 ;;
    *)
        echo "ERROR: unsupported architecture ${ARCH} (expected x86_64 or aarch64)" >&2
        exit 1
        ;;
esac
DEB_ARCH="${DEB_ARCH:-${default_deb}}"
RPM_ARCH="${RPM_ARCH:-${default_rpm}}"
APPIMAGE_ARCH="${APPIMAGE_ARCH:-${default_appimage}}"
CARGO_BIN="${CARGO_BIN:-cargo}"
# shellcheck disable=SC2206
CARGO_FLAGS=(${CARGO_FLAGS:---release --locked})

OUT="${REPO_ROOT}/target/package"
WORK="${OUT}/work"
BIN="${REPO_ROOT}/target/release/thinkutils"

echo "==> Building ThinkUtils ${VERSION} (${ARCH}) with plain cargo"
"${CARGO_BIN}" build "${CARGO_FLAGS[@]}"
if [ ! -x "${BIN}" ]; then
    echo "ERROR: cargo did not produce ${BIN}" >&2
    exit 1
fi

STAGE="${WORK}/stage"
rm -rf "${STAGE}"
mkdir -p "${STAGE}/usr/bin" \
         "${STAGE}/usr/lib/thinkutils" \
         "${STAGE}/usr/share/polkit-1/rules.d" \
         "${STAGE}/usr/share/applications" \
         "${STAGE}/usr/share/icons/hicolor/128x128/apps" \
         "${STAGE}/usr/share/licenses/thinkutils"

# Stage the shared payload once; each format copies what it needs.
install -m 0755 "${BIN}" "${STAGE}/usr/bin/thinkutils"
install -m 0755 packaging/helper/thinkutils-fan-control \
    "${STAGE}/usr/lib/thinkutils/thinkutils-fan-control"
install -m 0644 packaging/polkit/50-thinkutils.rules \
    "${STAGE}/usr/share/polkit-1/rules.d/50-thinkutils.rules"
install -m 0644 thinkutils.desktop \
    "${STAGE}/usr/share/applications/thinkutils.desktop"
install -m 0644 icons/128x128.png \
    "${STAGE}/usr/share/icons/hicolor/128x128/apps/thinkutils.png"
install -m 0644 LICENSE "${STAGE}/usr/share/licenses/thinkutils/LICENSE"

if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "${STAGE}/usr/bin/thinkutils" 2>/dev/null || true
fi

# GPUI's Linux runtime, verified against the link line of the built binary
# (xkbcommon, xkbcommon-x11, xcb, freetype, ssl/crypto) plus the display and
# renderer libraries it loads at runtime (X11, Wayland client, Vulkan/Mesa GL).
# Tools that are not in the package set still need their library packages
# listed explicitly.
DEB_DEPENDS="libxkbcommon0, libxkbcommon-x11-0, libx11-6, libxcb1, libwayland-client0, libvulkan1, mesa-vulkan-drivers, libgl1, libegl1, libfontconfig1, libssl3"
RPM_REQUIRES="xkbcommon, libxkbcommon-x11, libX11, libxcb, wayland-libwayland-client, vulkan-loader, mesa-vulkan-drivers, mesa-libGL, mesa-libEGL, fontconfig, openssl-libs"

# --- Debian package ---------------------------------------------------------
build_deb() {
    local root="${WORK}/deb"
    rm -rf "${root}"
    mkdir -p "${root}/DEBIAN"
    cp -a "${STAGE}/usr" "${root}/usr"
    cat > "${root}/DEBIAN/control" <<EOF
Package: thinkutils
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: Viet Anh Nguyen <vietanh.dev@gmail.com>
Installed-Size: $(du -sk "${root}/usr" | cut -f1)
Depends: ${DEB_DEPENDS}
Recommends: lm-sensors
Suggests: clamav
Homepage: https://github.com/vietanhdev/ThinkUtils
Description: ThinkPad fan control, battery care and system monitoring
 ThinkUtils is a desktop utility for Lenovo ThinkPad laptops running Linux.
 It provides manual and temperature-curve fan control via thinkpad_acpi,
 battery charge threshold management, CPU governor and turbo-boost control,
 and live system monitoring.
EOF
    dpkg-deb --root-owner-group --build "${root}" \
        "${OUT}/thinkutils_${VERSION}_${DEB_ARCH}.deb" >/dev/null
    echo "    ${OUT}/thinkutils_${VERSION}_${DEB_ARCH}.deb"
}

# --- RPM package ------------------------------------------------------------
build_rpm() {
    local root="${WORK}/rpmroot"
    rm -rf "${root}"
    mkdir -p "${root}/usr/bin" \
             "${root}/usr/lib/thinkutils" \
             "${root}/usr/share/polkit-1/rules.d" \
             "${root}/usr/share/applications" \
             "${root}/usr/share/icons/hicolor/128x128/apps" \
             "${root}/usr/share/licenses/thinkutils"
    cp -a "${STAGE}/usr/bin/thinkutils" "${root}/usr/bin/"
    cp -a "${STAGE}/usr/lib/thinkutils/thinkutils-fan-control" "${root}/usr/lib/thinkutils/"
    cp -a "${STAGE}/usr/share/polkit-1/rules.d/50-thinkutils.rules" \
        "${root}/usr/share/polkit-1/rules.d/"
    cp -a "${STAGE}/usr/share/applications/thinkutils.desktop" \
        "${root}/usr/share/applications/"
    cp -a "${STAGE}/usr/share/icons/hicolor/128x128/apps/thinkutils.png" \
        "${root}/usr/share/icons/hicolor/128x128/apps/"
    cp -a "${STAGE}/usr/share/licenses/thinkutils/LICENSE" \
        "${root}/usr/share/licenses/thinkutils/LICENSE"

    local top="${WORK}/rpmbuild"
    rm -rf "${top}"
    mkdir -p "${top}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
    tar --sort=name --mtime='2020-01-01 00:00:00Z' --owner=0 --group=0 --numeric-owner \
        -C "${root}" -cf - . | gzip -n -9 > "${top}/SOURCES/thinkutils-root.tar.gz"

    cat > "${top}/SPECS/thinkutils.spec" <<EOF
Name:           thinkutils
Version:        ${VERSION}
Release:        1
Summary:        ThinkPad fan control, battery care and system monitoring
License:        LGPL-3.0-or-later
URL:            https://github.com/vietanhdev/ThinkUtils
BuildArch:      ${RPM_ARCH}

Requires:       ${RPM_REQUIRES}
Recommends:     lm_sensors
Suggests:       clamav

%description
ThinkUtils is a native desktop utility for Lenovo ThinkPad laptops running Linux.

%prep
%{__mkdir_p} %{_builddir}/thinkutils
%{__tar} -xzf %{SOURCE0} -C %{_builddir}/thinkutils

%install
rm -rf %{buildroot}
%{__mkdir_p} %{buildroot}
cp -a %{_builddir}/thinkutils/. %{buildroot}/

%files
/usr/bin/thinkutils
/usr/lib/thinkutils/thinkutils-fan-control
/usr/share/polkit-1/rules.d/50-thinkutils.rules
/usr/share/applications/thinkutils.desktop
/usr/share/icons/hicolor/128x128/apps/thinkutils.png
/usr/share/licenses/thinkutils/LICENSE

%changelog
EOF
    rpmbuild --define "_topdir ${top}" --define "_buildrootdir ${root}" \
        -bb "${top}/SPECS/thinkutils.spec" >/dev/null
    local built
    built="$(find "${top}/RPMS" -name '*.rpm' | head -n 1)"
    [ -n "${built}" ] || { echo "ERROR: rpmbuild produced no RPM" >&2; return 1; }
    cp "${built}" "${OUT}/thinkutils-${VERSION}.${RPM_ARCH}.rpm"
    echo "    ${OUT}/thinkutils-${VERSION}.${RPM_ARCH}.rpm"
}

# --- AppImage ---------------------------------------------------------------
build_appimage() {
    local appdir="${WORK}/ThinkUtils.AppDir"
    rm -rf "${appdir}"
    mkdir -p "${appdir}/usr/bin" \
             "${appdir}/usr/share/applications" \
             "${appdir}/usr/share/icons/hicolor/128x128/apps"
    cp "${BIN}" "${appdir}/usr/bin/thinkutils"
    if command -v strip >/dev/null 2>&1; then
        strip --strip-unneeded "${appdir}/usr/bin/thinkutils" 2>/dev/null || true
    fi
    cp thinkutils.desktop "${appdir}/usr/share/applications/thinkutils.desktop"
    cp icons/128x128.png "${appdir}/usr/share/icons/hicolor/128x128/apps/thinkutils.png"
    cp icons/128x128.png "${appdir}/thinkutils.png"
    ln -sf thinkutils.png "${appdir}/.DirIcon"
    cat > "${appdir}/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/thinkutils" "$@"
EOF
    chmod +x "${appdir}/AppRun"
    cp thinkutils.desktop "${appdir}/thinkutils.desktop"

    local appimage="${OUT}/thinkutils_${VERSION}_${APPIMAGE_ARCH}.AppImage"
    local tool_arch="${APPIMAGE_ARCH}"
    [ "${tool_arch}" = "amd64" ] && tool_arch=x86_64
    [ "${tool_arch}" = "arm64" ] && tool_arch=aarch64
    if command -v appimagetool >/dev/null 2>&1; then
        ARCH="${tool_arch}" appimagetool --no-appstream "${appdir}" "${appimage}" >/dev/null
    elif command -v mksquashfs >/dev/null 2>&1 && [ -n "${APPIMAGE_RUNTIME:-}" ] && [ -f "${APPIMAGE_RUNTIME}" ]; then
        # Self-contained fallback: an AppImage type-2 is a squashfs image with an
        # ELF runtime stub prepended. APPIMAGE_RUNTIME points at a pre-fetched
        # runtime (e.g. from AppImage/appimagetool's squashfs-root/).
        mksquashfs "${appdir}" "${WORK}/payload.squashfs" -noappend -comp zstd -quiet >/dev/null
        cat "${APPIMAGE_RUNTIME}" "${WORK}/payload.squashfs" > "${appimage}"
    else
        echo "ERROR: appimagetool not found; install it or set APPIMAGE_RUNTIME to a type-2 runtime stub" >&2
        return 1
    fi
    chmod +x "${appimage}"
    echo "    ${appimage}"
}

mkdir -p "${OUT}"

FORMATS="${FORMATS:-deb rpm appimage}"
for fmt in ${FORMATS}; do
    case "${fmt}" in
        deb) build_deb ;;
        rpm) build_rpm ;;
        appimage) build_appimage ;;
        *) echo "ERROR: unknown FORMATS entry '${fmt}'" >&2; exit 1 ;;
    esac
done
echo "==> Packages written to ${OUT}"
