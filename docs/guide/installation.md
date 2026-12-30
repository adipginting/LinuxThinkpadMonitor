# Installation

## Ubuntu/Debian (APT Repository)

The easiest way to install and keep ThinkUtils updated:

```bash
echo "deb [trusted=yes] https://gh.vietanh.dev/ThinkUtils/apt ./" | sudo tee /etc/apt/sources.list.d/thinkutils.list
sudo apt update
sudo apt install thinkutils
```

## Manual Download

Download the latest `.deb`, `.rpm`, or `.AppImage` from [GitHub Releases](https://github.com/vietanhdev/ThinkUtils/releases).

::: code-group
```bash [Debian/Ubuntu]
sudo dpkg -i thinkutils_*.deb
```

```bash [Fedora/RHEL]
sudo rpm -i thinkutils-*.rpm
```

```bash [AppImage]
chmod +x ThinkUtils_*.AppImage
./ThinkUtils_*.AppImage
```
:::

## Build from Source

### Prerequisites

- Rust, pinned in `rust-toolchain.toml`
- Node.js and npm only for the VitePress docs and repository lint checks

::: code-group
```bash [Debian/Ubuntu]
sudo apt install build-essential pkg-config libssl-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev \
    libwayland-dev libfontconfig1-dev libgl1-mesa-dev libegl1-mesa-dev \
    libvulkan-dev mesa-vulkan-drivers
```

```bash [Fedora]
sudo dnf install gcc pkgconf-pkg-config openssl-devel \
    libxkbcommon-devel libxkbcommon-x11-devel libX11-devel libxcb-devel \
    wayland-devel fontconfig-devel mesa-libGL-devel mesa-libEGL-devel \
    vulkan-loader-devel mesa-vulkan-drivers
```
:::

### Build

```bash
git clone https://github.com/vietanhdev/ThinkUtils.git
cd ThinkUtils
cargo build --release            # native GPUI binary at target/release/thinkutils
./scripts/package-linux.sh       # .deb, .rpm and AppImage into target/package/
```

The app is native GPUI (X11/Wayland + Vulkan via Mesa); there is no Tauri
bundler or npm build step. Runtime packages are listed in
[packaging](/development/packaging).

For a local Ubuntu/Debian install, build a `.deb` for this architecture or
install it in one step (close ThinkUtils first):

```bash
./scripts/build-deb.sh       # target/package/thinkutils_VERSION_ARCH.deb
./scripts/install-local.sh   # build and install that package with apt
```

Set `DEB=/path/to/package.deb ./scripts/install-local.sh` to install a `.deb`
you already built. For a per-user install, without sudo or system fan helper
installation, run `./scripts/install-local.sh --user`. This builds the release
binary and installs it to `~/.local/bin/thinkutils`, with the launcher and icon
under `~/.local/share`. Override those directory roots with `XDG_BIN_HOME` and
`XDG_DATA_HOME`; reuse an existing binary with
`BIN=target/release/thinkutils ./scripts/install-local.sh --user`. Fan controls
that require system permissions still need setup inside the app.

The older `./scripts/upgrade.sh` entry remains and builds the `.deb` before
using `dpkg`.

## Compatibility

ThinkUtils is designed for IBM/Lenovo ThinkPad laptops running Linux.

**Tested on:**
- ThinkPad T480, T490, T14
- ThinkPad X1 Carbon (various generations)
- ThinkPad P-series workstations

**Requirements:**
- Linux kernel with `thinkpad_acpi` module
- `/proc/acpi/ibm/fan` interface available
