# Workspace with one crate per layer and per adapter

bug2pack is a Cargo workspace with one crate per Clean Architecture layer
(`b2p-domain`, `b2p-app`, `b2p-tui`) and one crate per adapter
(`b2p-bugzilla`, `b2p-obs`, `b2p-store`, `b2p-fake`), wired together by the
`bug2pack` crate, which builds the `b2p` binary. Within a single crate the
dependency rule is only a convention; across crates the compiler enforces
it, and new Bug Trackers (Jira, GitHub) are added as new `b2p-<tracker>`
crates without touching the core.

## Considered Options

- **Single crate with `domain/`, `app/`, `adapters/`, `tui/` modules**:
  simpler to start with, but nothing stops an inner module from importing an
  outer one, and erosion is silent.

## Consequences

- Port traits live in `b2p-app`; `b2p-domain` stays free of async and I/O.
- `b2p-tui` depends on `b2p-app` only, never on an adapter crate.
