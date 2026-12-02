# Rules use a small expression language

Rules are written as one-line expressions in `config.toml`, e.g.
`rule = 'summary ~= "^VUL-0: CVE" & open'`, over Bug fields and Annotations
(`id, summary, status, open/closed, priority, severity, assignee, reporter,
deadline, tag/tags, package/packages, cve/cves, needinfo`) with
`= != ~ ~= has`, `and / or / not` (or `& / |`), and wildcards `* ?` or regex
patterns, and parentheses. The same grammar will become the search box's
field qualifiers, so it is designed once and users learn it once.

Patterns are regular expressions with two glob conveniences, translated
before compiling: `*` becomes `.*` and `?` becomes `.`, except where they
already have a regex meaning, namely a `*` right after `.` or `\`, and a
`?` right after `(`, `*`, `+` or `\`. So `curl*` is a glob, `curl.*` is a
regex, and `(?i)curl` keeps its flag. Write `\*` or `\?` for a literal
character.

## Considered Options

- **Structured TOML tables** (`all = [{ summary_matches = "..." }, ...]`): no
  parser to write, but verbose, hard to read for nested conditions, and not
  reusable as search syntax.

## Consequences

- Users' configs depend on the grammar: changes must stay backward compatible
  or come with a migration.
