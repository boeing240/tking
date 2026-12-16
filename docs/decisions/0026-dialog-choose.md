# 0026 — Bridge `dialog.choose`

Date: 2026-12-16
Status: accepted (implemented in 0.12.0)

## Context

Extensions could show `dialog.confirm` and `dialog.message`, but not ask
the user to pick one of several options. The agent needs that for tool
permission (`Allow once` / `Allow for session` / `Deny`), plan acceptance
and `ask_user` with options. Its inline TUI chooser works, but a native
tking dialog matches the rest of the host dialogs.

## Decision

**Additive api 1 method.** `dialog.choose` takes `{title, message,
options: [string]}` and answers `{"index": N}` or `{"index": null}` when
the user cancels. It is listed in `known_method` and mapped to the
`dialogs` permission next to `dialog.confirm`/`dialog.message`, so
existing manifests and bridges keep working and old tking answers
`unknown method`.

**Rendering.** `dialog::choose` reuses `ListDialog` with one row per
option (title only) and two buttons: `Cancel` (secondary, cancel button)
and `Choose` (primary, default). Enter therefore returns button 1 with the
selected row and Esc returns button 0; `index` is `None` unless button 1
was chosen. Params are validated in `bridge::choose_params` (message
required, options non-empty array of strings).

**Agent fallback.** The agent client (0.3.0) calls `dialog.choose` when
the bridge grants `dialogs`, and falls back to its inline `Tui::choose`
when the request fails, for example against tking 0.11 (`unknown
method`). The agent manifest keeps `min_tking 0.11.0`.
