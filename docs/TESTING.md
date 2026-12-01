# Testing

How tests are organised in bug2pack. The strategy itself is in
[TDD.md](./TDD.md#testing-strategy); this page is the practical guide.

Two rules apply to every test (see [AGENTS.md](../AGENTS.md)):

- **No network, no credentials.** Tests never reach a real Bug Tracker or
  Build Service and never read a real API key.
- **Anonymised data only.** No real emails, names or private Bug content in
  any fixture.

Run everything with `just test`; the full gate is `just check`.

## Where each kind of test lives

- **Domain unit tests**: `#[cfg(test)] mod tests` in each `b2p-domain` file;
  data built in the test.
- **Use-case tests**: `b2p-app/src/tests.rs`; hand-written stubs of ports.
- **Port contract tests**: `b2p-app/src/contract.rs` (feature
  `test-support`); data given by each adapter.
- **Fake adapters**: `b2p-fake/src/tests.rs`; data in
  `b2p-fake/fixtures/*.json`.
- **HTTP adapter tests**: `b2p-bugzilla/tests/`; recorded responses in
  `tests/fixtures/*.json` served by `wiremock`.
- **View tests**: `#[cfg(test)]` code in `b2p-tui`; `TestBackend` and `insta`
  snapshots.

The example tests that show each pattern are `example_view_snapshot` in
`b2p-tui/src/testing.rs` and `b2p-bugzilla/tests/example.rs`. Real tests
replace them as the slices land.

## Acceptance and random-session tests (TUI)

Two kinds of test sit above the unit and view tests of `b2p-tui`:

- `acceptance.rs` plays the "Done when" list of a slice as a Maintainer
  would, on the fake data: type, press Enter, look at the screen. It also
  holds the snapshots of the error and empty states (a Bug that does not
  exist, a tracker that is down, a search with no hit) and the check that
  no control or text-direction character from a Bug Tracker reaches a
  terminal cell, on any screen.
- `fuzz.rs` plays random sessions: keys, hostile characters, answers that
  arrive late or out of order, ticks and resizes. After every step
  `check_invariants` (in `testing.rs`) asserts what the views rely on, so a
  state that is wrong but does not panic is caught too. A failure names the
  seed and the step, and the sequence is the same on every run.

`just test` runs short sessions (1,500 steps each). `just fuzz` runs long
ones (40,000 by default, or `just fuzz 200000`) in release mode; run it
after changing the model, the update function or a view.

When a new rule is added to the model (a screen needs its data, a panel
cannot be hidden twice), add it to `check_invariants`.

## Port contract tests

`b2p_app::contract` holds the behaviour every implementation of a port must
have: a missing Bug gives `NotFound`, adding a Tag twice changes nothing, and
so on. Each `check_*` function takes the facts it needs (which Bug exists,
...) as parameters, because every implementation holds different data.

To wire a new adapter, enable the feature in its dev-dependencies and call
the matching function from a test:

```toml
[dev-dependencies]
b2p-app = { path = "../b2p-app", features = ["test-support"] }
```

```rust
#[tokio::test]
async fn honours_the_bug_tracker_contract() {
    let tracker = MyAdapter::new(/* test server or fixtures */);
    b2p_app::contract::check_bug_tracker(&tracker, &expectations).await;
}
```

`b2p-fake` runs all four contracts today. A contract test that never fails
proves nothing: when you add a check, break the fake on purpose once and see
it fail.

## Adapter tests with `wiremock`

HTTP adapters are tested against a local `wiremock` server that answers with
a recorded, anonymised response. The helpers are in
`b2p-bugzilla/tests/support/mod.rs`:

- `mock_server()` starts the server; `rest_url(&server)` is its base URL.
- `mount_recorded(&server, "bug", "bug_example.json")` answers
  `GET /rest/bug` with `tests/fixtures/bug_example.json`, when the request
  carries the API key. Anything else gets a 404.
- `assert_key_sent(&server)` checks that the adapter sent the API key in both
  the `X-BUGZILLA-API-KEY` header and `api_key` query parameter.

Use the last helper in every adapter test that sends a key.

### Adding a fixture

1. Put the anonymised response in `tests/fixtures/<name>.json`, one file per
   endpoint and case (`bug_private_403.json`, `search_by_email.json`, ...).
2. Mount it with `mount_recorded` (or a `wiremock` `Mock` for errors).
3. Cover the error bodies too: Bugzilla answers some errors with HTTP 200 and
   `"error": true`.

Domain-shaped fixtures for the fakes go in `b2p-fake/fixtures/`; a test there
rejects any address that is not on `example.com` or `example.org`.

### Anonymising a recorded response

The key is kept secret and redacted from logs. Never paste a response into a
file before cleaning it, and never commit the API key.

1. Record with the key taken from the environment, for example
   `curl "https://apibugzilla.suse.com/rest/<endpoint>?api_key=$B2P_BZ_KEY"`,
   outside the repository.
2. Replace every email with `<name>@example.com` or `@example.org`, keeping
   the same replacement for the same person across the file.
3. Replace real names, logins and avatars the same way.
4. Renumber Bug IDs to the `1000xxx` range, consistently.
5. Replace private Comment text and any internal host, path or ticket link by
   neutral text. Keep the structure and field names: that is what the test is
   about.
6. Search the result for `@`, `suse`, `http` and your own name, then delete
   `raw.json`.

The example fixture in `tests/fixtures/bug_example.json` is hand-made in
Bugzilla's response shape; Slice 2 replaces it with anonymised recordings.

## View tests

A view is rendered into Ratatui's `TestBackend` at a fixed size and compared
with a snapshot:

```rust
let screen = crate::testing::render(80, 20, |frame| view.render(frame));
insta::assert_snapshot!(screen);
```

- Always use a fixed size; use the same few sizes everywhere.
- Snapshots hold text and layout, not colours.
- Snapshots live in `snapshots/` next to the source file and are committed.
- Feed views with `b2p-fake` data, never with ad hoc strings, once a view
  shows Bugs.

### Reviewing snapshots (`just snap`)

A new or changed view makes its test fail and writes a `.snap.new` file next
to the snapshot. Review the differences, then accept or reject them:

```sh
cargo install cargo-insta --locked   # once
just snap                            # cargo insta review
```

Read every difference: a snapshot that was accepted without reading is a
test that checks nothing. Without `cargo-insta`, rename the `.snap.new` file
to `.snap` and delete its `assertion_line:` line. Commit the `.snap` files
with the code change; never commit a `.snap.new`.
