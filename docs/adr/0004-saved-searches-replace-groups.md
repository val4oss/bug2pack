# Saved Searches replace Groups

**Groups** and their **Rules** are removed. A Maintainer organises Bugs with
**Saved Searches** (named queries sent to the **Bug Tracker**), **Tags**,
**Notes** and **Package Links**. The tab bar keeps three screens: Search,
Results and Packages.

Groups were a local filter: they fetched Saved Search results, added the Bugs
carrying an Annotation, and kept those satisfying a Rule written in a small
expression language. Saved Searches made them redundant. A Saved Search
already returns exactly the Bugs the Maintainer asks a Bug Tracker for, it
is one key away in the search view, and it needs no second concept, no
second grammar and no second screen to learn. Groups also never answered the
question a Saved Search answers better: what is still open on the tracker
right now.

## Considered Options

- **Keep Groups as a saved local filter** (the state before this decision):
  two ways to reach a list of Bugs, a Rule language with a single consumer,
  and a config section nobody needs. Group membership was computed over the
  results of the Saved Searches, so the same list arrived twice.
- **Rule expression language** ([ADR 0003](./0003-rule-expression-language.md),
  deleted): it existed only for Groups. Its stated second use, field
  qualifiers in the search box, is still unbuilt; it will be designed, with
  its syntax, when that search needs it, not before.
- **Keep the parser for later**: dead code with tests and an ADR, drifting
  away from whatever the search box will actually need.

## Consequences

- `[[group]]` sections left in a `config.toml` are read only to name them and
  ignored; b2p shows one startup warning per section, pointing at
  `[[saved_search]]`. Nothing else in the file is lost.
- `Group`, `Rule`, `GroupStore`, the Groups screen and the tab 3 shortcut are
  gone from the domain, the application layer, the TUI and the config.
- Tab numbers shift: Packages is `3`. `4` and `Alt+4` do nothing, like any
  other unbound key.
- Split by (the headings of the Bug list) is unaffected: it is a display
  operation, never a Group.
- A Bug a Maintainer wants to keep an eye on is kept by a Tag or a Note,
  which survives the Bug being unfetchable.
