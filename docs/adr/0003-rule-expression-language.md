# Rules use a small expression language

Rules are written as one-line expressions in `config.toml`, e.g.
`rule = 'summary ~ "^VUL-0: CVE" and open'`, over Bug fields and Annotations
(`id, summary, status, open/closed, priority, severity, assignee, reporter,
tag, package, cve, needinfo`) with `= != ~ has`, `and / or / not` and
parentheses. The same grammar will become the search box's field qualifiers,
so it is designed once and users learn it once.

## Considered Options

- **Structured TOML tables** (`all = [{ summary_matches = "..." }, ...]`): no
  parser to write, but verbose, hard to read for nested conditions, and not
  reusable as search syntax.

## Consequences

- Users' configs depend on the grammar: changes must stay backward compatible
  or come with a migration.
