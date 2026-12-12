# ADR 0006: PTY layer — own Win32 ConPTY behind a core trait

- Status: accepted
- Date: 2026-12-12

## Context

M2 needs a pseudo-terminal on Windows: spawn `pwsh`/`cmd`, read its output
into `ghostty_terminal_vt_write`, write encoded keys back, resize. The
architecture requires `crates/core` to stay free of OS APIs, so the platform
implementation sits behind a trait.

Options researched on 2026-12-12:

- **`portable-pty` 0.9.0** (wezterm, MIT). Works, but pulls ~12 crates
  including `winapi 0.3` (last release 2020) and hard-codes the ConPTY flags
  `PSEUDOCONSOLE_INHERIT_CURSOR | PSEUDOCONSOLE_RESIZE_QUIRK |
  PSEUDOCONSOLE_WIN32_INPUT_MODE`, so the host cannot choose plain VT input.
  Its last two releases are 2023-03 and 2025-02.
- **`conpty` 0.7.0**: thin wrapper over `windows 0.54`, one maintainer, last
  release 2024-09. No cross-platform path.
- **Own ConPTY on `windows-sys`**: `windows-sys` has no runtime
  dependencies and exposes exactly the documented API: `CreatePipe`,
  `CreatePseudoConsole`/`ResizePseudoConsole`/`ClosePseudoConsole`,
  `InitializeProcThreadAttributeList`/`UpdateProcThreadAttribute`,
  `CreateProcessW`. The MIT-licensed portable-pty Windows module (~350 lines)
  is a readable reference for handle lifetime and ordering.
  Version matters on this host: `0.60.x` ships prebuilt import libraries
  through `windows-targets`, while `0.61+` switched to `windows-link`
  (raw-dylib), which calls `dlltool` on the `windows-gnu` target and that
  tool is not part of the Rust toolchain installed here.

Microsoft's docs require the two ConPTY channels to be serviced on separate
threads and warn that `ClosePseudoConsole` can deadlock when the output side
is not drained.

## Decision

- `crates/core` defines `PtySize`, `CommandSpec`, and the `PtySystem`/`Pty`
  traits (reader, writer, resize, try_wait, kill). No OS imports.
- `crates/pty` implements `WinPtySystem` on `windows-sys` (`0.60`), with
  documented flags (`0`), `STARTUPINFOEX` +
  `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`, and `OwnedHandle`/`File` ownership;
  handles passed to `CreatePseudoConsole` are closed after `CreateProcessW`.
  Non-Windows targets get a stub that returns `Unsupported`, so the
  workspace still builds everywhere.
- `CreateProcessW` gets a null application name and resolves the program from
  the first command-line token, because a bare application name is not
  searched through `PATH`.
- `TerminalCallbacks` in `crates/vt-sys` becomes closure-based
  (`Box<dyn FnMut>`), because a `fn` pointer cannot capture the pty writer.
  The callbacks allocation is leaked from its `Box` into a raw pointer and
  freed in `Drop`, so the `userdata` address is stable and not aliased by
  `&mut Terminal`.
- Start with flags `0` (documented behavior). If resize artifacts appear on
  older Windows builds, `PSEUDOCONSOLE_RESIZE_QUIRK` is the known workaround;
  win32-input-mode (`PSEUDOCONSOLE_WIN32_INPUT_MODE` plus
  `GhosttyKeyEncoderOption::Win32Input`) stays an opt-in later, not a
  hard-coded default.
- Two ConPTY details, verified against a C repro on this machine:
  - The `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` value is the `HPCON` itself,
    not a pointer to it. Passing `&hpc` hands the kernel a stack address as
    the console handle and the child dies with `0xC0000142`.
  - The child needs `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE` for
    all three std handles; without it the child inherits the host's handles
    and writes past the pseudoconsole (nothing arrives on the output pipe).

## Alternatives considered

- `portable-pty`: faster to integrate and covers Unix `openpty`, but the
  fixed flags and the `winapi 0.3` dependency are the two things this project
  would have to work around. Keep it as the fallback if ConPTY ownership
  proves costly.
- `conpty` crate: less control than writing the ~350 lines, and still a
  dependency with weak maintenance.

## Consequences

- One new dependency (`windows-sys` 0.60 plus `windows-targets`,
  Windows-only) and ~400 lines of unsafe code confined to `crates/pty`.
- Full control over ConPTY flags, handle close order and resize, which is
  where terminal hosts usually break.
- The Unix PTY backend for M8 is a separate small module on `nix`, not a
  reason to adopt a cross-platform dependency now.
