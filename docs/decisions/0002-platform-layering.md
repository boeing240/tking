# ADR 0002: Platform layering

- **Status:** accepted
- **Date:** 2026-12-12

## Context

Windows ships first, but macOS and Linux are planned. Rewriting session logic
per platform would make the second and third ports expensive.

## Decision

Split the codebase into layers with explicit boundaries:

- `crates/core` — session logic and traits (`Pty`, `Renderer`, `Window`,
  `Clipboard`, `FontProvider`, `Clock`). Compiles anywhere; no OS APIs.
- `crates/ui`, `crates/font` — shared implementations above those traits.
- `crates/app` — platform adapters and the binary. Windows adapter first.

A platform is added by implementing the traits in `crates/app` plus a
renderer in `crates/ui`; `core` does not change.

## Consequences

- Trait design matters early; the first Windows implementation will reveal
  which abstractions are wrong, so traits stay minimal until M5.
- Cross-platform CI (`cargo check --target …`) catches accidental OS coupling.
