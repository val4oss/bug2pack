# Implementation Plan

This plan turns [TDD.md](./TDD.md) into ordered, verifiable work. Terms
follow [GLOSSARY.md](../GLOSSARY.md); decisions and their reasons are in
[docs/adr/](./adr/). When this plan and the TDD disagree, the TDD wins and
this plan must be fixed.

## How to read this plan

- **Phases 0 to 4** build the foundation: tooling, domain, ports, fakes,
  test harness. They deliver no user-visible feature.
- **Slices 1 to 7** each deliver a feature end to end, through all layers.
  A slice starts only when the previous one is done.
- **Release 0.1** packages the result for OBS.
- Every phase and slice ends with a **Done when** list. All its items must
  hold and `just check` must pass.
- Items marked **(D#)** refer to a decision listed at the end of this
  document.

## Phase 0: Tooling and workspace skeleton

Goal: an empty but complete workspace where `just check` passes.

- `git init`, `.gitignore` (`target/`, `vendor/`, `*.db`).
- `rust-toolchain.toml`: stable channel, components `rustfmt`, `clippy`.
- Workspace `Cargo.toml`:
  - `edition = "2024"`, `rust-version = "1.89"` **(D1)**,
    `license = "AGPL-3.0-or-later"`, shared via `[workspace.package]`.
  - Shared dependency versions in `[workspace.dependencies]`.
  - `[workspace.lints]`: `unsafe_code = "forbid"`, clippy `unwrap_used`
    and `expect_used` = `warn` outside tests.
- Crates with an empty `lib.rs` / `main.rs`: `b2p-domain`, `b2p-app`,
  `b2p-bugzilla`, `b2p-obs`, `b2p-store`, `b2p-fake` **(D2)**, `b2p-tui`,
  `bug2pack` (binary `b2p`).
- `rustfmt.toml`: `max_width = 80`.
- `deny.toml`: allowed licenses compatible with AGPL-3.0-or-later (MIT,
  Apache-2.0, BSD-2/3-Clause, ISC, MPL-2.0, Unicode-3.0, Zlib, Unlicense);
  deny unknown registries and git sources.
- `justfile`: add an `arch` recipe that checks the crate dependency rules
  of ADR 0002 and `AGENTS.md` from `cargo metadata` (normal dependencies;
  `b2p-fake` allowed as a dev-dependency) and fails on a violation; add it
  to `check`.
- CI (GitHub Actions) **(D6)**: `just check` and `just msrv` on every push
  and pull request.
- Dependencies: only the approved list in the TDD **(D7)**.

Done when:

- `just check` and `just msrv` pass locally and in CI.
- Adding `b2p-bugzilla` as a dependency of `b2p-tui` makes `just arch` fail.

## Phase 1: Domain (`b2p-domain`)

Goal: the Data Model of the TDD as pure Rust types with their rules.

- `BugId`: parse `bsc#`, `boo#` and `bnc#` **(D3)** (normalised to `bsc#`),
  `jsc#`, `gh#owner/repo#N`, bare number with a given default prefix;
  `Display` gives the canonical form.
- `Cve`: parse and validate `CVE-YYYY-NNNN...`.
- `Status` with `Openness` (`Open | Closed`).
- `Bug`: common core of the TDD, tracker-specific `extra`.
- `Comment` (`private`, `replies_to`), `NeedinfoRequest`, `ActivityEntry`.
- `Thread`: build Threads from a Bug's Comments (pure function).
- `Package`, `Codestream`, `ChangelogReference`.
- Annotations: `Tag`, `Note`, `PackageLink`.
- `SearchQuery`: classify search box input as Bug ID, email or keywords.
- `SavedSearch`, `Group`.
- `Rule`: AST, parser and evaluator for the grammar of ADR 0003, with
  clear error messages (position + expected token).
- `ChangelogReference` extraction from changelog text: Bug IDs and CVEs.

Done when:

- Unit tests cover every parser with valid, invalid and edge-case inputs
  (e.g. `boo#1` → `bsc#1`, `gh#a/b#3`, `CVE-2024-123456`).
- Rule examples from the TDD parse and evaluate as expected.
- The crate has no dependency on async, I/O or other `b2p-*` crates.

## Phase 2: Application layer (`b2p-app`)

Goal: ports and the read-only use cases needed by Slice 1.

- Port traits (async, object-safe): `BugTracker`, `BuildService`,
  `AnnotationStore`, `Cache`.
- `TrackerRegistry`: Bug Trackers keyed by Bug ID prefix; unknown prefix
  is a typed error.
- Use cases: `SearchBugs` (dispatch by `SearchQuery` kind, email search
  returns the matched role per Bug), `GetBug`.
- Typed errors (`thiserror`): unreachable, unauthorised, not found,
  invalid input.
- `AppHandle`: the boundary used by the TUI. It receives commands and
  returns events over `tokio` channels, so the TUI never awaits I/O.

Done when:

- Use cases are tested against hand-written stubs of the ports.
- `b2p-app` depends only on `b2p-domain` and generic crates.

## Phase 3: Fakes and fixtures (`b2p-fake`) (D2)

Goal: realistic data without network, for tests and `b2p --mock`.

- In-memory implementations of all four ports.
- Fixture set (JSON in domain shape), anonymised, about 30 Bugs covering:
  open and closed Bugs, CVE Bugs (`VUL-0: CVE-...: pkg: ...`), Private
  Comments, nested Replies, Needinfo Requests, Bugs matching one email in
  several roles, an unavailable Bug, long texts and Unicode.
- Fake Build Service data for a few Packages over several Codestreams,
  with changelogs that reference fixture Bugs and CVEs.
- Optional artificial latency and failure injection, to exercise loading
  and unavailable states in the TUI.

Done when:

- Fixtures load, and the fakes pass the same port contract tests that the
  real adapters will run (shared test helpers in `b2p-app`, feature
  `test-support`).

## Phase 4: Test harness

Goal: the three test layers of the TDD ready to receive tests.

- `insta` + Ratatui `TestBackend` helper: render a view at a fixed size
  and snapshot it.
- `wiremock` helper: start a mock server and load an anonymised recorded
  response.
- Port contract test suite (from Phase 3) wired for every adapter.
- `docs/TESTING.md`: where each kind of test lives, how to add a fixture,
  how to anonymise a recorded response, how to review snapshots
  (`just snap`).

Done when:

- One example test of each kind passes in `just test`.

## Slice 1: Read-only with mocks

Goal: `just mock` lets a Maintainer search and read Bugs on fake data.

- `bug2pack`: `clap` CLI with `--mock`; wiring of `b2p-fake` adapters;
  `tracing` to `$XDG_STATE_HOME/b2p/b2p.log`; `color-eyre`; panic hook
  that restores the terminal.
- `b2p-tui`:
  - App loop: `ratatui::run()`, `crossterm` event stream and `AppHandle`
    events in one `tokio::select!`; Elm-style Model / Update / View.
  - Keymap type with the default bindings of the TDD (vim + arrows);
    configurable in Slice 2.
  - Search view: input, syntax examples, detection feedback (Bug ID /
    email / keywords).
  - List + preview: columns of the TDD; sort; Filter (`/`); Split by;
    hide either panel; matched role for email searches.
  - Bug details view: all fields, Threads, Private Comments marked,
    Needinfo Requests, CVEs, Activity.
  - Status bar (messages, errors) and help (`?`).
  - Loading states for slow responses.

Done when:

- `just mock`: searching a Bug ID opens it; an email lists Bugs with
  roles; keywords list matching Bugs; Filter, sort and Split by work.
- Snapshot tests cover each view, empty and error states.
- No panic on any key in any view (a test feeds random key sequences).

## Slice 2: Real SUSE Bugzilla, read-only

Goal: `just run` shows real Bugs from SUSE Bugzilla.

- Config (`bug2pack`): load `~/.config/b2p/config.toml`; environment
  (`B2P_BZ_KEY`, `B2P_EMAIL`) wins over the file; warn when the file holds
  a key and is readable by group or others; keymap and theme overrides.
- `b2p-bugzilla`:
  - `reqwest` client, base URL `https://apibugzilla.suse.com/rest/`,
    API key in `X-BUGZILLA-API-KEY` header and `api_key` query parameter
    (needed for Bugzilla < 5.1.2).
  - Get Bugs: `GET /bug?id=...`, `/bug/{id}/comment`, `/bug/{id}/history`.
  - Search: by keywords (summary words); by email: a single request using
    boolean charts (`j_top=OR` over `assigned_to`, `reporter`, `cc`, and
    `requestees.login_name`) when searching all roles, or a targeted
    single-field request when a specific role is selected, avoiding multiple
    concurrent requests.
  - Map DTOs to the domain: Status → Openness, flags → Needinfo
    Requests, `is_private`, `(In reply to ... comment #N)` → `replies_to`,
    CVEs from alias and summary, other fields into `extra`.
  - Bugzilla error bodies (`"error": true` with HTTP 200) → typed errors.
- Logging redaction: a `tracing` layer that strips API keys from URLs
  and headers.
- Anonymous mode when no key: read-only banner; no `B2P_EMAIL`: built-in
  "...me" Saved Searches hidden (they arrive in Slice 4).

Done when:

- `wiremock` tests with recorded, anonymised responses cover every
  endpoint, error bodies, private Bugs (401/403) and anonymous access.
- The port contract suite passes for `b2p-bugzilla`.
- A test asserts that the API key never appears in log output or URLs.
- Manual check with `just run` on real public and private Bugs.

## Slice 3: Cache

Goal: fast views, staleness shown, resilient to outages.

- `b2p-store`: `cache.db` (`rusqlite`, bundled), single `entry` table of
  the TDD; recreated, not migrated, when its schema version changes.
  Asynchronous execution via `tokio::task::spawn_blocking`.
- `b2p-domain`: add `stale: bool` to `Bug` (and `SearchHit`).
- `b2p-app`: caching decorators around `BugTracker` and `BuildService`
  ports; configurable TTL per kind in `config.toml` (defaults: Bug/Comments
  10m, Search 4m, Build status 20m, Package info 1h); stale data served
  when the source is unreachable.
- Re-fetch bypassing the cache before any update (used in Slice 6).
- TUI: stale marker (`[stale]`), refresh key (`r`), per-instance reachability
  in the status bar.
- Config & wiring: `[cache]` section in `config.toml` and documentation in
  `README.md`.

Done when:

- Tests with fakes cover fresh hit, expired hit with source up, expired
  hit with source down (stale shown), miss with source down (error).
- The `check_cache` contract passes for `b2p-store`.
- Manual refresh (`r`) forces re-fetching the current view.
- Deleting `cache.db` loses nothing but speed.

## Slice 4: Saved Searches

Goal: the Maintainer's daily lists are one key away.

- Config: `[[saved_search]]` entries; built-ins *Assigned to me*,
  *Needinfo on me*, *Reported by me*, *CC'd* when the email is known.
- `b2p-bugzilla`: Needinfo search (flag requestee).
- `b2p-store`: `annotations.db` with `rusqlite_migration`, first migration
  creates `recent_search`.
- Search view: Saved Searches and recent searches panels with Tab/BackTab
  focus navigation and arrow selection.

Done when:

- Built-ins appear only with an email; custom Saved Searches run.
- Migration tests: an empty DB and a DB at every earlier schema version
  migrate to the latest without data loss.
- Acceptance tests verify Tab navigation, role filtering on built-ins,
  and recent search recording and replay.

## Slice 5: Annotations, Groups and Rules

Goal: the Maintainer organises Bugs with Tags, Notes, Package Links and
Groups.

- `b2p-store`: migrations for `tag`, `note`, `package_link`;
  `AnnotationStore` adapter.
- TUI: add/remove Tags; Note editor **(D4)**; add/remove Package Links;
  Annotations shown in list, preview and details.
- Groups: `[[group]]` in config with `rule` and optional `from`; Group
  view; candidates are Saved Search results plus annotated Bugs.
- Rule errors in config shown at startup with position, without
  crashing.
- Bugs that cannot be fetched keep their Annotations and show
  *unavailable*.
- Added during the slice: top tab bar, in-TUI Group add/edit/delete saved
  through the `GroupStore` port, richer Rule syntax (ADR 0003).

Done when:

- Tests: Annotations survive cache deletion; an unavailable Bug keeps its
  Annotations; Group membership matches the TDD examples; overlapping
  Groups work.
- No code path deletes `annotations.db` or its rows without an explicit
  Maintainer action (reviewed and tested).

## Slice 6: Updates

Goal: the Maintainer changes Bugs safely from the TUI.

- `BugTracker` port: update fields, add Comment, set/clear Needinfo;
  `b2p-bugzilla`: `PUT /bug/{id}` (fields, `cc`, `flags`, comment with
  `is_private`), `POST /bug/{id}/comment`; `BugTracker::find_user`
  checks that an email is a known user (`GET /user`).
- Email check: when the Maintainer changes an email field (assignee,
  qa_contact, CC, needinfo target, ...), the TUI first asks the Bug
  Tracker whether that email is known and refuses an unknown one before
  any write; the field shows *checking*, *known* or *unknown*.
- Update view: Status, resolution, assignee, priority, severity, CC,
  Needinfo; a Resolution (from the TDD list) is required when the Status
  becomes RESOLVED and not offered otherwise; Comment and Reply composer
  **(D4)**; Reply writes the reply marker; Reply to a Private Comment is
  private by default.
- Drafts: kept until submitted or discarded **(D5)**.
- Collision detection: record last-changed time when editing starts;
  re-fetch on submit; show changes; *submit anyway / rework / cancel*.
- Confirmation summary before every write; no bypass.
- All writes disabled in anonymous mode.

Done when:

- `wiremock` tests assert exact request bodies, and that **no request is
  sent** without confirmation.
- Collision, Private Reply and anonymous-mode cases are tested.
- Tests: an unknown email is refused and nothing is written; a known one
  passes; a tracker that cannot answer gives a visible error, not a
  silent pass.
- Tests: RESOLVED without a Resolution is refused before any request.
- Manual check on a test Bug the Maintainer owns.

## Slice 7: Build Service (OBS/IBS)

Goal: Package information next to the Bugs. The steps are done in order;
each ends with `just check` passing.

1. **Spike** **(D9)**: run `scripts/spike-obs.sh` (GET only, output
   outside the repository) on OBS (`openSUSE:Factory`, a Leap Codestream)
   and IBS (a `SUSE:SLE-*:Update` Codestream, where Packages link to
   maintenance incidents). Confirm the endpoints listed in the TDD, the
   `.changes` format, the error shapes (missing Package, missing project,
   no VPN, `osc` not configured) and the time each call takes. Anonymise
   the answers into `crates/b2p-obs/tests/fixtures/`. Fix the TDD where
   the spike disagrees.
2. **Port and domain** **(D10)**: split `BuildService` into
   `package_source`, `build_status` and `open_requests`, with their
   types; one `CacheKind` and TTL each in `CachingBuildService`. Domain:
   parse `.changes` text into entries; `suggest_package(summary)` for
   `VUL-<n>: CVE-...: <package>: ...`. Update `b2p-fake`, its fixtures and
   the `check_build_service` contract.
3. **`b2p-obs`**: `OscRunner` trait (only `osc -A <api> api <path>`),
   the real runner on `tokio::process` with a timeout, XML parsing with
   `quick-xml` + `serde`, typed errors (missing `osc` and timeouts make
   the instance unavailable). Tests on a fake runner with the recorded
   XML; the contract suite passes.
4. **Config and wiring**: `[[build_service]]` (name, API URL,
   Codestreams) **(D8)**, OBS `openSUSE:Factory` by default; a registry of
   Build Services by instance name; `AppHandle` commands and events to
   read a Package in every configured Codestream, each answer on its own;
   reachability per instance in the status bar; `--mock` on `b2p-fake`.
5. **Packages view** **(D11)**: tab 4 listing the Packages carrying a
   Package Link; a section per Codestream (version, devel project, build
   status, open requests, last changelog entries with Changelog
   References); stale and unavailable marks; `r` refresh.
6. **Bug details and suggestions** **(D12)**: per Package Link, the
   Codestreams whose changelog references the Bug or its CVEs; `Enter` on
   a Package Link opens the Packages view; suggestions from the summary
   and from Changelog References shown `suggested`, `L` accepts one.
7. **Docs**: `docs/usage.md` (Packages view, config), README.

Done when:

- Tests run against a fake `OscRunner` with recorded XML; IBS unreachable
  leaves OBS data visible; `osc` missing makes every instance unavailable
  without an error dialog.
- The `OscRunner` cannot issue anything but a GET (no method parameter,
  tested).
- Suggestions never create a Package Link without acceptance (tested at
  the use case and in the TUI).
- Snapshot tests cover the Packages view: full, a Codestream unavailable,
  stale data, a Package in no Codestream.
- Manual check with `just run` on OBS and, with VPN, IBS.

## Release 0.1

- Man page (`b2p.1`) and a sample `config.toml`.
- OBS packaging: `_service` with `obs-service-cargo` (vendoring), spec
  file, build for Tumbleweed and Leap 16.
- `CHANGELOG.md`, tag `v0.1.0`.

## Later (not planned yet)

Command palette, search field qualifiers (Rule grammar), CLI/MCP, SUSE
Jira and GitHub Bug Trackers, sync of Annotations between machines.

## Decisions

All decided and reflected in the TDD, the glossary and `AGENTS.md`.

- **D1, MSRV**: `ratatui` 0.30 needs Rust 1.88 and `rusqlite` 0.43 needs
  1.89, above the agreed 1.85. SUSE ships current Rust in every
  Codestream (Leap 15.6 up to 1.94, Tumbleweed 1.99).
  Decided: MSRV **1.89**.
- **D2, `b2p-fake` crate**: the fakes are used by the binary
  (`--mock`) and by tests in several crates, so they need their own crate.
  Decided: add `b2p-fake` to the workspace tree.
- **D3, `bnc#`**: old Novell Bugzilla references in changelogs use the
  same numbers as `bsc#`. Decided: treat `bnc#` like `boo#`.
- **D4, Text editing**: Notes and Comments need a multi-line editor.
  Decided: the native `TextInput` of `b2p-tui`, extended to several
  lines. No `ratatui-textarea`, no `$EDITOR` (they caused terminal
  glitches in Slice 5).
- **D5, Draft storage**: "the draft is never lost" should survive a crash
  or a closed terminal. Decided: one file per Bug in
  `$XDG_STATE_HOME/b2p/drafts/`, deleted after a successful submit.
- **D6, CI**: Decided: GitHub Actions running `just check` and
  `just msrv`.
- **D7, Dependencies**: Decided: `tokio`, `reqwest` (rustls),
  `serde`, `serde_json`, `toml`, `thiserror`, `color-eyre`, `tracing`,
  `tracing-subscriber`, `tracing-appender`, `clap`, `ratatui`,
  `crossterm`, `rusqlite` (bundled), `rusqlite_migration`, `quick-xml`,
  `regex`, `jiff`, `async-trait`; dev: `insta`, `wiremock`; later
  none.
- **D8, Codestreams to show**: discovering every Codestream holding a
  Package is expensive and noisy. Decided: a configured list per
  Build Service, with `openSUSE:Factory` as the default on OBS.
- **D9, Spike**: `osc` needs the Maintainer's credentials, which no agent
  or test may use. Decided: `scripts/spike-obs.sh` makes GET calls only
  and writes outside the repository; the Maintainer runs it and the
  answers are anonymised before they become fixtures.
- **D10, BuildService calls**: build status changes within minutes,
  versions and changelogs within days. Decided: one port call per kind of
  data (`package_source`, `build_status`, `open_requests`), each cached
  with its own TTL.
- **D11, Reaching the Packages view**: Decided: a fourth tab listing the
  Packages that carry a Package Link, and `Enter` on a Package Link in
  the Bug details.
- **D12, Accepting a suggestion**: Decided: `L` on a suggested Package
  Link, in the Bug details and in the Packages view.
