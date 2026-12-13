# Verify the context engine

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --no-default-features
cargo test --locked --no-default-features --features cli
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps
```

[Engine tests](assistance.rs) cover input boundaries, task relevance, approved history, later dismissals, current failures, budget limits and duplicate prevention. [Intent tests](intent.rs) cover conflicting formats, databases, ambiguous follow-ups, candidate filtering and stale approvals. [Interface tests](transports.rs) verify that previews stay local and compare approved context, prompt, hook and MCP responses without invoking a coding model.

The optional [database test](postgres.rs) requires an empty disposable local PostgreSQL database. Set `LEANHOP_TEST_DATABASE_URL` to a libpq keyword string such as `host=/tmp dbname=leanhop_test`. The test creates a dedicated schema and synthetic fixture, runs the CLI with read-only transactions and removes the test schema. Never use your personal history for this test.

```sh
cargo test --locked --test postgres -- --include-ignored
```

These tests verify which text reaches the agent interface. Measuring savings requires separate matched runs with the same acceptance checks, model, tools and starting code.

## Offline reporting

`cargo test --locked` exercises the replay, trajectory and prompt comparison fixtures. The database test checks that report generation also works in a read-only transaction.

For a visual check, install `playwright-core` locally and point `CHROME_PATH` at a Chrome binary. The browser test checks the comparison results and responsive controls at four widths and fails on network requests.

```sh
cargo run --locked -- report --demo -o demo.html
node tests/browser/dashboard.cjs demo.html
```

## Checkpoint capture

On macOS and Linux, `cargo test --locked --test tracking` creates disposable Git repositories with synthetic files and no remotes. It covers recovery of an overwritten draft, explicit commit reuse, untracked files, wrong keys, hook isolation, replay timing and large patches. It never uses the working repository as a fixture. The browser test checks selectable patch-distance bars too.

The GitHub tests simulate the filtered gh responses in disposable repositories. They cover open and unmerged PRs, stale or dismissed approvals, changed heads, unknown revisions, revision-only history and repeat squash merges. With a disposable database configured as above, `cargo test --locked -- --include-ignored` also verifies the conclusion table and uses a loopback model fixture for failure, billed retries and duplicate delivery. This does not evaluate model quality.
