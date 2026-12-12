# Project memory and working rules

These rules keep context alive across chats. The chat is disposable; files in
the repository are the source of truth.

## Session ritual

- **Start of session:** read `docs/state.md`, `docs/ROADMAP.md`,
  `docs/architecture.md`, this file, and recent ADRs in `docs/decisions/`.
  Summarize current position and confirm before starting non-trivial work.
- **End of session:** update `docs/state.md` (goal, done, in progress, next
  step, pitfalls, files touched), add an ADR for any architectural decision,
  update `docs/ROADMAP.md` if a milestone moved, then **commit and push**
  immediately — no confirmation needed.

## Work cycle

- Research first (`research`, `codebase-research`, `compare-options`), then
  plan (`plan`), wait for approval, then execute (`execute`).
- Verify with `test` and check with `review` before `commit`/`pr`.

## Rules

- Never put secrets, tokens, or credentials in memory/docs files.
- Keep `docs/state.md` short and current; overwrite stale content.
- Do not edit or delete files that look like uncommitted user work without
  investigating first.
- Platform code lives behind traits; `crates/core` must not import OS APIs.
