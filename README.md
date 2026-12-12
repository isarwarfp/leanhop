# LeanHop

**See which turn cost the most and what to change in your next prompt.**

LeanHop is a local Rust library and CLI for AI-assisted development. Follow a task from its first prompt to the merged change, separate corrections from new requirements, and turn the evidence into a better starting brief.

[Download the offline demo](https://github.com/isarwarfp/leanhop/raw/refs/heads/main/examples/leanhop-dashboard.html) · [Record a real task](docs/QUICKSTART.md) · [How measurements work](docs/MEASUREMENT.md) · [Replay public projects](docs/VALIDATION.md)

![LeanHop task trajectory with a linked correction, a scope change and a suggested next prompt](docs/dashboard.png)

## Start in two commands

```sh
brew install isarwarfp/tap/leanhop
leanhop demo
```

The demo opens a standalone HTML file in your browser. No database, account or AI key is required. On a headless machine, use `leanhop demo -o demo.html` and open the file locally. You can also download the HTML above without installing anything.

The demo contains 32 fictional tasks. The **orders** graph starts on turn two. It used 6,000 of the 10,000 observed tokens, and a developer linked it to a correction. The third turn changed the scope. Select each point to see its prompt and usage. Open **Preview the next prompt** to see how to bring the failed CSV check into the first request. The graph cannot establish how many tokens a different prompt would save.

## Improve a prompt before coding

Run `leanhop suggest` and type a request. For example, “Add CSV export for orders” gets a suggestion to test commas, quotes and empty fields. The original request stays intact.

For suggestions in chat, use one of the following.

```sh
codex mcp add leanhop -- leanhop mcp
claude mcp add --transport stdio leanhop -- leanhop mcp
leanhop connect cursor
```

The Cursor command prints JSON to merge into `.cursor/mcp.json`. Ask the agent to use LeanHop to improve a brief before editing. [Connect an editor](docs/CONNECT.md) covers automatic tips for Codex and Claude Code, optional project history and privacy.

## Try one of your own agent logs

```sh
leanhop analyze --agent codex --submitted --open run.jsonl
```

Use a saved JSONL stream for **one** invocation. Omit `--submitted` for an automated turn. Use `--json` for a machine-readable task, or pipe the log in on stdin. The analyzer works offline. It retains metadata such as thread IDs and excludes prompt and response content. Keep real reports private.

The [quick start](docs/QUICKSTART.md) covers supported formats, private history, Codex execution, acceptance checks, PR evidence and recommendations. Run `leanhop init` on your local LeanHop database after an upgrade to apply migrations.

## Use the Rust library

For analysis and reports, use the lightweight build. It has no database, networking or CLI dependencies.

```sh
cargo add leanhop --no-default-features --git https://github.com/isarwarfp/leanhop.git --tag v0.1.0
```

```rust
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run = leanhop::analyze("fix-42", "codex", true, io::stdin().lock())?;
    println!("Workflow tokens: {:?}", run.workflow_tokens);
    println!("Tool completions: {}", run.turn.tools);
    Ok(())
}
```

Missing usage is `None`. Omit `--no-default-features` for PostgreSQL, the model client and delivery integrations.

Use a current stable compiler. On Rust 1.85 with an older workspace, prefix the add command with `CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS=fallback` so [Cargo selects compatible versions](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html). New Rust 2024 workspaces use the version-aware resolver automatically.

For longer sessions use `parse_stream`, `reconstruct` and `dashboard`. Run `cargo doc --no-deps --open` in the LeanHop checkout for API documentation.

## Install from source

With Rust 1.85+ and Cargo, install the CLI directly from the release tag.

```sh
cargo install --locked --git https://github.com/isarwarfp/leanhop.git --tag v0.1.0 leanhop
```

The [release page](https://github.com/isarwarfp/leanhop/releases) lists downloadable builds and checksums. The Homebrew package comes from the maintainer's own tap. The Rust dependency uses the Git tag.

## What works in 0.1

| Component | Available now |
| --- | --- |
| [Rust library](src/lib.rs) and [CLI commands](src/cli/mod.rs) | Normalize JSON Lines, deduplicate events, reconstruct timelines and generate HTML and JSON. |
| [Personal history](src/store.rs) | PostgreSQL transactions, optional encrypted private content, replay and task deletion. |
| [Coding tools](src/adapters/providers.rs) | Wrapped Codex CLI execution and one-turn stream import for selected agent formats. No background monitoring. |
| [Checks and delivery](src/integrations.rs) | Developer-reported checks, optional Git checkpoints, explicit Jira Cloud reads and GitHub PR refresh via `gh`. |
| [Advice](src/advisor.rs) | Offline rules and an opt-in Chat Completions client. Review evidence, try a change and record feedback. |
| [Dashboard](ui/) | Filter tasks, inspect individual events, compare brief variants, see incomplete coverage and export CSV. |
| [Team pilot](src/team.rs) | Loopback invitations, token registration, summary sharing, category comparisons and revocation. |

## Know the limits

This is an early local release. Reports are snapshots. Only tasks you explicitly record or import appear. An import measures available counters and cannot recover unobserved work. The CLI writes a captured turn after the agent returns. A crash or database outage can lose that turn. Use a disposable repository to evaluate capture first.

Code can be compared when the baseline and merge are unambiguous. Text distance cannot tell you whether code is correct. Team comparisons are descriptive. No company-wide identity provider, hosted multi-tenant deployment, industry dataset or automatic model training is included.

Default reports omit private text but contain task IDs and metadata. Treat exports as sensitive. The [quick start](docs/QUICKSTART.md) explains opt-in data flow and existing limitations.

## Further reading

- [Current tests](tests/README.md), [release process](docs/RELEASE.md) and [roadmap](ROADMAP.md)
- [Measurement definitions](docs/MEASUREMENT.md), [event contract](contracts/EVENT_MODEL.md) and [research](docs/RESEARCH.md)
- [Advisor configuration](docs/RECOMMENDATIONS.md) and [integration notes](docs/INTEGRATIONS.md)
- [Product vision](PRODUCT_VISION.md), [target architecture](ARCHITECTURE.md), [storage design](docs/STORAGE.md) and [team design](docs/TEAMS.md)

## Contributing

Issues and pull requests are welcome. Use synthetic data for examples and bug reports. Keep private prompts, credentials, production reports and customer information out of public issues and commits.

For code changes, include a test and run the [local checks](tests/README.md). For new agent adapters, document the supported tool version, include a synthetic input fixture and show how the adapter handles missing counters.

## License

Copyright 2026 [Imran Sarwar](https://github.com/isarwarfp) and LeanHop contributors.

LeanHop is available under the [Apache License 2.0](LICENSE).
