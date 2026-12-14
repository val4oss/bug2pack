# Technical Design Document (TDD)

This document outlines the technical design for the project, including
architecture, components, data flow, and implementation details. It serves as a
blueprint for developers and stakeholders to understand the system's structure
and functionality.

Domain vocabulary (Bug, Bug ID, Package, Codestream, Annotation, Group, Rule,
...) is defined in [GLOSSARY.md](../GLOSSARY.md) and is used here with exactly
that meaning. Architectural decisions and their reasons are recorded in
[docs/adr/](./adr/).

## Introduction & Objectives

- Project Name: bug2pack (Bug to Package). The command users type is `b2p`.
- License: AGPL-3.0-or-later (see [LICENSE](../LICENSE)).
- Purpose: A fast, keyboard-driven Terminal User Interface (TUI) written in Rust
  to streamline the daily workflow of a **Maintainer**: the person responsible
  for one or more Packages, who works through their Bugs and CVEs across
  Codestreams. Developers and debuggers benefit from search and the bug detail
  view, but the Maintainer drives the design.
- Bug Trackers: SUSE Bugzilla (`bsc#`, also `boo#`, `bnc#`) first; SUSE Jira
  (`jsc#`) and GitHub (`gh#`) later.
- Objectives:
  - Provide a seamless TUI experience for bug tracking and package management.
  - Search Bugs by Bug ID, email, or keywords.
    - Get Bug details, Comments (as Threads), Activity, and Needinfo Requests.
    - Update Bug fields such as Status, assignee, priority, severity.
    - Add Comments and Replies, optionally together with field changes.
    - Set and clear Needinfo Requests.
  - Attach Annotations to Bugs: Tags, Notes and Package Links. Annotations are
    kept only on the Maintainer's machine
    ([ADR 0001](./adr/0001-annotations-are-local-only.md)).
  - Provide Package information from the Build Services (OBS/IBS).
    - Versions per Codestream
    - Last changelog entries
    - Build status
    - Changelog References (Bug IDs and CVEs mentioned in changelogs)

## System Architecture

### Programming Language

- Rust, edition 2024, MSRV 1.89 (required by `ratatui` 0.30 and `rusqlite`
  0.43; SUSE ships current Rust in every Codestream). The stable toolchain
  is pinned for development in `rust-toolchain.toml`. Rust was chosen for
  its performance, memory safety, and strong ecosystem for CLI/TUI tooling.
  Link: https://rust-lang.org/
- bug2pack is meant to be packaged in OBS (Tumbleweed, Leap 16 / SLE 16):
  dependencies must be vendorable (`cargo vendor` / `obs-service-cargo`).

### Dependencies

Approved dependencies; any other one needs the user's approval first. All
are licensed compatibly with AGPL-3.0-or-later (checked by `cargo deny`).

- Runtime and I/O: `tokio`, `reqwest` (rustls), `async-trait`
- Data: `serde`, `serde_json`, `toml`, `quick-xml`, `regex`, `jiff`
- Storage: `rusqlite` (bundled SQLite), `rusqlite_migration`
- UI: `ratatui`, `crossterm`
- CLI, errors, logs: `clap`, `thiserror`, `color-eyre`, `tracing`,
  `tracing-subscriber`, `tracing-appender`
- Tests only: `insta`, `wiremock`

### UI framework

- Ratatui: a modern Rust library for cooking up rich terminal user interfaces.
  Link: https://ratatui.rs/

### TUI structure

`b2p-tui` is Elm-style: a `Model` holds the state, a pure `update` changes it
in response to a `Msg` (a key press or an application `Event`) and returns the
`Command`s to send, and a pure `view` draws it. The event loop waits for
terminal input and application events in one `tokio::select!`. Terminal events
are read on a dedicated thread and forwarded over a channel. The terminal is
restored on every exit, including a panic. Key bindings are a table of
`Action`s (`Keymap`), so they can be remapped from the config.

A tab bar on the first row names the four main screens: Search, Results,
Groups and Packages. `1` to `4`, `Alt+1` to `Alt+4` or a mouse click switch
between them. A blank row separates it from the screen. In the Groups view the
Maintainer adds (`a`), edits (`e`) and deletes (`d`) Groups in a dialog; the
Rule is validated with its position when a connector is typed, when the
field is left and on save, and the `From` field picks Saved Searches in a
dropdown. Changes are saved through `GroupStore`.

### Clean Architecture

The code follows Clean Architecture: dependencies point inwards only.
Reference:
<https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html>

The rule is enforced by the compiler through a Cargo workspace with one crate
per layer and per adapter
([ADR 0002](./adr/0002-workspace-crate-per-layer.md)):

```
bug2pack/
├── Cargo.toml              workspace
├── rust-toolchain.toml
├── crates/
│   ├── b2p-domain/         entities and value objects (Bug, BugId, Comment,
│   │                       Package, Codestream, CVE, Annotation, Rule...);
│   │                       pure: no I/O, no async
│   ├── b2p-app/            use cases + port traits
│   │                       (BugTracker, BuildService, AnnotationStore, Cache)
│   ├── b2p-bugzilla/       BugTracker adapter for Bugzilla (REST)
│   ├── b2p-obs/            BuildService adapter for OBS and IBS
│   ├── b2p-store/          SQLite: AnnotationStore + Cache
│   ├── b2p-fake/           in-memory adapters of every port + fixtures,
│   │                       for tests and `--mock`
│   ├── b2p-tui/            Ratatui views; depends on b2p-app only
│   └── bug2pack/           binary `b2p`: config, wiring, `--mock`
└── docs/
```

Future Bug Trackers are new `b2p-<tracker>` crates (e.g. `b2p-jira`,
`b2p-github`) and do not touch the core.

### Ports and runtime

- Port traits live in `b2p-app`, the layer that uses them.
- Async runtime: `tokio`; HTTP: `reqwest`.
- Ports are async and object-safe (`async-trait`), so the app
  can hold several Bug Trackers at once in a **registry keyed by Bug ID
  prefix** (`bsc`, `jsc`, `gh`).
- The TUI event loop never blocks: it talks to the use cases over channels.

### Storage

- `$XDG_CONFIG_HOME/b2p/config.toml`: preferences, keymap, theme, tracker
  settings, Build Service instances and their Codestreams, Saved Searches,
  Groups and Rules. Hand-edited, dotfile-friendly.
- `$XDG_DATA_HOME/b2p/annotations.db`: Annotations (Tags, Notes, Package
  Links) and recent searches. **Precious**: migrated carefully, never
  auto-deleted.
- `$XDG_CACHE_HOME/b2p/cache.db`: cached Bug Tracker and Build Service data.
  **Disposable**: can be deleted any time; recreated, not migrated, if its
  schema changes.
- `$XDG_STATE_HOME/b2p/b2p.log`: logs.
- `$XDG_STATE_HOME/b2p/drafts/`: one draft file per Bug being updated;
  deleted after a successful submit or an explicit discard.

- SQLite through `rusqlite` (bundled SQLite), called via `spawn_blocking`;
  schema versions with `rusqlite_migration`.
- Annotations and Cache are separate files so that clearing or rebuilding the
  cache can never destroy Annotations.
- Strict POSIX file and directory permissions: storage directories are created
  with mode `0700` (`rwx------`) and SQLite / draft files with mode `0600`
  (`rw-------`) to prevent unauthorized local access to cached user data.

### Cache policy

- Read-through cache with a TTL per kind of data (configurable defaults):
  - Bug details and Comments: 10 min
  - Search results: 4 min
  - Build status: 20 min
  - Package versions per Codestream, changelogs: 1 h
- Storage options:
  - `storage = "memory"` (default) or `"disk"`.
  - Ephemeral in-memory cache is the default; no tracker or build data is
    saved to disk unless the user explicitly opts in.
  - CLI flag `--disk-cache`: opts into disk-backed caching (`cache.db`).
  - CLI flag `--ephemeral`: forces memory-only cache.
  - CLI flag `--clear-cache`: wipes on-disk cache (`cache.db`) and exits.
- Privacy protections:
  - `persist_bugs`: defaults to `false`. When `false`, Bug details, Comments
    and searches are kept in RAM only (never written to disk even if disk
    storage is enabled).
  - `persist_private_bugs`: defaults to `false`. Bugs containing private
    comments are excluded from the persistent disk cache.
  - Expired cache entries are automatically pruned on exit when using disk
    storage.
- A refresh key forces a re-fetch of the current view.
- When the TTL has expired and the source cannot be reached, stale data is
  shown, clearly marked as stale.
- Every Bug Tracker and Build Service instance is available or unavailable on
  its own (e.g. IBS without VPN does not block OBS). The status bar shows the
  reachability of each instance.

## Detailed Components Design

### Search view

- Title + introduction
- A single search box; the kind of input is detected automatically:
  - **Bug ID**: `bsc#123456`, `boo#123456` or `bnc#123456` (normalised to
    `bsc#`),
    `jsc#PED-1`, or a bare number using the configurable default prefix
    (`bsc`). Opens the Bug directly.
  - **Email**: any input containing `@`. Finds Bugs where that person is
    assignee, reporter, in CC, or has a Needinfo Request; the list shows which
    role matched. When an email is detected, a **Role filter** selector
    appears just below (`Role: ● All ○ Assignee ○ Reporter ○ CC ○ Needinfo`).
    The default role can be configured via `search_default_role` in
    `config.toml` (or `B2P_SEARCH_DEFAULT_ROLE`).
  - **Status filter**: always shown below the search box (`Status: ● All
    ○ Open ○ Closed`). Filters search results by Bug openness (`Open` or
    `Closed`).
  - **Keywords**: anything else. Full-text search on the summary.
  - Field qualifiers (`status:open tag:cve pkg:curl`) are for later; they will
    reuse the Rule grammar
    ([ADR 0003](./adr/0003-rule-expression-language.md)).
- Syntax examples
- Recent searches
- Saved Searches, including the built-ins *Assigned to me*, *Needinfo on me*,
  *Reported by me*, *CC'd* (shown only when the Maintainer's email is known).

### List preview

- Left panel with the list of Bugs: Bug ID, priority, severity, Status,
  truncated summary, last update date, Tags.
  - **Split by** a field (Status, Package, Tag, ...): a display operation,
    not to be confused with a Group.
  - **Filter** (`/`): narrows the Bugs already displayed, locally and
    instantly; it never queries the Bug Tracker.
  - Sort by any column; default: last updated, most recent first.
- Right panel: preview of the selected Bug with details, summary, Comments as
  Threads (author, date; Private Comments clearly marked), Package Links,
  Tags.
- Either panel can be hidden to show the other full screen.
- Details of the first version:
  - The preview needs the Comments, which a list does not carry: selecting a
    Bug fetches it once and keeps it for the session.
  - `Tab` moves the focus between the panels; `j`/`k` then move the selection
    or scroll the preview. `s` sorts on the next column, `S` reverses the
    order; a Bug with no value for the column is always last. Severity and
    priority sort as text. Dates are shown in UTC.
  - Email searches add a Role column: the first Role and how many more
    matched (`assignee+2`); the preview lists them all.
  - A narrow list drops columns, least important first (severity, priority,
    date, Status, Role); the Bug ID and the summary stay.
  - Filter (`/`) opens a box at the bottom of the list. It narrows the list
    as you type: every word must appear, ignoring case, in the Bug ID,
    summary, Status, Resolution, priority, severity, assignee, reporter or
    CVEs. `Enter` keeps the filter, `Esc` removes it (then a second `Esc`
    goes back), and `Up`/`Down` still move the selection while typing. The
    title shows `Bugs (3 of 15)`. Roles are not searched.
  - Split by (`b`) cycles through Status, Priority (by level), severity,
    assignee and reporter, then off; `B` removes the split at once. The
    list shows a heading per group with its count, groups in alphabetical
    order and Bugs without a value last; the sort applies inside each
    group. Package and Tag come with the Annotations (Slice 5).
  - `p` hides or shows the preview, `P` the list; one panel always stays.
    Without the list, `]` and `[` select the next and previous Bug.
  - Text that comes from a Bug Tracker is made safe before it is drawn:
    control characters and the characters that change the direction of the
    text (U+202A to U+202E, U+2066 to U+2069) are shown as `�`, so a Comment
    cannot move the terminal or make `txt.exe` look like `exe.txt`; line and
    paragraph separators become newlines. This holds for every field, for
    the names of groups, and for error messages in the status bar.
  - A Private Comment shows `[private]` first on its header line. Text from
    a Bug Tracker is sanitised: control characters are shown as `�`.
  - The selected row has an arrow and a very light background; the priority
    is coloured from `P1` (red) to `P5` (grey); titles are short (`P`,
    `Sev`) so that the sort arrow always fits, and the sorted column is
    never dropped when the list is narrow.

### Bug details view

- Full details of the Bug, full screen, from the preview.
- All fields missing from the preview, including tracker-specific ones.
- All Comments as Threads.
- Package Links with Package information (versions per Codestream) and the
  Changelog References showing which Codestreams already mention the Bug.
- CVEs tracked by the Bug.
- Needinfo Requests.
- Activity.
- Bugs that can no longer be fetched (private, deleted, tracker unreachable)
  still show their Annotations and the last known data, marked *unavailable*.
- Opened with `Enter` on a Bug of the list, or directly by searching a Bug ID.
  `Esc` or `q` goes back, to the list with its filter, split and selection
  kept. `j`/`k` scroll by a line, `PgUp`/`PgDn` by a page (a screen minus
  one line, so no line is skipped), `g`/`G` go to the top and the bottom.
- The first version shows the fields of the preview and the tracker-specific
  ones (`Bug.extra`), the CVEs, the Needinfo Requests, the Comments as
  Threads and the Activity, oldest first, each change as
  `field: old → new` (`(none)` for an unset value). Package Links and
  Changelog References come with the Build Service (Slice 7).
- If the full Bug cannot be fetched, the screen keeps what the search
  returned, with a red banner and the reason in place of the Comments.

### Update bug view

- Update fields of a Bug: Status, assignee, priority, severity.
- Set and clear Needinfo Requests.
- Add or update Tags, Package Links, Notes (Annotations: stored locally only).
- Notes and Comments are written in the multi-line `TextInput` of
  `b2p-tui`, the same editor as every other field.
- **Email check**: a field holding a person (assignee, qa_contact,
  reporter, CC, Needinfo target) is checked against the Bug Tracker before
  the update can be confirmed. On Bugzilla this is `GET /rest/user` with
  the email; the login must match, ignoring case (Bugzilla logins are
  case-insensitive). Each field is checked when the focus leaves it, and
  the line below it shows *checking*, *known*, *not known* or *not
  checked* with the reason; every email is checked again on submit. An
  unknown email blocks the submit and says so next to the field. If the
  tracker cannot answer, or hides the user from the Maintainer, the
  Maintainer sees that reason and may not submit silently.
- **Needinfo on Bugzilla**: Bugzilla changes the only flag of a name when
  no flag `id` is given, so a new Needinfo Request is sent with
  `new: true`, and a cleared one with the `id` of the flag asking that
  person, read from the Bug just before the write. Clearing a person who
  has no Needinfo Request stops the update before anything is written.
- Add a Comment or a Reply, with or without field changes. Reply writes the
  tracker's reply marker for you (on Bugzilla:
  `(In reply to X from comment #N)`).
- A Reply to a Private Comment is private by default; making it public needs
  an explicit toggle.
- **Concurrent edits**: when editing starts, the Bug's last-changed time is
  recorded. On submit, the Bug is re-fetched; if it changed in the meantime,
  the changes (new Comments, Activity) are shown and the Maintainer chooses
  *force / rework / cancel*. The draft is never lost: it is saved
  to `$XDG_STATE_HOME/b2p/drafts/` and survives a crash or a closed
  terminal.
- **Confirmation**: every submit shows a summary (fields old → new, Comment
  preview, Needinfo changes, private/public) and requires a confirmation key.
  This cannot be skipped: Comments cannot be deleted from Bugzilla.
- **Force**: a failed check (unknown email, concurrent edit) stops the
  write. The Maintainer can force it, but only through a second question
  that lists what is ignored and needs its own key (`y` or `Y`; `Enter`
  does not force); there is no flag or setting that forces. The use case
  needs an `Approval` value that only these dialogs build.
- `u` opens the dialog from Results, Details and Groups. `c` opens it on a
  Comment only; on Details `r` lists the Comments to choose the one to reply
  to (`F5` re-fetches there). In the form, CC and Needinfo start with the
  current people, and the changes are the difference. `p` switches privacy.
  Without an API key it refuses to open and no request is sent; the
  Bugzilla adapter also refuses any write without a key (`ReadOnly`).

### Group view

- Shows Groups: named sets of Bugs filled automatically by a Rule.
- A Group's candidates are the Bugs returned by Saved Searches plus every Bug
  carrying an Annotation; a Group may restrict itself to some Saved Searches.
  One-off searches never feed Groups.
- Groups may overlap: a Bug can belong to several.
- Groups and Rules are defined in `config.toml`, e.g.:

  ```toml
  [[group]]
  name = "CVE"
  rule = 'summary ~ "^VUL-0: CVE" and open'
  from = ["Assigned to me"]   # optional
  ```

- Select a Bug to open its details view.

### Packages view

- Versions per Codestream (OBS and IBS). The Codestreams shown are a list
  configured per Build Service; the OBS default is `openSUSE:Factory`.
- CVEs and Bug IDs from Changelog References
- Last changelog entries
- Packaging details: source links, devel project, open requests, build status,
  Package Links pointing to this Package.
- Package Link suggestions: SUSE security Bug summaries
  (`VUL-0: CVE-2024-1234: curl: ...`) and Changelog References suggest Package
  Links; the Maintainer accepts them with one key. Suggestions are never
  stored as Annotations until accepted.
- Build Service instances and their Codestreams come from `config.toml`;
  without any, OBS with `openSUSE:Factory` is used:

  ```toml
  [[build_service]]
  name = "obs"                  # the Codestream instance
  api = "https://api.opensuse.org"
  codestreams = ["openSUSE:Factory", "openSUSE:Leap:16.0"]

  [[build_service]]
  name = "ibs"
  api = "https://api.suse.de"
  codestreams = ["SUSE:SLE-15-SP6:Update"]
  ```

- Details of the first version (Slice 7):
  - Tab 4 lists the Packages that carry a Package Link, with the number of
    Bugs linked to each; `Enter` opens one. A Package Link in the details
    of a Bug opens the same view; `Esc` goes back where it came from.
  - In the Package Overview box, linked Bugs are selectable with arrow
    keys; `Enter` opens the Bug details in a floating popup overlay without
    the package preview pane, allowing comments, replies, and field
    edits. `Esc` closes the popup and returns to the Packages view.
  - One section per Codestream: version, devel project, build status per
    repository and architecture, open requests, then the last changelog
    entries with their Changelog References highlighted. A Codestream
    that cannot be read says why (`osc` missing, instance unreachable,
    Package not in the Codestream); the others are still shown.
  - Changelog References name Bugs: those with a Package Link to this
    Package are marked linked, the others are suggestions.
  - A suggestion is shown `suggested`; `L` on it adds the Package Link
    (after which it is an ordinary Package Link). Nothing else creates one.
  - The Bug details view lists, for each Package Link, the Codestreams
    whose changelog references the Bug or one of its CVEs. A summary
    `VUL-<n>: CVE-...: <package>: ...` suggests a Package Link to
    `<package>` there, accepted with `L` too.

### Command Palette [FOR LATER]

- A command palette to quickly access commands and actions within the TUI.
- `:` is reserved for it from the start.

### Mouse selection

The TUI captures the mouse, so that a selection never spills over the
neighbouring columns of a terminal line. Each draw records the boxes that can
be selected: the search box, *Saved Searches*, *Recent Searches*, *Syntax*,
the Bug list and, in the preview and the details, the fields, each Comment
and the Activity. A drag starts in one of them and is clamped to it; on
release the selected cells of the last draw are copied to the system
clipboard with OSC 52. Any key press clears the selection, and the wheel
scrolls the preview and the details.

### Tokens Keymap

- Settings to define colors, keymaps, information about glyphs, etc.
- Default navigation: vim-style **and** arrow keys (`j/k` or `↓/↑`, `g/G`,
  `/` Filter, `?` help, `Enter` open, `Esc`/`q` back, `r` refresh).
- `Tab` switches panel, `s` sorts, `S` reverses the sort, `b` splits (`B`
  unsplits), `p`/`P` hide the preview/list, `]`/`[` select the next or
  previous Bug.
- Every binding can be remapped in `config.toml`.
- In a text box (the search box, later the Filter and the editors),
  printable keys are typed, so `q` types a `q`. Editing keys (arrows, Home,
  End, Backspace, Delete, `Ctrl-U` clear, `Ctrl-A`/`Ctrl-E` start/end) come
  next, and only then the bindings above (`Esc`, `Enter`, `Ctrl-C`). The
  bindings that are printable characters apply outside text boxes.
- **Help**: `?` or `F1` opens a popup over the current screen, listing the
  keys of that screen. The list is read from the key bindings, so it stays
  true after a remapping, and it leaves out the keys a text box would type
  (`q` does not quit in the search box). In a text box `?` is typed, so
  `F1` is the key there. `j`/`k` and the page keys scroll it; `Esc`, `q`,
  `?` and `F1` close it; while it is open no other key acts, except
  `Ctrl-C`.
- **Status bar**: the bottom line. On the left: a search in progress, the
  last message or error (until the next key press), or the keys that matter
  on the screen. On the right: a yellow `MOCK` chip when running on fake
  data, `loading` while Bugs are being fetched, and the help key. The right
  side is left out when the terminal is too narrow for it. Per-instance
  reachability joins it with the cache (Slice 3).
- **Loading**: a spinner turns while an answer is awaited (a search, or the
  Comments of a Bug), beside the message or in the preview. The event loop
  wakes up every 100 ms for it only while something is loading; an idle
  terminal is never redrawn.

## Data Model

Terms are defined in [GLOSSARY.md](../GLOSSARY.md); this section describes
their structure.

### Domain (`b2p-domain`)

- **BugId**: tracker prefix + native identifier (`bsc#123456`,
  `jsc#PED-123`, `gh#owner/repo#12`). `boo#` and `bnc#` are parsed and
  normalised to `bsc#`. It is the key for all Annotations and cached Bug data.
- **Bug**: a common core shared by all Bug Trackers:
  - `id: BugId`, `summary`, `status: Status`, `resolution`, `priority`,
    `severity`, `assignee`, `reporter`, `created`, `updated`, `deadline`, `cc`,
    `cves: Vec<Cve>`, `needinfo: Vec<NeedinfoRequest>`,
    `comments: Vec<Comment>`, `activity: Vec<ActivityEntry>`
  - `extra`: tracker-specific fields (Bugzilla product/component, Jira epic,
    GitHub labels) that views can show but use cases do not interpret.
    The key `qa_contact` holds the QA contact, so that the update summary
    shows its old value.
  - Fields a tracker does not have are absent (`Option`).
- **Status**: the tracker's native value plus a derived `Open | Closed`.
  Rules, Groups and sorting rely on `Open | Closed`.
  - SUSE Bugzilla: `NEW`, `CONFIRMED`, `IN_PROGRESS`, `REOPENED` and
    `NEEDINFO` are Open; `RESOLVED` and `VERIFIED` are Closed. The list and
    preview show them as a chip on a light background (`NEW` blue,
    `CONFIRMED` purple, `IN_PROGRESS` yellow, `RESOLVED` green, `REOPENED`
    red, `NEEDINFO` orange, `VERIFIED` teal); a Status outside this list is
    shown without colour.
- **Resolution** (`Bug.resolution`): why a Bug was resolved, in the tracker's
  words. SUSE Bugzilla: `FIXED`, `INVALID`, `WONTFIX`, `DUPLICATE`,
  `WORKSFORME`, `MOVED`. It is set, and mandatory, only when the Status
  changes to `RESOLVED`; `VERIFIED` keeps it, and a Bug in any other Status
  has none. The update view enforces this (Slice 6).
- **Comment**: `number` (position in the Bug, Bugzilla's `comment #N`),
  author, date, text, `private: bool`, optional `replies_to` (a `number`).
  Bugzilla derives `replies_to` from the `(In reply to ... comment #N)`
  marker; other adapters fill it in their own way.
- **Thread**: a root Comment and all its direct and indirect Replies (computed,
  not stored).
- **NeedinfoRequest**: the person asked, who asked, when.
- **ActivityEntry**: who, when, field, old value, new value.
- **Cve**: `CVE-YYYY-NNNN...` identifier.
- **Package**: source package name.
- **Codestream**: Build Service instance + project name.
- **ChangelogReference**: Package, Codestream, referenced BugId or Cve,
  changelog entry date.
- **Annotation**: one of
  - **Tag**: `(BugId, name)`
  - **Note**: `(BugId, text, created, updated)`
  - **PackageLink**: `(BugId, Package)`
- **SavedSearch**: name + query (Bug ID / email / keywords for now).
- **Group**: name, Rule, optional list of source Saved Searches.
- **Rule**: parsed expression tree of the grammar in
  [ADR 0003](./adr/0003-rule-expression-language.md).

#### Rule grammar

```
rule  := or
or    := and { "or" and }
and   := not { "and" not }
not   := "not" not | atom
atom  := "(" rule ")" | "open" | "closed"
       | field ("=" | "!=" | "~") STRING
       | setfield "has" STRING
field    := id | summary | status | priority | severity | assignee
          | reporter
setfield := tag | package | cve | needinfo
```

- Keywords and field names are case-insensitive. Values are double-quoted
  strings; a backslash escapes only `"` and `\`, so `"\d+"` is a regex.
- `=`, `!=` and `has` ignore case; `~` is a regular expression (use `(?i)`
  for case-insensitive). `id` values are normalised (`boo#1` is `bsc#1`).
- `status` compares the tracker's native value; `open` and `closed` test
  its Openness.
- A missing field makes `=` and `~` false and `!=` true.
- `tag` looks at the Maintainer's Tags (stored lower case), `package` at
  Package Links, `cve` at the CVEs of the Bug, `needinfo` at the people
  asked in Needinfo Requests.
- Errors carry the 1-based column and the expected token. Nesting deeper
  than 32 levels is an error.

### Ports (`b2p-app`)

- `BugTracker`: search, get Bug (with Comments, Activity), update fields,
  add Comment, set/clear Needinfo. One instance per prefix.
  `find_user(email)` tells whether an email is a known user of the tracker.
- `BuildService`: one instance per Build Service (OBS, IBS), with one call
  per kind of data, so that each has its own cache TTL:
  - `package_source(package, codestream)`: version, devel project and
    changelog entries (TTL of Package versions and changelogs);
  - `build_status(package, codestream)`: state per repository and
    architecture (TTL of build status);
  - `open_requests(package, codestream)`: requests not yet accepted or
    revoked (TTL of build status).
- `AnnotationStore`: CRUD of Tags, Notes, Package Links, keyed by BugId;
  recent searches.
- `Cache`: get/put with timestamps per kind of data; reports staleness.
- `GroupStore`: saves the Maintainer's Groups. The `b2p` binary implements
  it over `config.toml`: only the `[[group]]` tables are replaced, every
  other line is kept, and the file is written to a temporary file then
  renamed, so a failure never leaves a half-written configuration.

Application layer details:

- A search is sent to a Bug Tracker as a `TrackerQuery` (all roles for an
  email, a specific role for an email, or keywords); a Bug ID is never
  searched, it is fetched with `get_bug`. Email searches always send a
  single HTTP request to the tracker (combining roles via boolean charts
  such as `j_top=OR` when searching all roles, or querying the single field
  when a role filter is active) to avoid stream drops and server overload.
  Before an email search is sent, `SearchBugs` checks whether the email is
  a known user of the tracker (`find_user`), refusing unknown emails.
  A search returns `SearchHit`s: a Bug plus the Roles that matched (empty
  for keywords).
- `SearchBugs` asks every registered Bug Tracker. If some fail, the others'
  hits are returned with the list of unavailable Bug Trackers; if all fail,
  the first error is returned.
- `AppHandle` is the TUI's only door to the use cases: `send` queues a
  `Command` without waiting (it fails with `Busy` when the queue is full),
  and `Event`s come back over a channel. Each command carries a
  `RequestId` echoed in its event, so the TUI can drop answers to requests
  it has replaced.
- `b2p-app` re-exports `b2p-domain` as `b2p_app::domain`, so `b2p-tui` needs
  no direct dependency on the domain crate.
- A Note is identified by its Bug and creation time in `AnnotationStore`.
  The `BuildService` data (`PackageSource`, `BuildStatus`,
  `OpenRequest`) is provisional until the Slice 7 spike.

### SQLite schemas (`b2p-store`)

`annotations.db` (precious, migrated):

```sql
tag          (bug_id TEXT, name TEXT, PRIMARY KEY (bug_id, name))
note         (id INTEGER PRIMARY KEY, bug_id TEXT, text TEXT,
              created TEXT, updated TEXT)
package_link (bug_id TEXT, package TEXT, created TEXT,
              PRIMARY KEY (bug_id, package))
recent_search(id INTEGER PRIMARY KEY, query TEXT, used_at TEXT)
```

`cache.db` (disposable, recreated on schema change):

```sql
entry (kind TEXT, key TEXT, payload BLOB, fetched_at TEXT,
       PRIMARY KEY (kind, key))
```

Annotations never reference cache rows: a Bug can carry Annotations whether
or not it is cached or still fetchable.

## APIs & Integrations

- SUSE Bugzilla: REST API at `https://apibugzilla.suse.com/rest/`
  (configurable). `bugzilla.suse.com` is used for "open in browser" links.
- OBS/IBS: through `osc api ...` run as a subprocess. osc already handles all
  authentication schemes (including IBS SSH signatures), and the cache absorbs
  the subprocess overhead. The adapter sits behind the `BuildService` port, so
  a native HTTP client can replace it later without touching other crates.
  - `b2p-obs` runs osc through an `OscRunner` trait that can only issue
    `osc -A <api> api <path>`, a GET: the adapter cannot write to a Build
    Service. Tests use a fake runner with recorded XML.
  - Endpoints (to confirm with `scripts/spike-obs.sh`): version
    `/source/<prj>/<pkg>?view=info&parse=1`, devel project
    `/source/<prj>/<pkg>/_meta`, changelog
    `/source/<prj>/<pkg>/<pkg>.changes?expand=1`, build status
    `/build/<prj>/_result?package=<pkg>`, open requests
    `/request?view=collection&project=<prj>&package=<pkg>`
    `&states=new,review,declined`.
  - `osc` missing, a timeout or a failing instance makes that instance
    unavailable, never the others.
- Public API: not for now.
- CLI: FOR LATER, to provide a CLI interface for automation, AI usage/MCP.

## Security & Infrastructure

### Credentials and identity

- Bugzilla access uses an **API key** only:
  - environment variable `B2P_BZ_KEY`, or
  - `api_key` in `~/.config/b2p/config.toml`.
- The Maintainer's identity is an email:
  - environment variable `B2P_EMAIL`, or
  - `email` in `config.toml`.
  It is the default identity for every Bug Tracker that identifies people by
  email; a tracker section can override it (e.g. `[tracker.gh] user = "..."`).
- Environment variables take precedence over the config file.
- Later trackers get their own keys (`B2P_JIRA_KEY`, `B2P_GH_TOKEN`, ...).
- If `config.toml` contains a key and can be read by group or others, b2p
  warns at startup.
- OBS/IBS credentials are never handled by b2p: they stay in osc.

### Degraded modes

- No `B2P_BZ_KEY`: anonymous read-only mode with a visible banner. Public
  Bugs work; private Bugs and all writes are disabled.
- No `B2P_EMAIL`: the built-in *...me* Saved Searches are hidden.
- `osc` missing or a Build Service unreachable: the Packages view shows that
  instance as unavailable; everything else keeps working.

### Secrets handling

- The Bugzilla API key is sent in the `X-BUGZILLA-API-KEY` header and as an
  `api_key` query parameter (needed for Bugzilla < 5.1.2, such as SUSE
  Bugzilla 5.0.6, which does not support header-based API key authentication).
- Secrets are never logged: API keys are redacted from URLs and headers in
  all `tracing` output.

### Errors and logging

- Library crates: typed errors (`thiserror`). Binary: `color-eyre` for
  startup failures.
- In the TUI, network and tracker errors appear in the status line. There is
  never a panic, and a modal only when an action the Maintainer started has
  failed.
- Logs: `tracing` to `$XDG_STATE_HOME/b2p/b2p.log` (stdout belongs to the
  TUI); level via `RUST_LOG` or config.

## Testing Strategy

The practical guide (where tests live, fixtures, snapshots) is
[TESTING.md](./TESTING.md).

- **Fake adapters**: in-memory implementations of every port, loaded from
  fixture files. Used by use-case tests and by `b2p --mock` to run the TUI
  without network.
- **Fixtures**: `crates/b2p-fake/fixtures/` holds JSON in domain shape: 30
  anonymised Bugs (open and closed, CVEs, Private Comments, nested Replies,
  Needinfo Requests, one email in all Roles, long and Unicode text, a private
  Bug) and Package data with changelogs referencing them. Only `example.com`
  and `example.org` addresses are allowed (a test checks it). `Faults` adds
  latency or failures to the fake Bug Tracker and Build Service.
- **Port contract tests**: behaviour every implementation of a port must
  have lives in `b2p-app::contract` (cargo feature `test-support`). The
  fakes run them now; each real adapter runs them on its own recorded data.
- **Adapter tests**: the real HTTP adapters against recorded, anonymised JSON
  responses served by `wiremock`.
- **TUI tests**: views rendered into Ratatui's `TestBackend` and snapshotted
  with `insta`.
- **CI**: GitHub Actions runs `just check` and `just msrv` on every push and
  pull request.

## Implementation Plan

The detailed, ordered plan with tasks and completion criteria is in
[PLAN.md](./PLAN.md). Summary:

1. ~~Defining plan: grilling the idea~~ (this document, the glossary, ADRs)
2. Write the workspace tree following Clean Architecture (see above)
3. Implement the Data Model in `b2p-domain`, ports in `b2p-app`
4. Implement fake adapters and fixtures for development and tests
5. Set up the test suite (unit, wiremock, insta); every feature adds tests
6. Deliver vertical slices, each going through all layers end to end:
   1. **Read-only with mocks**: search (Bug ID / email / keywords) → list +
      preview → detail, via `b2p --mock`
   2. **Real SUSE Bugzilla adapter** (read-only) + credentials
   3. **Cache**: TTL, stale marking, refresh
   4. **Saved Searches** + built-ins
   5. **Annotations** (Tags, Notes, Package Links) + **Groups/Rules**
   6. **Updates**: fields, Comments/Replies, Needinfo, collision detection,
      confirmation
   7. **Build Service** (OBS/IBS): Packages view, Changelog References,
      Package Link suggestions
