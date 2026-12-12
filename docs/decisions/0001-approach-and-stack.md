# ADR 0001: Approach and stack

- **Status:** accepted
- **Date:** 2026-12-12

## Context

The user wants one terminal tool that works on Windows, macOS and Linux,
starting with Windows. Ghostty itself is not ported to Windows: upstream
states Windows support for the core app is no longer a priority and points
people at `libghostty-vt` and custom builds as the way forward.

## Decision

Build our own application on the `libghostty-vt` core, written in Rust.

- Terminal core: `libghostty-vt` (MIT), built from the official `vt-1.1.0`
  tarball with Zig.
- Language: Rust for everything above the C ABI.
- Rendering: Direct3D 11 on Windows (wgpu first, a hand-written D3D11
  backend if wgpu proves limiting). Metal and Vulkan later.
- Windowing/input: `winit`.
- Build orchestration: `cargo xtask`.

## Consequences

- We get a battle-tested VT parser, screen model and input encoders for free.
- We own the GUI: windows, tabs, splits, fonts, renderer, installers.
- The core is stable (1.x ABI) but we must pin the Zig version used to build
  it, since pre-1.0 Zig changes break builds between minors.
- No Ghostty branding; the project is independent.
