# bug2pack

> Bug report to Package

A fast, keyboard-driven Terminal User Interface (TUI) written in Rust to
streamline the daily workflow of package maintainers.
By interfacing directly with openSUSE/SUSE Bugzilla and the Build Services
(OBS/IBS), `b2p` lets maintainers track bugs, interact with them, and retrieve
relevant information about distribution packages, all without leaving the
terminal.

## Status

Early development. The TUI runs on fake data only: no real Bug Tracker or
Build Service is reachable yet.

```sh
just mock        # search, list, preview and read fake Bugs
just check       # format, lint, test, dependency rules, licenses
```

Search a Bug ID (`bsc#1000001`), an email (`alice@example.com`) or keywords
(`curl`). Press `F1` for the keys. The plan is in
[docs/PLAN.md](docs/PLAN.md).

## Configuration (planned)

| Setting | Environment | `~/.config/b2p/config.toml` |
|---------|-------------|-----------------------------|
| Bugzilla API key | `B2P_BZ_KEY` | `api_key` |
| Your email (for *Assigned to me*, ...) | `B2P_EMAIL` | `email` |

Environment variables take precedence over the config file. OBS/IBS access
goes through your existing `osc` setup.

## Documentation

- [Technical Design Document](docs/TDD.md)
- [Glossary](GLOSSARY.md)
- [Architecture Decision Records](docs/adr/)

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE).
