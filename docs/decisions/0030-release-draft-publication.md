# ADR 0030 — Release candidate draft and publication

Status: accepted, 2026-12-27.

## Context

[ADR 0010](0010-windows-release.md) made `release.yml` build, sign and
publish the ZIP, installer and `SHA256SUMS` in one run. Nothing could
download and verify those exact files before users received them, and a
tag push rebuilt the artifacts instead of publishing a verified candidate.

## Decision

A tag push or a manual `release.yml` run builds the artifacts from that
commit and creates or updates the release as a **draft**; it uploads only
missing assets, so a draft keeps the first build of a version. The draft
assets are downloadable with `gh release download vX.Y.Z` and stay
unchanged when the draft is published.

`workflow_dispatch` with the `publish` input set publishes the existing
draft without rebuilding: the `publish` job resolves the tag (tag ref or
`v<version>` from `Cargo.toml`), checks that the release is a draft and
holds the ZIP, the installer and `SHA256SUMS`, then runs
`gh release edit <tag> --draft=false`. Publication creates the tag at the
draft's target commit when it does not exist yet.

## Consequences

- The ZIP and installer verified on a clean VM are the ones users
  download; rebuilding them means a new version and a new draft.
- A tag push no longer publishes by itself: a maintainer publishes the
  draft after the check. A bad draft is deleted and replaced by a new
  version.
- The workflow dispatch path needs a new version to be exercised; an
  already published tag keeps its assets.
