# Architecture

ThinkUtils is a native Linux desktop app: a Rust backend (`thinkutils_lib`)
driving a **GPUI** window (X11/Wayland + Vulkan via Mesa). There is no webview,
JavaScript frontend or Tauri layer.

## Overview

```mermaid
graph LR
    UI["GPUI Window\nsrc/ui/ (Rust)"] --> Actions["Actions / State"]
    Actions --> Backend["Rust services\nthinkutils_lib"]
    Backend --> Sysfs["/sys/**"]
    Backend --> Proc["/proc/acpi/ibm/fan"]
    Backend --> Sensors["lm-sensors"]
    Backend --> Pkexec["pkexec / fan helper"]
    Tray["Tray icon (ksni)"] --> Actions
    Mcp["MCP server (streamable HTTP)"] --> Backend
```

## Code layout

| Path | Purpose |
| --- | --- |
| `src/main.rs` | GPUI entry point, window setup, CLI flags, single-instance socket |
| `src/lib.rs` | Library crate shared by the app, examples and tests |
| `src/ui/` | Shell, nine native views, modal layouts and keyboard bindings |
| `src/input.rs`, `src/widgets.rs`, `src/theme.rs` | Inline editor primitive, controls and theme |
| `src/desktop.rs`, `src/tray.rs` | Desktop helpers, single-instance socket and session tray |
| `src/tray.rs`, `src/desktop.rs` | Tray integration, XDG desktop helpers |
| `src/fan_control.rs` | Manual fan speed via `/proc/acpi/ibm/fan`, helper/polkit generation |
| `src/fan_curve.rs` | Temperature-based auto fan control background task |
| `src/battery.rs` | Reads `/sys/class/power_supply/BAT0\|BAT1/` |
| `src/performance.rs` | CPU governor, turbo boost, power profiles via sysfs |
| `src/monitor.rs` | System stats (CPU, memory, disk, network, processes) |
| `src/permissions.rs`, `src/privileged.rs` | One-time permission setup via pkexec |
| `src/security.rs` | ClamAV integration |
| `src/sync.rs` | Google OAuth2 + Drive-based settings backup/restore |
| `src/settings.rs` | Persistent JSON settings |
| `src/system_info.rs` | Hardware information |
| `src/mcp.rs` | MCP server for AI integration |
| `examples/gen-packaging.rs` | Regenerates the helper and polkit rule from source |

All service calls return `ApiResponse<T> { success, data, error }` at the
boundary. System operations requiring root go through **pkexec** and the
package-owned fan helper (PolicyKit rule); the app itself runs unprivileged.

## Permission model

```mermaid
flowchart TD
    A["App Launch"] --> B{"Fan helper\ninstalled?"}
    B -- Yes --> C["✅ Fan control ready"]
    B -- No --> D["Show Setup dialog"]
    D --> E["User clicks Setup"]
    E --> F["pkexec — one password prompt"]
    F --> G["Install fan helper"]
    F --> H["Install polkit rule"]
    F --> I["Set sysfs permissions"]
    G & H --> J["✅ Persists across reboots"]
    I --> K["⚠️ Resets on reboot"]
```

See [Permissions](/guide/permissions) for user-facing details and
[Packaging](/development/packaging) for where each package format installs the
helper and rule.

## Development

```bash
cargo run                     # debug build, native GPUI window
cargo build --release         # release binary at target/release/thinkutils
cargo test                    # Rust tests (root manifest)
npm ci && npm run validate    # docs/repository lint + format check (optional)
./scripts/package-linux.sh    # .deb, .rpm, AppImage into target/package/
./scripts/test-gui-packages-docker.sh   # launch-test packages in containers
```

Linux build dependencies for GPUI: `libxkbcommon-dev`, `libx11-dev`,
`libxcb1-dev`, `libwayland-dev`, `libfontconfig1-dev`, `libgl1-mesa-dev`,
`libegl1-mesa-dev`, `libvulkan-dev`, `libssl-dev`, `pkg-config` (Debian names;
see CI workflows for the full install command).

## Version bumping

`./scripts/bump-version.sh X.Y.Z` updates every declaration together:
`package.json`, `package-lock.json` (both version fields), `Cargo.toml`,
`Cargo.lock`, `packaging/aur/PKGBUILD` and `packaging/copr/thinkutils.spec`.
CI runs `./scripts/bump-version.sh --check`.

After committing, tag with `git tag vX.Y.Z` and push — GitHub Actions builds
and publishes the release artifacts.
