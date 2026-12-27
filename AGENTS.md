# Project memory and working rules

These rules keep context alive across chats. The chat is disposable; files in
the repository are the source of truth.

## Session ritual

**Start — one small file, then only what the task names.**

- Read `docs/state.md` (budget 10 KB). It carries the goal, the next step,
  the live pitfalls, and pointers to the ADRs and plans that matter.
- Read nothing else up front. On demand: the ADR or plan the task cites; one
  `##` section of `docs/architecture.md` by heading; `docs/ROADMAP.md` only
  when picking the next milestone.
- `docs/history.md` is evidence (run ids, measurements, old pitfalls). Read a
  section by offset when a past run or fix is actually needed — never at
  start.
- A fix starts with a five-line brief (symptom, repro, file, acceptance,
  check) and reads the named function, not the crate. Breadth goes through
  the `explore` subagent.

**End.**

- Update `docs/state.md`: goal, now, next step, live pitfalls. Evidence goes
  into `docs/history.md` under its milestone; a decision goes into a new ADR.
- `docs/state.md` over 10 KB is a bug: trim it in the same session.
- Update `docs/ROADMAP.md` if a milestone moved, then **commit and push**
  immediately — no confirmation needed.

## Documentation structure

- Keep `docs/state.md` as the session handoff for the goal, current status,
  next step, and live pitfalls. Preserve working context when updating it.
- Keep milestone status in `docs/ROADMAP.md`, implementation reference in
  `docs/architecture.md`, and run evidence and completed work in
  `docs/history.md`. Preserve the evidence that explains past milestones.
- Keep implementation plans in `docs/plans/` and decisions in
  `docs/decisions/` in the repository that owns them. Link to the owning
  repository for plans maintained elsewhere. Every plan is listed in
  `docs/plans/README.md`.
- Headers are fixed: a plan starts with `# Title`, a blank line, then
  `Status: active|done|superseded, YYYY-MM-DD.` followed by the details; an
  ADR starts with `# ADR NNNN — Title`, a blank line, then
  `Status: accepted, YYYY-MM-DD.` followed by optional details.

## Work cycle

- Research first (`research`, `codebase-research`, `compare-options`), then
  plan (`plan`), wait for approval, then execute (`execute`).
- **Subagents are part of the cycle, not optional.** Use `explore` to map
  files and call sites before editing an unfamiliar area, a `general`/category
  subagent for parallel or independent checks, and a reviewer before commit
  on changes beyond a trivial fix. Do not do broad searches, multi-file
  reviews or independent experiments in the main context when a subagent
  can return the summary. One atomic item still owns the session; subagents
  are its workers, not extra items. If an item truly needed no subagent,
  say so in the final report with the reason.
- **One atomic item per session, then handoff.** Pick exactly one
  independent item from the plan, implement and verify it, update
  `docs/state.md` and `docs/history.md`, and commit/push. The next item
  starts in a fresh session from `docs/state.md`; do not batch several
  items into one session or carry context across items. A release bump,
  tag and catalog update is its own atomic step at the end of a release.
- Verify with `test` and check with `review` before `commit`/`pr`.

## Rules

- Never put secrets, tokens, or credentials in memory/docs files.
- Do not edit or delete files that look like uncommitted user work without
  investigating first.
- Platform code lives behind traits; `crates/core` must not import OS APIs.
- Run all project checks against the current tip of `origin/main`, not the
  latest release or tag. Before testing, fetch `main` and verify the checkout
  matches the fetched commit; record the tested commit in `docs/history.md`.
  For package acceptance, use the ZIP and installer built from that commit.
- Every fix gets a release tag: a hotfix bumps the patch (`vX.Y.Z+1`), a
  feature bumps the minor (`vX.Y+1.0`); the tag sits on the release commit.
- Before releasing a new version, always run the full test suite: `cargo
  test --workspace`, the VM clipboard suite `cargo test -p tking-app
  --features vm-tests --test vm`, and the ignored windowed QA `cargo test -p
  tking-app --lib -- --ignored agent_tests::` with the QA profile from
  `docs/state.md`. Record the results in `docs/history.md`.
