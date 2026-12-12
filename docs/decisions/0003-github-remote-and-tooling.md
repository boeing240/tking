# ADR-0003: GitHub remote and tooling access

- Status: accepted
- Date: 2026-12-12

## Context

The repository had to be created and pushed from this machine. `gh` was not
on `PATH`, `winget` is unavailable, and the Chocolatey install failed on a
stale lock file. GitHub CLI credentials for `boeing240` already existed in
the OS keyring.

## Decision

- Repository: `boeing240/tking`, **private**, default branch `main`.
- Git remote uses **HTTPS**, authenticated by the existing `gh` token, so
  pushes work from any tool on this machine without an SSH agent.
- `gh` runs from a portable copy under `%TEMP%\opencode\gh\bin\gh.exe`;
  this is a stopgap, not a permanent install.

## Alternatives considered

- SSH remote (`git@github.com:…`) — keys work, but the account's token-based
  tooling then diverges from the git path.
- Chocolatey `gh` — blocked by an inaccessible lock in
  `C:\ProgramData\chocolatey\lib`; fixable but out of scope today.
- Creating the repo manually in the browser — slower and error-prone.

## Consequences

- Pushes depend on the `gh` token in the keyring; if it is revoked, re-run
  `gh auth login`.
- The portable `gh` lives in a temp directory and may disappear; reinstall it
  to `Program Files` or a user tools directory before relying on it daily.
- A private repo means CI and any future public docs need a visibility
  decision later.
