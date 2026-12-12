# LeanHop

**Fewer tokens. Fewer hops. Better code.**

LeanHop is a Rust library and CLI for understanding how an AI-assisted task reached delivery. Record the brief, collect agent turns and token counts, link tests and reviews, then use earlier tasks to suggest a better starting point.

[Try the dashboard](#try-it-without-credentials) · [Run a real task](docs/QUICKSTART.md) · [Review the ten development cycles](docs/REVIEWS.md)

![LeanHop dashboard showing usage and delivery on synthetic tasks](docs/dashboard.png)

## Try it without credentials

Download [the demo HTML](https://github.com/isarwarfp/leanhop/raw/refs/heads/main/examples/leanhop-dashboard.html) and open the saved file in a browser. It contains 32 fictional tasks and works offline. Select **Tasks**, search for **orders** and open the row. The second turn used 6,000 of 10,000 recorded tokens. The third turn addressed a new requirement. The report separates these two types of follow-up.

Build with Rust 1.85+ and Cargo. The following commands run without a database or model. The first build may download dependencies.

```sh
git clone https://github.com/isarwarfp/leanhop.git
cd leanhop
cargo build --locked
cargo test --locked
cargo run --locked -- report --demo -o /tmp/leanhop-demo.html
cargo run --locked -- report --input examples/orders.jsonl --json -o /tmp/leanhop-orders.json
```

Open the HTML file locally. Choose a new output path on each run. LeanHop refuses to overwrite an existing report.

## What works in 0.1

| Component | Available now |
| --- | --- |
| [Rust library](src/lib.rs) and [CLI](src/main.rs) | Normalize JSON Lines, deduplicate events, reconstruct timelines and generate HTML and JSON. |
| [Personal history](src/store.rs) | PostgreSQL transactions, optional encrypted private content, replay and task deletion. |
| [Coding tools](src/adapters.rs) | Wrapped Codex CLI execution and one-turn stream import for selected agent formats. No background monitoring. |
| [Checks and delivery](src/integrations.rs) | Developer-reported checks, optional Git checkpoints, explicit Jira Cloud reads and GitHub PR refresh via `gh`. |
| [Advice](src/advisor.rs) | Offline rules and an opt-in Chat Completions client. Review evidence, try a change and record feedback. |
| [Dashboard](ui/) | Filter tasks, inspect individual events, compare brief variants, see incomplete coverage and export CSV. |
| [Team pilot](src/team.rs) | Loopback invitations, token registration, summary sharing, category comparisons and revocation. |

## Know the limits

This is an early local release. Reports are snapshots. Only tasks you explicitly record or import appear. An import measures available counters and cannot recover unobserved work. The CLI writes a captured turn after the agent returns. A crash or database outage can lose that turn. Use a disposable repository to evaluate capture first.

Code can be compared when the baseline and merge are unambiguous. Text distance cannot tell you whether code is correct. Team comparisons are descriptive. No company-wide identity provider, hosted multi-tenant deployment, industry dataset or automatic model training is included.

Default reports omit private text but contain task IDs and metadata. Treat exports as sensitive. The [quick start](docs/QUICKSTART.md) explains opt-in data flow and existing limitations.

## Further reading

- [Current tests](tests/README.md) and [roadmap](ROADMAP.md)
- [Measurement definitions](docs/MEASUREMENT.md), [event contract](contracts/EVENT_MODEL.md) and [research](docs/RESEARCH.md)
- [Advisor configuration](docs/RECOMMENDATIONS.md) and [integration notes](docs/INTEGRATIONS.md)
- [Product vision](PRODUCT_VISION.md), [target architecture](ARCHITECTURE.md), [storage design](docs/STORAGE.md) and [team design](docs/TEAMS.md)

## Contributing

Issues and pull requests are welcome. Use synthetic data for examples and bug reports. Keep private prompts, credentials, production reports and customer information out of public issues and commits.

For code changes, include a test and run the [local checks](tests/README.md). For new agent adapters, document the supported tool version, include a synthetic input fixture and show how the adapter handles missing counters.

## License

Copyright 2026 [Imran Sarwar](https://github.com/isarwarfp) and LeanHop contributors.

LeanHop is available under the [Apache License 2.0](LICENSE).
