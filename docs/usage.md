# bug2pack User Guide

`bug2pack` (`b2p`) is a keyboard-driven Terminal User Interface (TUI) designed
for package Maintainers. It bridges Bugs on Bug Trackers (such as SUSE Bugzilla,
Jira, GitHub) with source Packages across Codestreams and Build Services
(OBS/IBS).

This document provides a comprehensive guide to configuring, navigating, and
using `b2p` for daily packaging and maintenance workflows.

---

## Table of Contents

1. [Core Concepts](#core-concepts)
2. [Configuration and Startup](#configuration-and-startup)
3. [General Navigation and Controls](#general-navigation-and-controls)
4. [Search View (Tab 1)](#search-view-tab-1)
5. [Bugs Results View (Tab 2)](#bugs-results-view-tab-2)
6. [Bug Details View](#bug-details-view)
7. [Groups View (Tab 3)](#groups-view-tab-3)
8. [Packages View (Tab 4)](#packages-view-tab-4)
9. [Rule Expression Language](#rule-expression-language)
10. [Local Annotations](#local-annotations)
11. [Maintainer Workflows and Recipes](#maintainer-workflows-and-recipes)
12. [Complete Keybinding Reference](#complete-keybinding-reference)

Updating a Bug is described [here](#updating-a-bug).

---

## Core Concepts

Understanding the domain terminology helps you get the most out of `b2p`:

- **Maintainer**: The package maintainer using `b2p`.
- **Bug**: A tracked issue on a remote **Bug Tracker** (e.g. `bsc#1234560`).
- **Bug ID**: Canonical identifier combining the tracker prefix and native ID
  (e.g. `bsc#`, `boo#`, `bnc#`, `jsc#`, `gh#`).
- **Package**: A source package name (e.g. `curl`, `openssl`), independent of
  specific product distributions.
- **Codestream**: A distribution or product line (e.g. `openSUSE:Factory`,
  `SUSE:SLE-15-SP6:Update`).
- **Annotations**: Local-only metadata attached by the Maintainer to a Bug:
  - **Tag**: Short label (e.g. `cve`, `blocker`).
  - **Note**: Private multi-line text note stored locally, never published.
  - **Package Link**: Explicit link between a Bug and a source Package.
- **Saved Search**: A named query sent upstream to a Bug Tracker.
- **Group**: A named dynamic collection of Bugs populated automatically by
  evaluating a **Rule** over candidates from Saved Searches and annotated Bugs.
- **Rule**: A boolean condition over Bug fields and Annotations that determines
  Group membership.

---

## Configuration and Startup

### Configuration File

`b2p` reads configuration from `$XDG_CONFIG_HOME/b2p/config.toml` (typically
`~/.config/b2p/config.toml`).

```toml
# Maintainer credentials and defaults
api_key = "YOUR_BUGZILLA_API_KEY"
email = "maintainer@example.com"
search_default_role = "assignee"

# Cache settings and privacy controls
[cache]
storage = "memory"     # "memory" (default) or "disk"
persist_bugs = false   # set to true to allow saving bugs & comments on disk
persist_private_bugs = false # never persist bugs with private comments to disk
bug_ttl = 600          # 10 minutes
search_ttl = 240       # 4 minutes
build_ttl = 1200       # 20 minutes
package_ttl = 3600     # 1 hour

# Custom Saved Searches
[[saved_search]]
name = "Core Security"
query = "curl openssh openssl"

[[saved_search]]
name = "Team Needinfo"
query = "teammate@example.com"
role = "needinfo"
status = "open"

# Dynamic Groups
[[group]]
name = "Open CVEs"
rule = 'cve != "" & open'
from = ["Assigned to me", "Core Security"]

[[group]]
name = "Urgent Bugs"
rule = 'priority = "urgent" | severity = "critical"'

# Build Service instances (OBS / IBS)
[[build_service]]
name = "obs"
api = "https://api.opensuse.org"
codestreams = ["openSUSE:Factory"]

[[build_service]]
name = "ibs"
api = "https://api.suse.de"
codestreams = ["SUSE:SLE-15-SP6:Update", "SUSE:SLFO:Main"]
```

### Environment Variables

Environment variables override `config.toml` options:

| Variable | Description |
|---|---|
| `B2P_BZ_KEY` | Bugzilla API key |
| `B2P_EMAIL` | Maintainer email address |
| `B2P_CONFIG` | Path to custom `config.toml` |

### CLI Options

```sh
b2p                     # Start interactive session (ephemeral in-memory cache)
b2p --disk-cache        # Persist cached tracker and build data to disk
b2p --clear-cache       # Wipe on-disk cache (cache.db) and exit
b2p --mock              # Start with offline mock data (safe for demos)
b2p --anonymous         # Start in read-only anonymous mode (writes disabled)
b2p --config /path/cfg  # Load a specific configuration file
```

---

## General Navigation and Controls

### Top Tab Navigation Bar

The top row displays available views and their active state:

```text
 1 Search │ 2 Bugs │ 3 Groups │ 4 Packages             1-4 switch tab
```

- **Switching Tabs**:
  - Press `1`, `2`, `3`, or `4` when not editing a text input.
  - Press `Alt+1` through `Alt+4` at any time, even from within inputs.
- `2 Bugs` is dimmed when no search results have been loaded yet.

### Bottom Status Bar

The bottom bar shows active context:
- Left side: Available keyboard action shortcuts for the focused panel.
- Right side: Network spinners during background requests, notices,
  and `? help`.

### Contextual Help Overlay

Press `?` or `F1` on any screen to open the Help overlay detailing every
keybinding and action valid on that screen. Press `Esc` or `q` to dismiss it.

### Text Editing and Cursor Navigation

All text fields (search input, filters, Tag/Link/Note dialogs, Group modals)
share the unified text editor:
- `Left` / `Right`: Move the cursor through the text.
- `Home` / `Ctrl-A`: Jump to the start of the line.
- `End` / `Ctrl-E`: Jump to the end of the line.
- `Backspace`: Delete the character before the cursor.
- `Delete`: Delete the character under the cursor.
- `Ctrl-U`: Clear the entire input.
- `Ctrl-K`: Delete from the cursor to the end of the line.
- The active editing position is highlighted with an inverted block cursor.

---

## Search View (Tab 1)

The Search screen is your entry point for querying Bug Trackers.

### Query Types (Auto-Detected)

`b2p` inspects the search query syntax automatically:

1. **Bug ID**:
   - Direct ID or prefix: `123456`, `bsc#123456`, `boo#123456`, `jsc#PED-123`.
   - Submitting a Bug ID opens that Bug's **Details View** directly.
2. **Email Address**:
   - An email query (e.g. `alice@example.com`) queries Bugs where that person
     acts in a matched Role (Assignee, Reporter, CC, Needinfo).
3. **Keywords**:
   - Words (e.g. `curl memory leak`) execute a full-text search over Bug
     summaries and keywords across all configured Bug Trackers.

### Saved Searches and Recent Queries

Below the search input are two selection panels:
- **Saved Searches**:
  - Built-in searches automatically available when `email` is configured:
    - *Assigned to me*
    - *Needinfo on me*
    - *Reported by me*
    - *CC'd*
  - Custom searches declared via `[[saved_search]]` in `config.toml`.
    A saved search requires `name` and `query` (a Bug ID, email, or
    keywords). For email queries, `role` (`"assignee"`, `"reporter"`,
    `"cc"`, `"needinfo"`, or `"all"`) and `status` (`"open"`, `"closed"`,
    or `"all"`) can also be configured.
- **Recent Searches**:
  - Session history of executed queries.

**Navigating the Search Screen**:
- `Tab` / `Shift-Tab`: Move focus between Search Input, Saved Searches, and
  Recent Searches.
- `j` / `k` or `↓` / `↑`: Move selection in list panels.
- `Enter`: Run the selected search or submit the typed query.
- Mouse click: Select and execute an entry directly.

### Search Filters

- `r`: Cycle the **Role Filter** (All, Assignee, Reporter, CC, Needinfo).
- `o`: Cycle the **Status Filter** (All, Open, Closed).

---

## Bugs Results View (Tab 2)

When a search returns results, `b2p` opens the two-panel Results View.

### Screen Layout

- **Left Panel (Bug List)**:
  - Columns: Status badge, Priority / Severity, Bug ID, Summary, Matched Role.
  - Active row highlighted with a primary selector indicator.
- **Right Panel (Preview)**:
  - Header: Summary, Bug ID, Status, Resolution, Assignee, Reporter, Deadline.
  - Local Annotations: Attached Tags, Notes, and Package Links.
  - Recent comments, threads, needinfo requests, and activity.

### Navigation and Focus

- `Tab`: Switch focus between the Bug List and the Preview panel.
- `j` / `k` (or `↓` / `↑`): Move selection up and down in the active panel.
- `g` / `G`: Jump to the top / bottom of the list or preview.
- `PageUp` / `PageDown`: Scroll one screen page up / down.
- `m` / `z`: Toggle full-screen mode (maximizes the active panel to 100% width;
  press again to restore split layout).
- `Enter`: Open the selected Bug in the **Details View**.

### Organizing Results

- **Cycle Grouping / Splitting (`b`)**:
  - Groups the list with section headings and counts by:
    - Status (`Open`, `Closed`)
    - Assignee
    - Priority
    - Severity
    - Component
    - Tag
    - Package Link
    - None (flat list)
- **Cycle Sort Column (`s` / `S`)**:
  - `s`: Advance to the next sortable column (ID, Summary, Status, Priority,
    Severity, Date).
  - `S`: Reverse sort direction.
- **Live In-List Filter (`/`)**:
  - Press `/` to display the filter input line.
  - Type characters to filter visible rows dynamically by summary or fields.
  - `Enter`: Commit the active filter and return focus to the list.
  - `Esc`: Clear filter and restore all results.
- **Refresh Upstream (`r`)**:
  - Re-fetches the current query from the Bug Tracker, updating cache.

---

## Bug Details View

Opened by pressing `Enter` on any Bug in Results or Groups.

### Sections

1. **Header**: Summary, full Bug ID, Status, Resolution, Priority, Severity,
   Assignee, Reporter, CC list, Deadline, and Codestream / Package information.
2. **Local Annotations**: Active Tags, Note text, and Package Links.
3. **Comments and Discussion**:
   - Hierarchical comment threads.
   - Private comments clearly identified with a red badge.
   - Needinfo requests and replies highlighted.
4. **Activity History**: Field changes (status transitions, reassignment,
   flags) arranged chronologically.

### Package Preview Panel (Wide Terminals)

On terminals with at least 110 columns, a package preview pane appears on the
right-hand side of the Bug Details view. It displays the Package Overview box
for every linked Package:
- Upstream development project in OBS.
- Configured Codestreams and package versions.
- Linked Bugs in bug2pack.

Press `p` to toggle the preview pane on or off. On narrow terminals (< 110
columns), the preview is hidden by default to keep the bug details legible.

### Keys in Details View

- `j` / `k`, `PageUp` / `PageDown`, `g` / `G`: Scroll through details content.
- `Tab` / `Shift-Tab`: Switch focus between boxes (Details, Comments, Notes,
  Activity, Packages), automatically scrolling off-screen boxes into view.
- `p`: Toggle the package preview side panel on or off (wide terminals).
- `Enter`: On a Bug with a Package Link, opens the Packages View (Tab 4)
  for that Package (`Esc` returns).
- `L`: Accept a suggested Package Link (e.g. from security summaries)
  and link it immediately.
- `t`: Open Tag management dialog.
- `n`: Open Note editor dialog.
- `l`: Open Package Link dialog.
- `u`: Update the Bug (see [Updating a Bug](#updating-a-bug)).
- `c`: Add a Comment.
- `r`: Reply: a list of the Comments asks which one.
- `F5`: Re-fetch the Bug (`r` replies here).
- `Esc` or `Backspace`: Return to the previous screen (Results or Groups).

---

## Updating a Bug

`u` opens the update dialog on the selected Bug, from Results, Details or
Groups. `c` adds a Comment only, and on the Details screen `r` lists the
Comments so you choose the one to reply to. These are the only ways `b2p`
writes to a Bug Tracker. They need an API key: in anonymous mode they refuse
to open.

### The form

`Tab` / `Shift-Tab` move between fields. Fields you leave alone are not
changed.

| Field | How to fill it |
|---|---|
| Status | `←` / `→` choose a Status |
| Resolution | Shown only with `RESOLVED`, and required then |
| Assignee, QA contact | An email address |
| Priority, Severity | `←` / `→` choose |
| CC | The people now in CC: delete a name to remove, add one to add |
| Needinfo | The people now asked: delete a name to clear, add one to ask |
| Comment | Several lines: `Enter` starts a new line |
| Private | `Space` or `p` toggles |

`p` switches the Comment between public and private anywhere but in a text
field, where it types a letter: use `Ctrl-P` there. On the summary, `p`
switches too.

### Comment and Reply

`c` shows only the Comment and its privacy. `r` first lists the Comments
(`j` / `k`, `Enter`); the dialog then quotes the one you answer and writes
the reply marker. A Reply to a Private Comment is private until you switch it.
The same summary and confirmation follow.

### Sending

1. `Ctrl-S` (or `Enter` outside the Comment) checks the form. A Status of
   `RESOLVED` without a Resolution is refused here, before any request.
2. Every email you add (assignee, QA contact, CC, needinfo) is looked up on
   the Bug Tracker: when you leave its field, and again here. The answer
   shows below the field: `… checking`, `✓ known`, `✗ not known` or
   `? not checked` with the reason. Logins match whatever their case.
   Removals are not checked.
3. A summary lists every change as `field: old → new`, and what the lookup
   found. `Enter` or `y` writes it; `Esc` goes back to the form. Nothing is
   sent before this.

### When a check fails

- **Unknown email**: the summary marks it `✗` and `Enter` / `y` do nothing.
  If the Bug Tracker cannot answer, the email is marked `?`, never passed
  silently.
- **The Bug changed while you edited** (a new Comment, another change): the
  changes are shown and you choose `F` force, `r` rework on the current Bug,
  or `Esc` cancel.
- **Force** (`F`) never writes by itself: it asks a second question, and only
  `y` or `Y` writes, going past the warnings shown; `Enter` does not.

### Drafts

What you typed is kept in `$XDG_STATE_HOME/b2p/drafts/` (one file per Bug)
when you press `Tab`, or `Esc`. Opening the dialog again restores it. A draft
is removed when the update is written, or with `Ctrl-X`.

---

## Groups View (Tab 3)

The Groups View provides an automated dashboard grouping candidate Bugs by
rules you define.

### How Groups Work

1. **Candidate Pool**: Candidates are collected from the results of configured
   Saved Searches plus any Bug that carries a local Annotation (Tags, Notes,
   Package Links).
2. **Automatic Membership**: A Bug joins a Group whenever its fields or
   Annotations satisfy the Group's **Rule**.
3. **Overlapping**: A Bug can match and appear in multiple Groups.
4. **Offline Retention**: If a tracker is unreachable, Bugs with local
   Annotations remain visible in their Groups marked as *unavailable*.

### Layout and Navigation

- **Left Panel (Group List)**: Configured Groups with matching Bug counts.
- **Right Panel (Group Bugs)**: Bugs matching the selected Group.
- `Tab`: Switch focus between Group List and Bug List.
- `j` / `k`: Select group or navigate bugs.
- `Enter` on Bug List: Open the Bug in Details View.

### Managing Groups in the TUI

You can create, modify, and delete Groups directly within the TUI without
editing `config.toml` manually:

- **Add Group (`a` or `+`)**: Opens the Group Creation dialog.
- **Edit Selected Group (`e`)**: Opens the Group Editor dialog.
- **Delete Selected Group (`d` or `x`)**: Deletes the selected Group from
  configuration after confirmation.

### Group Modal Dialog

The Group dialog provides three fields:

1. **`Name`**: The display name of the Group.
2. **`Rule`**: A Rule expression. Syntax validation runs automatically as you
   type connector characters (`&`, `|`) and upon leaving the field. If an error
   is detected, a descriptive error message highlights the 1-based column.
3. **`From`**: Dropdown selector choosing candidate Saved Searches:
   - Press `Space` or `Enter` on an option to toggle its checkbox `[X]`.
   - If no searches are selected, candidates are drawn from all Saved Searches.
- **Dialog Navigation**:
  - `Tab` / `↓`: Move to the next field.
  - `Shift-Tab` / `↑`: Move to the previous field.
  - `Enter` on `Rule` or `From`: Validate and save the Group to `config.toml`.
  - `Esc`: Cancel without saving.

---

## Packages View (Tab 4)

The Packages View connects source packages with Build Service instances (OBS
and IBS) across configured Codestreams.

### Opening the Packages View

- Press `4` or `Alt+4` to switch to Tab 4 at any time.
- Press `Enter` on a Bug with a Package Link in the Details view to inspect that
  specific Package. Pressing `Esc` returns directly to Details.

### Left Panel: Linked Packages List

- Displays every source Package carrying at least one Package Link in your
  local Annotations, sorted alphabetically with linked Bug counts.
- `j` / `k` or `Down` / `Up`: Move the selection cursor to another Package
  without loading or fetching data.
- `Enter`: Load the selected Package across all configured Codestreams and
  move focus to the Package Overview box.

### Right Panel: Package Overview and Project Boxes

For the selected Package, the right panel renders a scrollable series of
rounded boxes:

1. **Package Overview Box**:
   - **Devel Project (OBS)**: Upstream development project in OBS.
   - **Codestreams & Versions**: A table of configured Codestreams starting
     with `openSUSE:Factory`, displaying the package version for each.
   - **Linked Bugs in bug2pack**: Every Bug carrying a Package Link to this
     Package, with its Bug ID and summary. Bugs in this list are selectable
     using `j` / `k` or `Down` / `Up`. Pressing `Enter` opens the Bug Details
     in a floating popup modal.

2. **Project Boxes (per Codestream)**:
   Each configured Codestream has its own box with a 2-column layout:
   - **Left Column**:
     - **Open Requests**: Active submit, delete, or maintenance requests.
     - **Build Status**: Active build status per repository and architecture
       (`succeeded`, `failed`, `broken`, `building`), with inactive targets
       (`excluded`, `disabled`) hidden.
     - **Changelog**: Recent changelog entries with dates, authors, and text.
   - **Right Column (Referenced in Changelog)**:
     - **CVEs**: Unique CVE identifiers mentioned in the changelog.
     - **Bugzilla**: Unique Bugzilla bug references, normalised to
       `bsc#` (`boo#` and `bnc#` are other spellings of `bsc#`).

### Keys in Packages View

- `Tab` / `Shift-Tab`: Cycle focus through boxes one by one (Package list,
  Package Overview, and each Codestream project box).
- `Enter`:
  - On the Package list: fetch and load the chosen Package.
  - On the Package Overview: open the selected linked Bug in a floating
    Bug Details popup overlay (without package preview pane).
  - On a Project box: expand or collapse the list of referenced CVEs and
    Bugzilla bugs (showing up to 5 by default).
- `j` / `k` or `Down` / `Up`:
  - On the Package list: move cursor selection without fetching.
  - On Package Overview: navigate through the linked Bugs list.
  - On a Project box: scroll package details and changelogs.
- `PageUp` / `PageDown`: Scroll through package details and changelogs.
- `r`: Refresh package info across all Codestreams, bypassing cached data.
- `Esc`: Return focus to list (if on details) or return to previous screen
  (or close floating popup).

---

## Rule Expression Language

Rules are expressions evaluated against Bug attributes and local Annotations.

### Field References

| Field | Aliases | Target | Type |
|---|---|---|---|
| `id` | - | Bug ID (e.g. `123456`) | Scalar |
| `summary` | - | Bug summary text | Scalar |
| `status` | - | Upstream status name | Scalar |
| `open` | - | Status is Open (`true`/`false`) | Boolean |
| `closed` | - | Status is Closed (`true`/`false`) | Boolean |
| `priority` | - | Priority string | Scalar |
| `severity` | - | Severity string | Scalar |
| `assignee` | - | Assignee email | Scalar |
| `reporter` | - | Reporter email | Scalar |
| `deadline` | `dateline` | Deadline date string | Scalar |
| `tag` | `tags` | Local Tags | Set |
| `package` | `packages` | Local Package Links | Set |
| `cve` | `cves` | CVE identifiers | Set |
| `needinfo` | - | Needinfo requestee emails | Set |

### Operators

- **Exact Match (`=`)**:
  - `status = "IN_PROGRESS"`
  - `package = "curl"` (checks if the package set contains `"curl"`)
- **Inequality (`!=`)**:
  - `status != "RESOLVED"`
  - `priority != "low"`
- **Pattern Match (`~=` or `~`)**:
  - Matches regex patterns or wildcard strings against scalar fields or set
    elements:
  - `summary ~= "^VUL-[0-9]"`
  - `tags ~= "cve*"`
- **Set Membership (`has`)**:
  - `cve has "CVE-2024-1234"`
  - `needinfo has "alice@example.com"`

### Pattern Syntax and Wildcards

- **Wildcard `*`**: Matches zero or more arbitrary characters (`curl*` matches
  `curl`, `curl-mini`, `curl-devel`).
- **Wildcard `?`**: Matches exactly one arbitrary character (`bsc#100000?`).
- **Regex `^`**: Anchors matching to the beginning of the field (`^VUL-0`).
- **Regex `$`**: Anchors matching to the end of the field (`update$`).

### Logical Connectors and Grouping

- **Conjunction**: `&`, `&&`, or `and`
- **Disjunction**: `|`, `||`, or `or`
- **Negation**: `not` or `!`
- **Parentheses**: `(` and `)` for controlling precedence.

### Rule Examples

- Open security bugs:
  ```text
  cve != "" & open
  ```
- Urgent curl bugs:
  ```text
  package = "curl" & (priority = "urgent" | severity = "critical")
  ```
- Bugs with upcoming deadlines:
  ```text
  deadline != "" & not closed
  ```
- Tagged review items assigned to you:
  ```text
  tags has "review" & assignee = "maintainer@example.com"
  ```

---

## Local Annotations

Annotations enrich Bugs with private local knowledge. In accordance with
[ADR 0001](adr/0001-annotations-are-local-only.md), Annotations are stored
exclusively in `$XDG_DATA_HOME/b2p/annotations.db`. They are never published to
the Bug Tracker and never lost on cache clears.

Annotations can be managed on any selected Bug in **Results**, **Details**,
or **Groups** screens.

### 1. Tags (`t`)

- Press `t` to open the Tag management dialog.
- Enter a tag name (letters, digits, dashes, underscores).
- If the Tag already exists on the Bug, selecting it removes the Tag.
- Press `Enter` to commit, or `Esc` to close.
- Attached Tags appear as colored badges in previews and details, and can be
  used in list splitting (`b`) and Group rules.

### 2. Notes (`n`)

- Press `n` to open the Note dialog.
- Type free-form multi-line text. `Enter` inserts a new line; `Ctrl-Enter`
  (or `Ctrl-S`) saves the Note.
- Arrow keys, Backspace, Delete, and editing shortcuts are fully supported.
- To delete a Note, open the dialog, clear all text (`Ctrl-U`), and press
  `Ctrl-Enter`.
- Bugs with Notes display a `[Note]` marker in lists and the complete note in
  the preview and details header.

### 3. Package Links (`l`)

- Press `l` to open the Package Link dialog.
- Enter the source package name (e.g. `curl`, `shadow`).
- If already linked, entering the name again removes the link.
- Press `Enter` to confirm, or `Esc` to cancel.
- Package Links feed list grouping (`b`), group candidate pooling, and Rule
  evaluations (`package = "curl"`).

---

## Maintainer Workflows and Recipes

### Workflow 1: Morning Triaging and CVE Review

1. Launch `b2p`.
2. From Tab 1 (Search), select the built-in Saved Search **Assigned to me** and
   press `Enter`.
3. In Results (Tab 2), press `b` to group the list by **Status** or
   **Severity**.
4. Use `j` / `k` to review each Bug preview.
5. If a Bug concerns security:
   - Press `t` and add tag `cve`.
   - Press `l` and enter the affected package name (`curl`).
6. Press `3` to switch to the Groups dashboard to see the Bug automatically
   categorized under your `Open CVEs` group.

### Workflow 2: Focusing on a Specific Package

1. In Search (Tab 1), type `package:curl` or `curl` and press `Enter`.
2. Cycle sorting with `s` until sorted by **Priority** or **Date**.
3. For Bugs requiring action, attach a private note with `n` (e.g.
   `"Patched in Factory; waiting for submit request acceptance"`).
4. Use `/` to filter the list instantly for specific terms like `crash`.

### Workflow 3: Organizing Work with Custom Groups

1. Switch to Groups with Tab `3`.
2. Press `a` to create a new group:
   - **Name**: `Needs Review`
   - **Rule**: `tags has "review" & open`
   - **From**: Check `Assigned to me` and `CC'd`.
3. Press `Enter` to save.
4. Any bug you tag with `review` immediately appears in this Group.

---

## Complete Keybinding Reference

### Global Navigation

| Key | Action |
|---|---|
| `1` / `Alt+1` | Switch to Tab 1 (Search) |
| `2` / `Alt+2` | Switch to Tab 2 (Bugs Results) |
| `3` / `Alt+3` | Switch to Tab 3 (Groups) |
| `4` / `Alt+4` | Switch to Tab 4 (Packages) |
| `?` / `F1` | Open Help overlay |
| `Esc` | Close dialog / return to previous screen |
| `q` / `Ctrl-C` | Quit `b2p` |

### Search Screen (Tab 1)

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab` | Move focus between Input, Saved Searches, Recent |
| `j` / `k` or `↓` / `↑` | Navigate entries in lists |
| `Enter` | Submit search query or run selected search |
| `r` | Cycle Role Filter (All, Assignee, Reporter, CC, Needinfo) |
| `o` | Cycle Status Filter (All, Open, Closed) |

### Results Screen (Tab 2)

| Key | Action |
|---|---|
| `Tab` | Switch focus between Bug List and Preview panel |
| `j` / `k` or `↓` / `↑` | Move selection up / down |
| `g` / `G` | Jump to top / bottom |
| `PageUp` / `PageDown` | Scroll page up / down |
| `Enter` | Open selected Bug in Details View |
| `m` / `z` | Toggle panel maximize (full-screen list or preview) |
| `b` | Cycle list grouping / splitting |
| `s` | Cycle sort column |
| `S` | Reverse sort order |
| `/` | Open live filter bar |
| `r` | Refresh query results from tracker |
| `L` | Accept suggested Package Link |
| `t` | Open Tag dialog for selected Bug |
| `n` | Open Note dialog for selected Bug |
| `l` | Open Package Link dialog for selected Bug |

### Details Screen

| Key | Action |
|---|---|
| `Enter` | Open Package in Packages View (if linked) |
| `j` / `k` or `↓` / `↑` | Scroll content up / down |
| `g` / `G` | Jump to top / bottom |
| `PageUp` / `PageDown` | Scroll page up / down |
| `Tab` / `Shift-Tab` | Switch between boxes (auto-scrolls into view) |
| `p` | Toggle Package preview panel (wide terminals) |
| `L` | Accept suggested Package Link |
| `t` | Open Tag dialog |
| `n` | Open Note dialog |
| `l` | Open Package Link dialog |
| `u` | Update the Bug |
| `c` | Add a Comment |
| `r` | Reply: choose which Comment |
| `F5` | Re-fetch the Bug |
| `Esc` / `Backspace` | Return to Results or Groups |

### Groups Screen (Tab 3)

| Key | Action |
|---|---|
| `Tab` | Switch focus between Group List and Bug List |
| `j` / `k` or `↓` / `↑` | Navigate groups or bugs |
| `Enter` on Bug List | Open selected Bug in Details View |
| `a` or `+` | Add a new Group |
| `e` | Edit selected Group |
| `d` or `x` | Delete selected Group |
| `r` | Refresh candidate pools and re-evaluate rules |
| `t` | Open Tag dialog on selected Bug |
| `n` | Open Note dialog on selected Bug |
| `l` | Open Package Link dialog on selected Bug |

### Packages Screen (Tab 4)

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab` | Cycle focus through boxes one by one |
| `Enter` on Project | Expand or collapse referenced CVEs and Bugzilla bugs |
| `j` / `k` or `↓` / `↑` | Move selection in list or scroll details |
| `PageUp` / `PageDown` | Scroll package details and changelog |
| `r` | Refresh package info from Build Services |
| `Esc` | Return focus to list (if on details) or exit |

### Text Editing and Dialogs

| Key | Action |
|---|---|
| `Left` / `Right` | Move cursor one character left / right |
| `Home` / `Ctrl-A` | Move cursor to beginning of input |
| `End` / `Ctrl-E` | Move cursor to end of input |
| `Backspace` | Delete character before cursor |
| `Delete` | Delete character at cursor |
| `Ctrl-U` | Clear all text |
| `Ctrl-K` | Delete to end of line |
| `Tab` / `↓` | Move to next dialog field |
| `Shift-Tab` / `↑` | Move to previous dialog field |
| `Space` / `Enter` | Toggle option in dropdown list |
| `Enter` | Submit / save dialog |
| `Esc` | Cancel / close dialog |
