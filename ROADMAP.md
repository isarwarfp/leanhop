# LeanHop roadmap

## 0.1 · Local pilot

The [quick start](docs/QUICKSTART.md) documents current functionality. See [review results](docs/REVIEWS.md) and [implementation tests](tests/README.md).

1. **Capture** — Rust library and CLI, PostgreSQL, optional private content, Codex execution and scoped stream imports.
2. **Reconstruct** — task and turn replay, Git fingerprints, acceptance checks, review history, usage and an offline dashboard.
3. **Learn** — matched historical suggestions, an optional model client, feedback and a local summary-sharing pilot.

## Current limits

| Capability | What the local pilot supports | What remains open |
| --- | --- | --- |
| Capture | Wrapped Codex CLI execution and selected single-invocation logs for six tools. | Continuous editor sessions, durable recovery and full live coverage across tool versions. |
| Delivery | Check results, Git fingerprints and explicit GitHub review and merge refresh. | Meaning-level requirement drift, review discussion and general squash or rebase support. |
| Recommendations | Rules, comparable past tasks, an optional configured model, and recorded feedback. | Learning from accepted changes and evidence that suggestions improve quality or reduce tokens and hops. A costly turn can be necessary. |
| Editor workflow | Optional hooks and a read-only MCP tool that offers a candidate prompt. | Native installation and validation in each editor. The developer controls whether to use the candidate. |
| Teams | Local invitations and opt-in category aggregates for at least three members. | Remote enrollment, cross-device history, representative industry benchmarks and consent controls. |
| Distribution | [GitHub releases](https://github.com/isarwarfp/leanhop/releases), a [Homebrew tap](https://github.com/isarwarfp/homebrew-tap) and a Git dependency for Rust. | Publication on crates.io and hosted execution are separate decisions. |

[Public project validation](docs/VALIDATION.md) covers archived model requests and an actual historical GitHub merge. The impact of changing the initial prompt still requires paired trials.

## Next release gates

- Validate sanitized sessions on pinned Codex, Claude Code, Qwen Code, Cursor, Gemini CLI and Copilot versions. Test live Jira and GitHub authorization, edits and restricted fields. Do not claim universal coverage.
- Add incremental capture, encrypted outage recovery, key rotation, retention controls, backup and restore tests. The current CLI buffers each agent invocation until exit.
- Improve checks for criterion preservation and measure suggestion quality in repeated, isolated trials. Expose measured uncertainty and handle additional token accounting schemes.
- Extend delivery comparisons to verified squash and rebase ranges. Add review comment ingestion only with a separate content policy.
- Before a networked team deployment, implement identity federation, scoped roles, isolated tenants, audit trails, deletion and stronger disclosure controls. No industry benchmarks until consent and representativeness have been evaluated.

LeanHop is available on [GitHub](https://github.com/isarwarfp/leanhop) under the [Apache License 2.0](LICENSE). A crates.io release is a separate future decision.
