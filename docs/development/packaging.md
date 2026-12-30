# Packaging

ThinkUtils ships to four channels. All of them install the same three things: the
binary, a package-owned fan helper, and a polkit rule scoped to that helper.

| Channel | Source | Helper path |
| --- | --- | --- |
| `.deb` / `.rpm` / AppImage | `scripts/package-linux.sh` | `/usr/lib/thinkutils/` |
| AUR | `packaging/aur/PKGBUILD` | `/usr/lib/thinkutils/` |
| COPR | `packaging/copr/thinkutils.spec` | `%{_libexecdir}/thinkutils/` |
| PPA | `packaging/ppa/debian/` | `/usr/lib/thinkutils/` |

The application is a native **GPUI** desktop app built with plain `cargo` from
the repository root (`Cargo.toml`, `src/main.rs`). There is no Tauri CLI,
bundler, WebView or npm build step. `package.json` remains for documentation
and lint tooling only (`npm ci && npm run docs:build`).

## Native Linux runtime dependencies

GPUI links the display/input/render stack directly, so every package format
declares the same runtime set (and the CI/packaging build installs the matching
development headers):

| Purpose | Debian/Ubuntu | Fedora/RPM | Arch |
| --- | --- | --- | --- |
| Keyboard | `libxkbcommon0`, `libxkbcommon-x11-0` | `xkbcommon`, `libxkbcommon-x11` | `libxkbcommon` |
| X11 | `libx11-6`, `libxcb1` | `libX11`, `libxcb` | `libx11`, `libxcb` |
| Wayland | `libwayland-client0` | `wayland-libwayland-client` | `wayland` |
| Vulkan / Mesa | `libvulkan1`, `mesa-vulkan-drivers`, `libgl1`, `libegl1` | `vulkan-loader`, `mesa-vulkan-drivers`, `mesa-libGL`, `mesa-libEGL` | `vulkan-icd-loader`, `mesa` |
| Fonts | `libfontconfig1` | `fontconfig` | `fontconfig` |
| TLS (Drive sync) | `libssl3` (auto) | `openssl-libs` | `openssl` |

Development headers used at build time: `libxkbcommon-dev`,
`libxkbcommon-x11-dev`, `libx11-dev`, `libxcb1-dev`, `libwayland-dev`,
`libfontconfig1-dev`, `libgl1-mesa-dev`, `libegl1-mesa-dev`, `libvulkan-dev`,
`libssl-dev` (Debian names; RPM equivalents are the `pkgconfig(...)` entries
in `packaging/copr/thinkutils.spec`).

## Local packages

```bash
./scripts/package-linux.sh            # .deb, .rpm, AppImage into target/package/
./scripts/build-deb.sh                # native .deb into target/package/
./scripts/install-local.sh            # build that .deb and install it (Debian/Ubuntu)
```

`build-deb.sh` accepts `CARGO_FLAGS` (for example `--release --locked --offline`)
and refuses to cross-package a different architecture. `install-local.sh` uses
`apt` for missing runtime dependencies and the local package, validates its
architecture, and fails if ThinkUtils is running. Set
`DEB=target/package/thinkutils_VERSION_ARCH.deb` to install an existing package
without rebuilding it.

`./scripts/install-local.sh --user` is the user-only alternative: it builds
the release binary without creating a `.deb` and installs the executable,
launcher and icon under `$XDG_BIN_HOME` and `$XDG_DATA_HOME` (defaults
`~/.local/bin` and `~/.local/share`). It does not install the fan helper or
any polkit rule, and does not ask for sudo. Set `BIN=target/release/thinkutils`
to reuse an existing binary. A launcher already pointing at a custom path is
left untouched.

`scripts/package-linux.sh` also honours `FORMATS="deb rpm appimage"` to build a
subset. An AppImage needs `appimagetool` (or `mksquashfs` plus `APPIMAGE_RUNTIME`
pointing at a type-2 runtime stub); the CI and release workflows fetch
`appimagetool` into `/usr/local/bin` when it is not packaged.

The artifact names are `thinkutils_${V}_${DEB_ARCH}.deb`,
`thinkutils-${V}.${RPM_ARCH}.rpm` and `thinkutils_${V}_${APPIMAGE_ARCH}.AppImage`
(deb: amd64/arm64, rpm: x86_64/aarch64, AppImage: amd64 on x86_64 and aarch64 on
ARM — matching `tests/release_asset_names.rs`). `release.yml` still applies the
same final names after building on the glibc 2.35 floor (`ubuntu:22.04`
container on native x86_64 and aarch64 runners).

The AppImage contains the binary plus desktop/icon metadata and an `AppRun`;
it does **not** bundle Mesa/Vulkan/X11/xkbcommon/fontconfig libraries. Those
come from the host, and `scripts/test-gui-packages-docker.sh` installs them
(the same list as the `.deb` Depends) before extracting and launching it.

## Generated files

`packaging/helper/thinkutils-fan-control` and `packaging/polkit/50-thinkutils.rules`
are **generated from the Rust source**, not written by hand:

```bash
cargo run --example gen-packaging -- packaging
```

`tests/packaging.rs` fails if the committed copies drift. That matters
because the drift is silent: a polkit rule naming a path the helper is not
installed at grants nothing while looking correct, and the app falls back to a
password prompt that reads like a permissions problem.

## The PPA is the awkward one

Launchpad builders have **no network access**, so every Rust dependency is
vendored into the source tarball:

```bash
./scripts/build-ppa-source.sh --sign-key <KEYID>
dput ppa:vietanhng/thinkutils build/ppa/thinkutils_*_source.changes
```

Things worth knowing before touching it:

- **npm is not a build dependency.** The UI is native GPUI (Rust): there is no
  JavaScript frontend build step, no bundler and no `node_modules` to vendor.
  Adding a bundler or webview would change that.
- **The vendor tree is large** (most of it non-Linux crates). Deleting non-Linux
  crates looks like an easy win and **does not work** — cargo requires a
  vendored source for every crate in `Cargo.lock`, including platform-gated
  ones it never compiles. This was tested directly.
- **Toolchain floor.** The root `rust-toolchain.toml` pins `1.100.1`; GPUI 0.3
  uses edition 2024 and several locked crates require rustc 1.89–1.95. Noble's
  default 1.75 and its `rustc-1.83` package are both too old, and resolute's
  1.93 may be too old for the current dependency tree. `build-ppa-source.sh`
  still emits the existing versioned Build-Depends template, so a noble upload
  will fail at compile time until a sufficiently new toolchain is backported or
  the crates are pin-adjusted — verify before a PPA upload.
- Pass a suitable Rust toolchain to the builder through the Debian rules template;
  the locked GPUI tree must compile with the series' rustc before upload.
- **One `.orig` tarball per version**, shared by every series. Two runs producing
  byte-different tarballs for the same version get the second rejected. Hence the
  fixed mtime, sorted entries and single-threaded `xz` — `xz -T0` is not
  byte-reproducible.
- **`dh_clean -X.orig` is load-bearing.** Without it `dh_clean` deletes cargo's
  vendored `Cargo.toml.orig` files as patch cruft, and the offline build fails a
  checksum — on Launchpad only, since a local build never runs it.

### Series

`noble`, `resolute`, `stonking`.

`noble`'s default rustc is 1.75, which cannot parse a v4 `Cargo.lock`, and the
archive's versioned `rustc-1.83` is below the GPUI 0.3 dependency tree's
minimum (see the toolchain floor note above).

**jammy (22.04) is deliberately excluded**, and not for toolchain reasons: it
ships polkit 0.105, whose JavaScript rules engine Debian and Ubuntu patched out.
The passwordless rule would be read by nothing there, so every fan change would
prompt for a password. Shipping a package whose headline feature silently
degrades is worse than not shipping it.

## Publishing

Three workflows, all `workflow_dispatch` only and all defaulting to `dry_run: true`:

| Workflow | Secret needed | Reversible? |
| --- | --- | --- |
| `publish-aur.yml` | `AUR_SSH_PRIVATE_KEY` | Yes — push again |
| `publish-copr.yml` | `COPR_API_TOKEN` | Yes — rebuild |
| `publish-ppa.yml` | `LAUNCHPAD_GPG_PRIVATE_KEY`, `LAUNCHPAD_GPG_PASSPHRASE` | **No** |

A Launchpad upload cannot be undone. A version can be superseded, never deleted,
which is why that workflow defaults to a dry run and prints every `.changes` file
before it would upload.

All three verify the git tag is **pushed** before doing anything: AUR's `source`
and COPR's `Source0` both point at the tag tarball, so a queued build would 404
partway through if the tag were only local.

### One-time setup

**AUR** — `ssh-keygen -t ed25519`, register the public half under My Account at
aur.archlinux.org, then `gh secret set AUR_SSH_PRIVATE_KEY < key`. Verify with
`ssh aur@aur.archlinux.org`; a welcome banner means it works.

**COPR** — copy the whole `[copr-cli]` block from
<https://copr.fedorainfracloud.org/api/> into `COPR_API_TOKEN`. Tokens expire; a
403 means regenerate. The workflow sets `--enable-net on` each run, because
`%build` fetches crates and mock disables builder networking by default — and
that setting lives on the *project*, so it does not travel with this repository.

**Launchpad** — the fiddliest:

1. Sign the Ubuntu Code of Conduct. Uploads are rejected without it.
2. `gpg --full-generate-key` (RSA 4096), dedicated to CI.
3. `gpg --send-keys --keyserver keyserver.ubuntu.com <KEYID>`.
4. Launchpad profile → OpenPGP keys → Import, paste the fingerprint. Launchpad
   emails an **encrypted** token; `gpg --decrypt` it and follow the link.
5. `gpg --armor --export-secret-keys <KEYID>` into `LAUNCHPAD_GPG_PRIVATE_KEY`.

The passphrase goes in `gpg.conf`, not a command-line argument, because
`dpkg-buildpackage` invokes `gpg` itself with no passphrase argument. The
gpg-agent preset approach does not work: `pinentry-mode loopback` bypasses the
agent entirely, so the preset is never consulted and signing fails headless with
"Operation cancelled".

## Version bumps

Check or update every declaration together with `scripts/bump-version.sh`.
It covers `package.json`, both `package-lock.json` version fields, root
`Cargo.toml`, the `thinkutils` entry in `Cargo.lock`, and the AUR and COPR
manifests. Run `cargo check` after a bump and commit the refreshed lockfile.

```bash
./scripts/bump-version.sh --check
./scripts/bump-version.sh 0.1.11
```

Every edit asserts it changed something — a `sed` that silently matches nothing
is indistinguishable from success until release. CI runs `--check`.
