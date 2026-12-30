# CLAUDE.md

This file provides guidance when working with this repository.

## Build and development

```bash
cargo build                              # Native GPUI app (X11/Wayland)
cargo run -- --view home                 # Launch one of the nine views
cargo check                              # Fast Rust compile check
cargo test                               # Library, binary and integration tests
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
./scripts/package-linux.sh               # Native .deb, .rpm and AppImage staging
./scripts/build-deb.sh                   # Native .deb into target/package/
./scripts/install-local.sh               # Build/install .deb (or --user for XDG)
./scripts/upgrade.sh                     # Legacy dpkg build-and-install entry point
npm ci && npm run validate               # Documentation lint and formatting
```

Linux development needs the GPUI runtime stack: X11/xkbcommon/XCB, Wayland,
fontconfig, OpenSSL, EGL/Vulkan and Mesa VA drivers. The rustc version is pinned
in `rust-toolchain.toml`. Packaging requires `cargo-deb`, `rpmbuild` and
AppImage tooling as documented in `docs/development/packaging.md`.

## Version bumping

Update all declarations together with `./scripts/bump-version.sh X.Y.Z`, or
check them with `./scripts/bump-version.sh --check`. This covers `package.json`,
both `package-lock.json` version fields, root `Cargo.toml`, the `thinkutils`
entry in `Cargo.lock`, and the AUR/COPR package manifests. Run `cargo check` to
refresh `Cargo.lock` after editing the manifest. Tag a release as `vX.Y.Z`
only after the version check and test suite pass.

## Architecture

**Native GPUI desktop app** over the shared Rust `thinkutils_lib` hardware
service library. There is no webview, Tauri runtime, or JavaScript UI. The
documentation site in `docs/` still uses VitePress.

- `src/main.rs` — command-line entry, GPUI window and single-instance handoff.
- `src/ui/` — shell, polling/state, the nine operator views, dialogs and
  asynchronous action dispatch. All hardware I/O runs off the paint thread.
- `src/widgets.rs`, `src/theme.rs`, `src/input.rs` — native controls, focused
  keyboard access, theme and inline text editing.
- `src/desktop.rs`, `src/tray.rs` — desktop integration and session tray.
- `src/fan_curve.rs`, `src/fan_control.rs` — serialized cooling control,
  watchdog re-arming, auto restoration and fan helper permissions.
- `src/settings.rs` — compatible, atomic JSON persistence. Unknown keys are
  preserved, and unreadable files are not overwritten.
- `src/permissions.rs`, `src/battery.rs`, `src/performance.rs`,
  `src/monitor.rs`, `src/security.rs`, `src/sync.rs`, `src/mcp.rs` — shared
  system features, also loaded by the tests and examples.

## Permission model

System changes run unprivileged. Root operations require `pkexec` and the
validated helper installed by `permissions.rs::setup_permissions()`; its tight
polkit rule permits only that helper. Sysfs permissions reset on reboot and
are non-critical. Permission checks use the installed helper, not root-only
polkit files. Performance settings are not applied automatically at startup.
Fan settings are restored only when access is already configured.

`permissions.rs` is the authority for helper and polkit paths, and
`tests/packaging.rs` checks every package format against it. Regenerate the
derived files with `cargo run --example gen-packaging -- packaging` after
changing those definitions.

## Rules

- Never add Claude as a co-author in git commits.
