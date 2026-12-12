# ADR-0010: Windows release packaging, signing and updates

- Status: accepted
- Date: 2026-12-12

## Context

M6 needs an installer, a signed binary, an update check and CI. The build
host has no Visual Studio, no WiX, no Inno Setup, no NSIS and no
`signtool.exe`; the toolchain is `x86_64-pc-windows-gnu`. The repository is
private, so `api.github.com/.../releases/latest` answers 404 without a token.

MSIX would need `makeappx`/`signtool` from the Windows SDK and a trusted
certificate (plus a sideloading policy) before the package installs at all.
Inno Setup is a single free download, but it is a system-wide install and
could not be verified on this host without one.

## Decision

- **Installer:** a per-user `tking-setup.exe` written in Rust
  (`crates/setup`). The release payload is embedded at build time from
  `TKING_SETUP_PAYLOAD`, so the installer is one self-contained file. It
  copies the files to `%LOCALAPPDATA%\Programs\tking`, creates a Start Menu
  shortcut through `IShellLinkW`, writes an entry under
  `HKCU\...\Uninstall\tking`, and ships `uninstall.exe`. No administrator
  rights, no external packer. Flags: `/S`, `--dir=PATH`, `--no-shortcut`,
  `--uninstall`.
- **Artifacts:** `cargo xtask package` stages
  `dist/tking-<version>-x86_64-pc-windows-gnu/` and writes the matching
  `.zip`; `cargo xtask setup` builds the installer from that stage;
  `cargo xtask checksums` writes `dist/SHA256SUMS`. `cargo xtask release`
  runs all three.
- **Signing:** `cargo xtask sign [--strict] <file>...`. It uses
  `signtool.exe` when found (`TKING_SIGNTOOL`, `PATH`, Windows Kits) and
  otherwise PowerShell's `Set-AuthenticodeSignature` with a certificate from
  `Cert:\CurrentUser\My`. The identity comes from `TKING_PFX` +
  `TKING_PFX_PASSWORD`, `TKING_CERT_SHA1` or `TKING_CERT_SUBJECT`. Without
  one the command reports that signing was skipped and succeeds, so local
  builds stay reproducible; CI passes `--strict` only when a secret exists.
- **Update check:** the app queries a configurable endpoint
  (`update-url`, default the GitHub releases API) over WinHTTP on a
  background thread with 5 s timeouts, compares the `tag_name` with the
  running version (`tking_core::Version`), and appends `— update X available`
  to the window title. `tking --check-update` runs the same check without a
  window. `update-check = false` disables it. 404, timeouts and malformed
  bodies are silent: the private repository's 404 is the expected state
  until a public endpoint exists.
- **CI:** `.github/workflows/ci.yml` runs on `windows-latest` with the GNU
  host and MinGW, installs the prebuilt `libghostty-vt` through
  `cargo xtask dist` (no Zig in CI), then runs fmt, clippy and tests.
  `release.yml` builds the same way on a `v*` tag (or manually), signs when
  the secrets are present, and publishes the zip, the setup exe and
  `SHA256SUMS` with `GITHUB_TOKEN`.

## Alternatives considered

- **MSIX** — clean install/uninstall and identity, but needs SDK tools, a
  trusted certificate and sideloading; too much friction for a personal
  terminal.
- **Inno Setup** — proven and small, but adds a system-wide dependency on
  the build host and CI, and could not be exercised here.
- **Portable zip only** — simplest, but the roadmap explicitly asks for an
  installer, and a shortcut plus an uninstall entry are what a user expects.

## Consequences

- The installer has no MSI/MSIX identity; enterprise deployment through
  Intune or the Store is out of scope.
- Signing is only as good as the certificate the maintainer provides. A
  self-signed certificate proves the pipeline but produces an untrusted
  signature on other machines.
- Update checks stay silent while the repository is private; publishing a
  release feed (public repo, Pages manifest or similar) is a separate
  decision.
- CI cannot be fully exercised locally; the first real run is a push to
  `main`, and the release job also runs through `workflow_dispatch`.
