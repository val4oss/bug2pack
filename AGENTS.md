# AGENTS

Instructions for every AI agent working on bug2pack. Read this file first,
then the documents it points to. They are the source of truth; this file
only tells you how to use them.

## Cardinal rules

- All sources and documentation files are in English and lines should not
  exceed 80 characters.
- Before any task, read [GLOSSARY.md](GLOSSARY.md),
  [docs/TDD.md](docs/TDD.md) and every ADR in [docs/adr/](docs/adr/).
- Never silently deviate from the TDD or an ADR. If a task conflicts with
  them, stop and ask the user.
- `docs/TDD.md` is the **Technical Design Document**, not "test-driven
  development".
- Add in [CHANGELOG.md](CHANGELOG.md) changes entries.

## Sources of truth

| Question | Where |
|----------|-------|
| What does a word mean? | `GLOSSARY.md` |
| What are we building and how? | `docs/TDD.md` |
| In which order, and when is a step done? | `docs/PLAN.md` |
| Why was it built this way? | `docs/adr/` |
| What does the app actually do? | the code |

## Domain language

- Use glossary terms exactly, in code, comments, docs, commits and UI
  text: `Bug`, not "issue" or "ticket"; `Package Link`, not "linked
  package". Never use a word listed under _Avoid_.
- Type and module names follow the glossary (`BugId`, `PackageLink`,
  `ChangelogReference`, ...).
- If a new domain concept appears, propose a term to the user and, once
  agreed, add it to `GLOSSARY.md` in the same change. The glossary holds
  definitions only, never implementation details.

## Architecture rules

See [ADR 0002](docs/adr/0002-workspace-crate-per-layer.md) and the TDD.

- `b2p-domain`: pure. No I/O, no async, no dependency on other `b2p-*`
  crates.
- `b2p-app`: use cases and port traits; depends on `b2p-domain` only.
- Adapters (`b2p-bugzilla`, `b2p-obs`, `b2p-store`, `b2p-fake`, future
  `b2p-<tracker>`): implement ports from `b2p-app`; never depend on each
  other or on `b2p-tui`.
- `b2p-tui`: depends on `b2p-app` only, never on an adapter. Its tests
  may use `b2p-fake` as a dev-dependency.
- `bug2pack` (binary `b2p`): the only place where adapters are wired.
- A new Bug Tracker is a new crate, never a change in the core.

## Non-negotiables

These protect the user's data and public Bugs. Never weaken them, even
temporarily.

- Tests and development never write to a real Bug Tracker or Build
  Service. Use fake adapters, `wiremock` or `b2p --mock`.
- Every write shows a summary and needs confirmation. No bypass flag.
  Comments cannot be deleted from Bugzilla.
- Annotations are never sent to a Bug Tracker
  ([ADR 0001](docs/adr/0001-annotations-are-local-only.md)).
- `annotations.db` is never deleted or reset by code; its migrations must
  preserve data. `cache.db` is disposable.
- Secrets are never logged. The Bugzilla API key travels in the
  `X-BUGZILLA-API-KEY` header and as an `api_key` query parameter
  (needed for Bugzilla < 5.1.2, such as SUSE Bugzilla 5.0.6, which does
  not support header-based API key authentication); logging redaction
  ensures it never appears in log files.
- A Reply to a Private Comment is private unless the user explicitly
  makes it public.

## Process

- Follow [docs/PLAN.md](docs/PLAN.md) in order. Do not start a phase or
  slice before the previous one meets its "Done when" list.
- Every feature comes with tests at the right level (see the TDD's Testing
  Strategy):
  - use cases: fake adapters
  - adapters: `wiremock` with anonymised fixtures
  - views: `TestBackend` + `insta` snapshots
- Tests must not need network access or real credentials.
- Fixtures must be anonymised: no real emails, names or private Bug
  content.

## Keeping the docs alive

- A change to the design goes into `docs/TDD.md` in the same change.
- A decision that is hard to reverse, surprising without context, and the
  result of a real trade-off gets an ADR in `docs/adr/` (next number,
  short: what was decided and why). If it replaces an earlier ADR, the new
  one mentions it under Considered Options and the old one is deleted.
- Do not duplicate definitions across documents; link instead.

## Rust conventions

- Edition 2024, MSRV 1.89. Do not use features newer than the MSRV.
- Only use the dependencies approved in the TDD (Dependencies section).
  Ask before adding another one; it must be vendorable (`cargo vendor`,
  OBS packaging) and licensed compatibly with AGPL-3.0-or-later (MIT,
  Apache-2.0, BSD, MPL-2.0, ... are fine).
- Errors: `thiserror` in library crates, `color-eyre` in the binary only.
  No `unwrap()`/`expect()` on network, file or user input.
- Logging: `tracing`; never `println!` (stdout belongs to the TUI).
- Before declaring work done:

  ```sh
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```

## Skills

If your harness provides them, use these skills:

- `rust-skills` for Rust code
- `ratatui` for TUI code
- `domain-modeling` for glossary and ADR work
- `v4o-commit` for commits
