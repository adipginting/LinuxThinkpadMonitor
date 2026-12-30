# ThinkUtils

A powerful, native desktop application that unlocks the full potential of your ThinkPad on Linux. Built with Rust and the native GPUI framework, ThinkUtils gives you complete control over fan speeds, battery health, CPU performance, and system monitoring—all through a sleek, modern interface inspired by ThinkPad's iconic design.

![ThinkUtils](https://img.shields.io/badge/platform-Linux-blue)
![License](https://img.shields.io/badge/license-LGPL%20v3-green)
![GPUI](https://img.shields.io/badge/Built%20with-GPUI-orange)

## Screenshots

### Home Dashboard
![Home Dashboard](./screenshots/home.png)

### Fan Control
![Fan Control](./screenshots/fan_control.png)

### Performance Tuning
![Performance](./screenshots/performance.png)

### System Monitor
![System Monitor](./screenshots/system_monitor.png)

### Battery
![Battery](./screenshots/battery.png)

### System Information
![System Info](./screenshots/system_info.png)

### Security
![Security](./screenshots/security.png)

### AI Integration
![AI Integration](./screenshots/ai_integration.png)

### Settings Sync
![Settings Sync](./screenshots/settings_sync.png)

## Installation

### Ubuntu/Debian (APT)

```bash
echo "deb [trusted=yes] https://gh.vietanh.dev/ThinkUtils/apt ./" | sudo tee /etc/apt/sources.list.d/thinkutils.list
sudo apt update
sudo apt install thinkutils
```

### Manual Download

Download the latest `.deb`, `.rpm`, or `.AppImage` from [GitHub Releases](https://github.com/vietanhdev/ThinkUtils/releases).

```bash
# Debian/Ubuntu
sudo dpkg -i thinkutils_*.deb

# Fedora/RHEL
sudo rpm -i thinkutils-*.rpm
```

## Features

### 🏠 Home Dashboard
Your command center for quick system adjustments. The home dashboard provides real-time monitoring and quick access to essential controls.

- **System Overview**: Real-time monitoring of CPU usage and temperature, memory usage, fan speed and mode, battery level and status
- **Power Profile Control**: Instantly switch between Power Saver, Balanced, and Performance modes to match your workflow
- **CPU Governor**: Quick access to change CPU frequency scaling policy (Powersave, Balanced, Performance)
- **Turbo Boost Toggle**: Enable or disable CPU turbo frequencies with a single click
- **Battery Threshold Display**: View current charge limit settings (e.g., 40%-80%) configured for battery longevity

### 🌀 Fan Control
Take control of your ThinkPad's legendary cooling system. Whether you need whisper-quiet operation in a library or maximum cooling for intensive workloads, ThinkUtils gives you precise control.

- **Real-time Monitoring**: Watch CPU/GPU temperatures and fan RPM update live—know exactly what's happening inside your machine
- **Multiple Control Modes**:
  - **Auto Mode**: Let the system intelligently manage cooling based on temperature (recommended for most users)
  - **Manual Mode**: Set precise fan speed levels from 0 (silent) to 7 (maximum)—perfect for finding the sweet spot between noise and cooling
  - **Maximum Mode**: Run fans at full blast for intensive tasks like video rendering or gaming
- **Fan Curve Editor**: Draw custom temperature-to-speed curves for fully automated, fine-grained control
- **Temperature Sensors**: Monitor every thermal sensor in your system—CPU cores, GPU, battery, and more
- **Permission Management**: Secure, one-time elevated access using pkexec—no need to run the entire app as root

### 🔋 Battery Management
Extend your battery's lifespan by years with intelligent charge management. ThinkUtils helps you implement the 40-80 rule that professionals use to maximize battery longevity.

- **Multi-Battery Support**: Monitor all installed batteries—perfect for ThinkPads with dual battery setups
- **Charge Thresholds**: Set custom start/stop charging limits (e.g., start at 40%, stop at 80%) to dramatically reduce battery wear and extend its useful life
- **Battery Health**: Track capacity degradation, health percentage, and total charge cycles—know when it's time for a replacement
- **Real-time Stats**: Monitor current charge level, voltage, power draw, and estimated time remaining

### ⚡ Performance Tuning
Squeeze every drop of performance from your CPU or maximize battery life—your choice. Fine-tune how your ThinkPad manages processor power and frequency scaling.

- **CPU Governor Control**: Choose your scaling policy—performance for maximum speed, powersave for battery life, schedutil for intelligent scheduling, or ondemand for dynamic adjustment
- **Power Profiles**: System-wide power management profiles that coordinate CPU, GPU, and other components for optimal performance or efficiency
- **Turbo Boost**: Toggle Intel Turbo Boost on/off—disable it to reduce heat and power consumption, or enable it for burst performance
- **Frequency Monitoring**: Watch your CPU frequency scale in real-time and see min/max ranges for each core

### 📊 System Monitor
A comprehensive system dashboard that shows you everything happening on your ThinkPad. No need for multiple terminal windows—get all your metrics in one beautiful interface.

- **CPU Usage**: Per-core utilization with frequency display and 1/5/15 minute load averages—spot bottlenecks instantly
- **Memory Stats**: RAM and swap usage with detailed breakdowns of used, available, and total memory
- **Disk Usage**: Monitor space usage across all mounted filesystems with device names and mount points
- **Network Activity**: Total bytes and packets transmitted/received for each network interface
- **Process Monitor**: View top processes by CPU and memory consumption with PID, name, and status

### 💻 System Information
Know your machine inside and out. Quick access to all your ThinkPad's hardware specifications and system details.

- **Hardware Details**: Complete specs including ThinkPad model, CPU type, total memory, and operating system
- **Kernel Version**: Current Linux kernel version—useful for troubleshooting compatibility
- **Hostname**: System identification for network management

### 🛡️ Security
Built-in security scanning powered by ClamAV.

- **Virus Scanning**: Scan files and directories for threats
- **Real-time Results**: View scan progress and detected threats

### 🤖 AI Integration (MCP Server)
Built-in MCP (Model Context Protocol) server that exposes system controls to AI assistants like Claude.

- **AI-Powered Control**: Let AI assistants monitor and adjust your ThinkPad settings
- **MCP Protocol**: Standard protocol supported by Claude Code, Claude Desktop, and other AI tools

### 🔄 Google Drive Sync
Never lose your carefully tuned settings. Sync your ThinkUtils configuration to the cloud and restore it on any ThinkPad.

- **Settings Backup**: Sync your fan mode, battery thresholds, and application preferences to Google Drive
- **Cross-Device**: Switch between multiple ThinkPads? Keep your settings consistent across all your machines
- **OAuth Integration**: Secure authentication using Google's OAuth—your credentials never touch ThinkUtils servers
- **Note**: Requires Google OAuth credentials to be configured (see [docs/development/google-oauth.md](docs/development/google-oauth.md))

## How it Works

ThinkUtils uses native Rust and GPUI rendering with a shared hardware service library:

- **Rust backend** provides blazing-fast system access and direct hardware control with minimal overhead
- **sensors command** (lm-sensors) reads temperature data from all available thermal sensors
- **/proc/acpi/ibm/fan** interface gives direct access to ThinkPad's fan controller via the thinkpad_acpi kernel module
- **pkexec** handles elevated permissions securely—only specific operations require root access, not the entire application

## Prerequisites

### Debian / Ubuntu
```bash
sudo apt install lm-sensors policykit-1
```

### Fedora / RHEL
```bash
sudo dnf install lm_sensors polkit
```

### Arch Linux
```bash
sudo pacman -S lm_sensors polkit
```

## Setup ThinkPad Fan Control

Before using ThinkUtils, you need to enable fan control:

1. Create or edit the thinkpad_acpi configuration:
```bash
sudo nano /etc/modprobe.d/thinkpad_acpi.conf
```

2. Add this line:
```
options thinkpad_acpi fan_control=1
```

3. Reboot your system or reload the module:
```bash
sudo modprobe -r thinkpad_acpi
sudo modprobe thinkpad_acpi
```

## Development

### Prerequisites
- Rust, as pinned in `rust-toolchain.toml`
- Linux runtime libraries for native X11/Wayland and Vulkan rendering

**Debian/Ubuntu:**
```bash
sudo apt install build-essential pkg-config libssl-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev \
    libwayland-dev libfontconfig1-dev libgl1-mesa-dev libegl1-mesa-dev \
    libvulkan-dev mesa-vulkan-drivers
```

**Fedora:**
```bash
sudo dnf install gcc pkgconf-pkg-config openssl-devel \
    libxkbcommon-devel libxkbcommon-x11-devel libX11-devel libxcb-devel \
    wayland-devel fontconfig-devel mesa-libGL-devel mesa-libEGL-devel \
    vulkan-loader-devel mesa-vulkan-drivers
```

### Getting Started

1. **Clone the repository:**
```bash
git clone https://github.com/vietanhdev/ThinkUtils.git
cd ThinkUtils
```

2. **Run in development mode:**
```bash
cargo run -- --view home
```

3. **Build and package for production:**
```bash
./scripts/package-linux.sh          # .deb, .rpm and AppImage
./scripts/build-deb.sh              # .deb only, on this machine's architecture
```

The native packages are written to `target/package/`. On a Debian/Ubuntu
machine, `./scripts/install-local.sh` builds and installs the `.deb`. Use
`DEB=/path/to/thinkutils_VERSION_ARCH.deb ./scripts/install-local.sh` for an
existing package; the installer checks its version and architecture. Close
ThinkUtils before replacing it.

To install only for the current user, without sudo or a system fan helper:

```bash
./scripts/install-local.sh --user
BIN=target/release/thinkutils ./scripts/install-local.sh --user  # existing binary
```

This puts the binary in `~/.local/bin` and the launcher and icon in
`~/.local/share`. Set `XDG_BIN_HOME` or `XDG_DATA_HOME` to use other locations.
Fan controls that need system permissions still need setup from within the app.

### Code Quality & Linting

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
npm ci && npm run validate  # documentation site lint and formatting
```

Pre-commit hooks run lint-staged on staged documentation files.

### Project Structure

```
ThinkUtils/
├── src/                      # Rust UI and application integration
│   ├── main.rs               # GPUI entry point and window setup
│   ├── ui/                   # Native views, shell and state
│   ├── input.rs              # Inline text editing
│   ├── widgets.rs, theme.rs  # Controls and theme
│   ├── desktop.rs, tray.rs   # Desktop integration
│   ├── fan_curve.rs          # Fan control and safety
│   └── ...                   # Other desktop integration modules
├── src/lib.rs                # Shared thinkutils_lib hardware service library
├── src/{battery,performance,monitor,permissions,security,sync,settings,mcp}.rs
├── assets/                   # Native app icons
├── packaging/                # Package formats and helper/polkit files
├── tests/                    # Integration tests and hardware fixtures
├── scripts/                  # Native build, package and release scripts
├── docs/                     # VitePress documentation site
└── screenshots/              # App screenshots
```

### Documentation

Full documentation at [thinkutils.nrl.ai](https://thinkutils.nrl.ai), or browse the `docs/` directory:
- [Getting Started](docs/guide/getting-started.md) — Setup and first run
- [Installation](docs/guide/installation.md) — Install methods
- [Permissions](docs/guide/permissions.md) — How permissions work
- [Architecture](docs/development/architecture.md) — Codebase overview
- [Packaging](docs/development/packaging.md) — Native Linux packaging
- [Google OAuth Setup](docs/development/google-oauth.md) — Cloud sync configuration
- [Icon Generation](docs/development/icons.md) — Regenerating app icons

## Usage

### Running the Application

Launch ThinkUtils from your application menu or run:
```bash
thinkutils
```

### Navigation and keyboard shortcuts

Use the left sidebar to navigate between features. Tab and Shift+Tab move through controls; Enter or Space activates a focused button. Alt+1–9 select views, Alt+Left/Right switch adjacent views, Escape closes dialogs, and Ctrl+Q quits. Shortcuts are listed in `thinkutils --help`.

The views are:
- **Home** — Quick settings and system overview
- **Fan Control** — Manage cooling and temperatures
- **Battery** — Battery health and charge thresholds
- **Performance** — CPU governor and power profiles
- **Monitor** — Real-time system resource monitoring
- **System Info** — Hardware and OS details
- **Security** — Virus scanning
- **MCP** — AI integration settings
- **Sync** — Google Drive settings backup

## Compatibility

ThinkUtils is designed for IBM/Lenovo ThinkPad laptops running Linux.

**Tested on:**
- ThinkPad T480, T490, T14
- ThinkPad X1 Carbon (various generations)
- ThinkPad P-series workstations

**Requirements:**
- Linux kernel with thinkpad_acpi module
- /proc/acpi/ibm/fan interface available

## Troubleshooting

### Fan control not working
1. Verify thinkpad_acpi is loaded:
   ```bash
   lsmod | grep thinkpad_acpi
   ```
2. Check if fan control is enabled:
   ```bash
   cat /etc/modprobe.d/thinkpad_acpi.conf
   ```
3. Verify the file exists:
   ```bash
   ls -l /proc/acpi/ibm/fan
   ```

### Permission errors
Click "Setup Permissions" in the app, or see [Permissions](docs/guide/permissions.md).

### No temperature data
Ensure lm-sensors is installed and configured:
```bash
sudo sensors-detect
sensors
```

## Contributing

Contributions are welcome! Areas for improvement:
- Support for more ThinkPad models
- UI/UX enhancements
- Bug fixes and optimizations

## License

ThinkUtils is dual-licensed:

- **LGPL v3** — For open source projects
- **Commercial License** — For commercial/proprietary projects

For commercial licensing inquiries, please contact: https://www.vietanh.dev/contact

## Credits

- Built with [GPUI](https://gpui.rs/), Zed's Rust UI framework
- Icons from Lucide

## Disclaimer

ThinkUtils modifies system fan controls. While generally safe, use at your own risk. The authors are not responsible for any hardware damage that may occur from improper use.

**Always monitor temperatures when using manual fan control.**

---

**Made with ❤️ for ThinkPad enthusiasts**
