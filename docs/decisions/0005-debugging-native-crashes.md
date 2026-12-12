# ADR 0005: Diagnosing native crashes without a debugger install

- Status: accepted
- Date: 2026-12-12

## Context

Terminal callbacks (`bell`, `write_pty`, `title_changed`) crash with
`STATUS_ACCESS_VIOLATION` (exit `0xC0000005`) inside `ghostty_terminal_vt_write`.
The C API path is verified good (a C repro against the same DLL fires `bell`
and `write_pty` correctly), so the fault is in our Rust trampoline path.

This machine has **no debugger**: no `winget`/`choco`/`scoop`, no `cdb`, no
`gdb`, and `rust-gdb.exe` is not provided by the GNU host toolchain. Earlier
attempts to "fix" the callbacks by editing and re-running were blind
experiments — the loop the project rules forbid.

## Decision

- **Read the vendored Zig source first.** `vendor/dist/libghostty-vt-1.1.0/src/`
  contains the exact implementation of `ghostty_terminal_set`, `Effects`,
  `wrap()` and `vt_write`. Confirm the calling convention and option semantics
  from source, not from guesses.
- **Reproduce in C against the same DLL** (`zig cc`, `ghostty/vt.h`) to prove
  the library path works before blaming our bindings. This isolates "library
  bug" from "Rust ABI bug".
- **Use a self-contained mini-debugger** (`DebugActiveProcess` +
  `WaitForDebugEvent`, compiled with the in-box `csc.exe`) to capture the
  second-chance exception record (`ExceptionAddress`, access type, fault
  target) and thread context. It lives in `%TEMP%\opencode`, not the repo.
- Do **not** add debugger tooling to the repository; the harness is a local
  diagnostic, not a build dependency.

## Alternatives considered

- `winget install Microsoft.WinDbg`: not available (no package manager).
- MinGW `gdb` download: possible but heavier than the in-box debug API for a
  single fault address.
- Blind experiments: rejected by the anti-loop rule and already proven
  unproductive.

## Consequences

- The crash diagnosis is evidence-driven: we know it is a second-chance AV
  at a specific image offset, not a guess.
- The mini-debugger must handle `DBG_CONTINUE` (not `DBG_EXCEPTION_NOT_HANDLED`)
  for the first AV, or the process is re-raised in a tight loop.
- Follow-up: finish the trampoline diagnosis and land the callbacks + tests
  in `crates/vt-sys`.
