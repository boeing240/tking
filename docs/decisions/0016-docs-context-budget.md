# ADR 0016 — Documentation context budget

Status: accepted, 2026-12-13.

## Context

Every session used to start by reading `docs/state.md` (32.6 KB),
`docs/ROADMAP.md` (6.3 KB), `docs/architecture.md` (11.2 KB) and the three
most recent ADRs (10.6 KB) — about 61 KB, roughly 15k tokens, before the
first line of code. A fix that touched one file (the header close marks in
`crates/ui/src/lib.rs`) still paid that cost, and `state.md` grew by one
"Verified: …" block per session, so the cost rose monotonically. The roadmap
repeated the milestone closures that the ADRs already explain.

## Decision

Three tiers, one home per kind of content.

1. **`docs/state.md` is the only file read at start** — the goal; now (in
   progress, next step, last release); one line per milestone with its ADR;
   the pitfalls that still bite; a reading map. Budget: 10 KB. Over budget is
   a bug, fixed in the session that notices it.
2. **`docs/history.md` is append-only evidence** — what each milestone
   shipped, run ids, measurements, checksums, screenshots, and the full
   pitfall archive. Never read at start; read a section by offset when a past
   run or fix is actually needed. Evidence never goes into `state.md`.
3. **On demand, never by habit** — the ADR or plan a task cites; one `##`
   section of `architecture.md` by heading; `ROADMAP.md` only when picking
   the next milestone. A fix starts with a five-line brief (symptom, repro,
   file, acceptance, check) and reads the named function, not the crate.

`ROADMAP.md` keeps the milestone table and the backlog; its closure
paragraphs moved to `history.md`. `state.md` no longer lists "files
touched": `git log --stat` answers that better and costs nothing per session.

## Consequences

- Start-of-session reading drops from ~61 KB to ~6 KB (~15k → ~1.5k tokens)
  and stays flat: evidence accumulates in a file nobody reads by default.
- A regression question about an old milestone costs one search into
  `history.md` instead of permanent context.
- The ritual is enforceable: the size of `state.md` is the metric.
- Cost: two files to update at the end of a session instead of one. The split
  is mechanical — "what is true now" versus "how we know it".
