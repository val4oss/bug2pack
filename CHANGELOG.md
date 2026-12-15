# CHANGELOG

> All notable changes to this project will be documented in this file.

## [Unreleased]

## 0.5.0

### Added

- `a` in the Packages view adds a Tracked Package: a Package followed
  although no Bug links it. Every configured Codestream is checked first, so
  a Package none of them has is refused and nothing is stored; `d` stops
  tracking one after a `y` confirmation, and refuses a Package a Bug links.
- Patches of each Codestream in the Packages view: every file the specfile
  names in a `Patch:` or `Patch<N>:` line, listed between the open requests
  and the build status.
- Open requests of a Codestream are listed one per line by ID, with the
  description their author wrote once the box is expanded with `Enter`.
- Selectable linked bugs list in the Package Overview box, navigable with
  arrow keys.
- Floating Bug Details popup modal opened with `Enter` from the linked bugs list
  in Package Overview, displaying full bug fields, comment threads, notes, and
  activity without the redundant package preview pane.
- Configuration of `role` (`assignee`, `reporter`, `cc`, `needinfo`) and
  `status` (`open`, `closed`) filters on `[[saved_search]]` entries in
  `config.toml`.
- Background prefetching and summary display for all linked bugs in the
  Package Overview box, with inline loading and unavailable indicators.
- Mouse text selection, copy-paste, and mouse wheel scrolling support
  across all package details boxes (Package Overview and Codestream
  project boxes).
- Multi-threaded Tokio runtime for `b2p`, executing background tasks
  independently of the TUI event loop.
- Input-biased event loop selection prioritizing keyboard and mouse
  events over background tasks and timer ticks.
- Two-phase lazy package fetching, retrieving only package versions in
  the Bug Details view and deferring build and changelog data until
  entering the Packages view.
- Unified Package Overview box in Bug Details matching the Packages
  view format.
- Multi-line note editing in the Note dialog (`n`), allowing `Enter` to create
  new lines, and `Ctrl-Enter` (or `Ctrl-S`) to save.
- Display of both `created at` and `updated at` timestamps on Notes with
  Activity-matching colors (grey label and cyan timestamp).
- Verification of email existence via `find_user` before dispatching
  email-based bug searches, reporting unknown user errors in the status line.
- Timed inline error display in red (`Email address not known`) beneath the
  search input for 4 seconds upon searching for an unknown email address.
- Progressive keyboard enhancement flags (`DISAMBIGUATE_ESCAPE_CODES`) on
  terminal startup for terminal modifier key disambiguation (`Ctrl-Enter`).

### Changed

- Arrow key navigation in the left packages list no longer initiates automatic
  network fetching; pressing `Enter` explicitly loads the selected package.
- Initial entry into the Packages view does not trigger background network
  reloads.
- Added bug URL to the Bug Preview fields list below Summary and before
  Status with a grey label, matching the Bug Details view.
- Moved bug URL in Bug Details view to be a labeled field below the
  Summary and before Status with a grey label.
- Unified box registration architecture across Bug Details and Package
  Details, removing redundant outer panel borders and standardizing
  selection behavior.
- Resilient box focus cycling and dynamic viewport scrolling when
  package details expand upon fetch completion.
- Excluded failed searches (such as unknown users or bugs) from being saved
  to Recent Searches.
- Updated Note dialog popup size with scrolling and row wrapping for
  multi-line content.

### Removed

- Groups and their Rule expression language, along with the Groups screen
  and its `GroupStore` port. Saved Searches cover the same need, so the tab
  bar now names three screens: Search, Results and Packages (see
  [ADR 0004](docs/adr/0004-saved-searches-replace-groups.md)).
- The `[[group]]` section of `config.toml`. A leftover section is ignored
  and reported once at startup, pointing at `[[saved_search]]`.

## 0.4.0

### Added

- Ephemeral in-memory cache mode as the default storage setting, ensuring
  no bug or build data is written to disk without explicit configuration.
- `--disk-cache` command-line option to explicitly opt into disk persistence.
- `--clear-cache` command-line option to wipe on-disk `cache.db` and exit.
- `cache.storage`, `cache.persist_bugs`, and `cache.persist_private_bugs`
  configuration settings in `config.toml`.
- Display of package version and optional devel project at the top of
  each Codestream box in the package details view.
- Strict POSIX file and directory permissions (`0700` directories, `0600`
  files) on Unix for cache databases, annotations, and drafts.
- Automatic cache pruning for expired entries on shutdown and `Cache::prune`
  port method.
- Installation instructions for openSUSE and SUSE Linux Enterprise in README.

### Changed

- Preserved configured Codestream relative ordering across package details
  and preview, keeping `openSUSE:Factory` first.
- Replaced separate box width and focus parameters with unified `BoxFrame`.
- Focused Codestream boxes by value using `PackagesFocus::Project(Codestream)`.
- Moved package preview rendering into the shared view module.

### Fixed

- Normalized changelog bug and CVE references (`boo#` and `bnc#` become `bsc#`).
- Accurate parsing of `osc` error output to distinguish missing packages
  from project or authorization errors.
- Dynamic version assertion in search logo test and release script snapshots
  automation.

### Performance

- Pushed status filter (`Open`/`Closed`) into Bugzilla search API queries
  directly, reducing payload size and network latency.
- Limited concurrent `osc` subprocess executions with a semaphore and set
  kill-on-drop on spawned child commands.
- Negatively cached missing package lookups with TTL and short-circuited
  repeated queries for absent packages during navigation.

### Security

- Upgraded `serde_json` to 1.0.157 to resolve security advisories
  RUSTSEC-2026-0649, RUSTSEC-2026-0650, and RUSTSEC-2026-0659.
- Excluded bugs with private comments from persistent disk cache by default.

## [0.3.0] - 2026-12-04

### Added

- Open Build Service (OBS) and Internal Build Service (IBS) integration
  via new `b2p-obs` adapter executing GET requests through `osc`.
- Tab 4 Packages view listing linked Packages with sections for each
  configured Codestream: version, devel project, open requests, build
  status, and changelog entries.
- Package Link suggestions parsed from SUSE security summaries
  (`VUL-<n>: CVE-...: <pkg>: ...`), with one-key acceptance (`L`).
- Inspecting a linked Package directly from Bug details via `Enter`,
  returning with `Esc`.
- Split `BuildService` port methods (`package_source`, `build_status`,
  and `open_requests`) with independent caching and TTLs.
- `[[build_service]]` configuration in `config.toml`, defaulting to
  `openSUSE:Factory` on public OBS.
- Real-time offline indicators for unreachable Build Service instances
  in the TUI status bar.
- `scripts/spike-obs.sh` read-only recording script for OBS/IBS exploration.
- `TrackerQuery::Role` port variant to query a specific role directly at
  the tracker adapter level.
- Detailed debug tracing across the search, caching, adapter, and TUI
  event loop.

### Changed

- Email search across all roles now sends a single HTTP request using
  Bugzilla boolean charts (`j_top=OR`) instead of four concurrent
  sub-queries, preventing connection drops and reducing server load.
- Single-role email searches now query only the requested field
  (`assigned_to`, `creator`, `cc`, or `requestees.login_name`).
- Bug details view displays bug URLs instead of plain identifiers in
  the details box.
- Update confirmation summary formats changes as `field: old → new` and
  includes the QA contact.
- Real-time email check status (`… checking`, `✓ known`, `✗ not known`,
  `? not checked`) is displayed beneath person fields in the update form.
- Default log filter for project crates (`b2p*`, `bug2pack`) set to `debug`
  in `b2p.log`.

### Fixed

- Needinfo flag updates on Bugzilla send `new: true` to prevent replacing
  existing flags, and provide flag `id` when clearing requests.
- Bugzilla adapter returns `AppError::ReadOnly` when update attempts occur
  without an API key.
- Refreshing search results (`r`) in the results view preserves and applies
  the active `status_filter`.
- Release script prevents re-releasing the currently configured version.

## [0.2.0] - 2026-12-03

### Added

- Fast keyboard-driven Terminal User Interface (`b2p-tui`) built with
  Ratatui using an Elm-style Model-Update-View architecture.
- Search view supporting Bug IDs, email addresses, and keywords.
- Role filters (`All`, `Assignee`, `Reporter`, `Cc`, `Needinfo`) and
  Status filters (`All`, `Open`, `Closed`).
- Results list and preview with column sorting, live filtering (`/`),
  splitting by status/assignee/priority, and panel toggles (`p`/`P`).
- Comprehensive bug details view displaying threads, private comments,
  Needinfo requests, activity history, and tracker-specific fields.
- SUSE Bugzilla adapter (`b2p-bugzilla`) over REST API supporting
  authenticated and anonymous read-only access.
- SQLite persistence (`b2p-store`) for local-only Annotations (Tags,
  Notes, Package Links) and disposable search/bug cache with TTL policies.
- Custom bug grouping and rule expression language (`b2p-domain`) with
  saved searches and recent search history.
- Bug update workflow with multi-line text input, draft persistence,
  concurrent edit collision detection, and confirmation summaries.
- Release automation script (`scripts/release.sh`) and dev recipes.

### Changed

- Unified mouse selection across details and preview boxes.
- Styled activity timeline and threaded comment replies.
- Refactored group storage into an application port.

### Fixed

- Multi-line comment text wrapping and cursor tracking in edit dialogs.
- Sanitized bidirectional and unicode control characters in tracker text.
- Normalized trailing slashes in Bugzilla base URLs.
- Handled API key transmission via query parameters for Bugzilla < 5.1.2.
