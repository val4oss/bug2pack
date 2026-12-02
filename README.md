# bug2pack

<div align="center">
  <img 
    src="docs/img/logo.png"
    alt="bug2pack project logo"
    width="128" height="128"
  >
  <p align="center">
    Bur repport to Package.
  </p>
</div>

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

## Configuration

| Setting | Environment | `~/.config/b2p/config.toml` |
|---------|-------------|-----------------------------|
| Bugzilla API key | `B2P_BZ_KEY` | `api_key` |
| Your email (for *Assigned to me*, ...) | `B2P_EMAIL` | `email` |

Environment variables take precedence over the config file. OBS/IBS access
goes through your existing `osc` setup.

### Cache

Data is cached in `$XDG_CACHE_HOME/b2p/cache.db`. Time-to-live (TTL) defaults
can be overridden in `~/.config/b2p/config.toml` (in seconds):

```toml
[cache]
bug_ttl = 600      # 10 minutes
search_ttl = 240   # 4 minutes
build_ttl = 1200   # 20 minutes
package_ttl = 3600 # 1 hour
```

Press `r` in the TUI to manually refresh the current view from upstream.

### Saved Searches

Configure custom Saved Searches in `config.toml`:

```toml
[[saved_search]]
name = "Core packages"
query = "curl openssh"
```

When `email` is configured (or via `B2P_EMAIL`), built-in searches
(*Assigned to me*, *Needinfo on me*, *Reported by me*, *CC'd*) appear
automatically at the top of the search view. Use `Tab` / `Shift-Tab` to
navigate between the search input, Saved Searches, and Recent searches.

## Documentation

- [User Guide](docs/usage.md)
- [Technical Design Document](docs/TDD.md)
- [Glossary](GLOSSARY.md)
- [Architecture Decision Records](docs/adr/)

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE).
