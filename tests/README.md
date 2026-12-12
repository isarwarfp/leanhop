# LeanHop test guide

Use Rust 1.85+ and Cargo. The default tests use synthetic fixtures, a disposable Git repository and [public benchmark measurements](../docs/VALIDATION.md). Network and database tests are opt-in. The public dataset contains no prompts, responses, patches or credentials.

```sh
cargo test --locked
cargo test --locked --no-default-features
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

| Target | Coverage |
| --- | --- |
| [Public replay](../examples/replay_public.rs) | Per-request totals and independent evaluation outcomes across six open-source projects. Run with `cargo test --locked --example replay_public`. |
| [Prompts and MCP](prompts.rs) · [First run](first_use.rs) | Tool discovery, invalid messages, private hook input, CLI setup and demo files. |
| [Trajectory](trajectory.rs) · [Single turns](analysis.rs) | Correction evidence, scope changes, telemetry gaps, partial logs and private text. |
| [Replay](replay.rs) · [Delivery](delivery.rs) | Overlapping sessions, reused turn IDs, missing counters, review dismissal and real Git diff fingerprints. |
| [Adapters](adapters.rs) · [CLI](cli.rs) | Input shapes, interrupted streams, exports and command behavior. |
| [Advisor](advisor.rs) | Historical cutoff, eligibility, schema, destination and a loopback mock endpoint. |
| [PostgreSQL](postgres.rs) | Transaction rollback, metadata-only lookups, encrypted content, concurrent retries, deletion, invitations and group thresholds. |
| [Original lifecycle](lifecycle.rs) · [Recommendation examples](recommendations.rs) | The design fixtures and their limitations. These predate the code and check the illustrative examples separately. |

## Opt-in integration suite

Use a **disposable local database**. The tests create tables and synthetic tasks. They exercise deletion and retain tombstones. Never use your personal task history or production database.

```sh
cargo build --locked
export LEANHOP_DATABASE_URL="host=/tmp dbname=leanhop_test user=$(whoami)"
export LEANHOP_KEY="$(target/debug/leanhop keygen)"
cargo test --locked -- --include-ignored --test-threads=1
```

The CLI test substitutes local scripts for Codex and GitHub. The advisor test uses a mock HTTP endpoint. None of these tests invoke a paid AI or a real Jira tenant.

## Browser verification

Generate the demo from the current source, or use the included HTML. The browser test requires Node, Playwright Core and Chrome. Set `CHROME_PATH` when Chrome is installed somewhere other than the standard macOS location.

```sh
tools_dir="$(mktemp -d)"
npm install --prefix "$tools_dir" --ignore-scripts playwright-core
NODE_PATH="$tools_dir/node_modules" node tests/browser/dashboard.cjs examples/leanhop-dashboard.html
```

The test opens the report locally, checks four widths, exercises filters, tabs, task search, details, hover and CSV download, and fails on unexpected network requests or page errors. Screenshots go to a fresh temporary directory.
