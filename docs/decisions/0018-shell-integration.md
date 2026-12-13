# 0018 — Shell integration, notifications and progress

Date: 2026-12-13
Status: accepted

## Context

Until M11 tking drew a terminal that knew nothing about the shell: a prompt
and a program's output were the same cells, a failed command was invisible,
there was no way to jump between prompts, and a program could not raise a
notification or show progress. The vendored libghostty-vt 1.1.0 already parses
OSC 133 (semantic prompts), OSC 9 / 777 (notifications), OSC 9;4 (progress),
OSC 7 / 9;9 (working directory) and marks the cells and rows they touch — but
the app installed no callbacks, and no Windows shell emits those sequences by
default.

The work is therefore three things: drive the library's callbacks, decide how
the window reacts, and ship a PowerShell integration that produces the
sequences. The third one turned out to be the hard part, because Windows
PowerShell draws its prompt in its own way.

## Decision

**The sequences are the interface; the script is a convenience.**
`crates/vt-sys` wraps the three callbacks (`semantic_prompt`,
`desktop_notification`, `progress`) plus `reset` and
`Terminal::cursor_at_prompt()`. Everything the window does — gutter marks,
command status, jumps, notifications, progress, click-to-move — works from
OSC 133 and OSC 9 alone, so a shell that already emits them (fish, bash with
the Windows Terminal script, zsh) gets the features with nothing from tking.
`crates/core` stays OS-free: callbacks push `SessionEvent`s into an
`Rc<RefCell<Vec<_>>>` shared with the closures, and `Session::feed` drains
them after `vt_write`.

**Prompt rows are session state, not cell state.** `SemanticPromptEvent`
carries the cursor `(x, y)` and the scroll offset at the moment the shell sent
the mark, so `Session` can keep `prompt_rows: Vec<u32>` (absolute rows, capped
at 4096) and `exit_marks: HashMap<u32, i32>` (absolute row of the input start
→ exit code, capped at 1024). `prompt_marks()` clips those rows to the
viewport and colours each one: neutral for a prompt, palette red when the
command that started there failed. A row whose first cell is blank is skipped,
so a `cls` cannot leave a bar on an empty row.

The first implementation read libghostty-vt's per-cell/row semantic prompt
instead, which is the obvious source and is wrong for this shell: Windows
PowerShell 5.1 clears the screen (`\x1b[2J`) on the first prompt of a session
*after* it has written the marks for it, and the clear drops the row's
semantic prompt with the cells. The measured stream is in
`docs/plans/m11.md`. Session bookkeeping survives a clear; the cells do not.

**Click-to-move uses the `B` mark's column.** A plain click on the cursor's
row while `cursor_at_prompt()` is true sends `Home` when the target is at or
before the input start and `Left`/`Right` otherwise (capped at 512 keys), all
through `Session::key` so application-cursor mode and the Kitty protocol stay
correct. Scanning the row for prompt cells was the first attempt and fails on
the same first prompt the clear blanked; the `B` mark reports the exact
column the shell considers the start of the input.

**The PowerShell script is an encoded command, not a file.** It is embedded
with `include_str!` and `shell::inject` appends
`-NoExit -EncodedCommand <base64 UTF-16LE>` to the configured command when the
program is `powershell`/`pwsh` and the user passed no `-Command`/`-c` of their
own. Writing the script to `%APPDATA%\tking` and dot-sourcing it was the first
attempt and dies on a default Windows machine: Windows PowerShell 5.1's
execution policy is `Restricted`, so the file is refused, while a command line
has no such gate.

**The marks are split between the prompt function and a read-line
wrapper.** The prompt function writes `OSC 9;9;<cwd>` and `OSC 133;A` before
it returns the prompt text; the wrapper around `PSConsoleHostReadLine` writes
`OSC 133;D;<exit>` and `OSC 133;B` once the text is drawn, where the cursor
already stands at the input, and `OSC 133;C` after the line is accepted.
Marks in the prompt *string* are erased on the first prompt (see above), so
they are written to the console instead of returned with the text. The split
exists because `133;A` starts a fresh line when the cursor is not in the left
margin: written after the text it lands the mark one row below the prompt,
and on a cold shell — where PSReadLine finishes loading after the first
prompt — that row is the *next* prompt's, which put a failed command's bar on
the wrong line. `133;A` therefore comes before the text and no longer clears
the input row of the command its `133;D` closes. Without PSReadLine the script
writes all the marks from the prompt function and loses only `C`.

**Notifications are a tray balloon and progress is `ITaskbarList3`.** A
`Shell_NotifyIconW` icon with `NIF_INFO` needs no WinRT, no shortcut and no
Start-menu registration, and Windows 10/11 render it as a toast. It is added
lazily on the first notification and removed on exit.
`CoInitializeEx(COINIT_APARTMENTTHREADED)` runs before the event loop and
`CoCreateInstance(TaskbarList, ITaskbarList3)` feeds `SetProgressState` and
`SetProgressValue` for the focused pane. Both live in `crates/app` behind
small modules and never fail the app. Text from the terminal is untrusted:
control characters are stripped and lengths clamped before either API.

**A finished command notifies on a policy, not always.** `CommandFinished`
carries the exit code, the duration and the command line (from `133;C`), and
the app applies `notify-on-command-finish-after` (default `5s`) and
`notify-on-command-finish = never|unfocused|always` (default `unfocused`).

## Consequences

- `crates/core` still imports no OS API; the app owns the tray, COM and the
  beep, and `SessionEvent` is plain data.
- `bell = audible|none` (default `audible`) gates the `MessageBeep` call for
  BEL; `desktop-notifications` and `progress-style` gate the other two.
- The gutter bar is 3 px in the pane's left padding and never changes the
  grid, so it cannot reflow the shell.
- `jump_to_prompt` still goes through libghostty-vt's
  `DELTA_PROMPT` scroll, so it uses the library's prompt state and can skip a
  prompt whose cells a clear blanked; `prompt_marks` does not.
- Shells other than PowerShell need their own integration to emit the
  sequences; tking never rewrites another shell's startup files.
- Windows PowerShell's startup clear is documented in `docs/plans/m11.md` and
  `docs/state.md`; if a later shell version stops clearing, nothing has to
  change.
