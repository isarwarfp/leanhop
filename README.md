# LeanHop

**Learn from the work it took to get code accepted.**

You keep working in your coding tool. LeanHop can record the changes between prompts, recover drafts that never reached Git and show how each attempt differed from the accepted patch. Review a proposed shorter path for the next similar task, then measure whether it helped.

```text
Developer ──▶ Coding agent ──▶ Edits and checks ──▶ Accepted revision
                     ▲               │                       │
                     │          Opt-in recorder              │
              Reviewed lesson        ▼                       ▼
                     └──────── Proposed strategy ◀── Task trajectory
```

[Record your first task](docs/TRACKING.md) with a local encrypted vault. Git commits can be reused by reference. Intermediate edits can be captured via JSON Lines, periodic sampling or an optional Claude Code hook. Model analysis, database writes and S3 archival are separate opt-ins. Tokens remain unknown unless an integration supplies measured usage.

## When the pull request merges

Run [the merge watcher](docs/TRACKING.md#conclude-on-a-github-merge) on the final PR branch after recording the last turn. The watcher checks GitHub once a minute while the command is running. It waits through approval, stops on a changed head and concludes only on a verified merge. Use this instead of sending a local `accept` event.

```sh
leanhop conclude --vault "$V" --repo OWNER/REPO --pr 42 --head "$(git rev-parse HEAD)" --watch
leanhop report --vault "$V" --show-conclusion -o case.html
```

The merged commit must be available locally. Add `--fetch` for a public GitHub repository. To request an AI review, add `--model MODEL_ID` to the first `conclude` command with a running local model server. The **Case conclusion** table separates coding tokens, analysis overhead, time, corrections and differences from the merged patch. The proposed next steps stay private until you choose to use them.

## Help with the next task

[Connect through MCP](docs/CONNECT.md) to let your agent call `get_task_context`. LeanHop prepares the selected sources in the background. It cannot see live typing, change your request or decide when the agent calls the tool.

**Sharing is off by default.** You can preview a suggestion locally with `leanhop assist`. The MCP server returns it only for the exact request and context you approved at startup. If you switch from CSV to JSON, the CSV advice stays out.

## See whether your prompts used fewer tokens

After a task, use the [offline dashboard](docs/REPORTING.md) to review usage per turn, corrections, checks and delivery. In **Compare**, you can see which prompt types used fewer or more tokens on matched runs. Open a fictional example with these commands.

```sh
cargo run --locked -- report --demo -o demo.html
open demo.html
```

The example shows one assisted run that failed its checks. The dashboard flags it and excludes that pair from the token calculation. The percentage is a demonstration. For your own measurements, provide LeanHop event logs or existing local PostgreSQL history and a list of matched runs. Calling the MCP tool alone does not collect usage.

## See exactly what the agent would receive

Build the CLI from this checkout with Rust 1.85 or newer. The published 0.1 CLI uses different commands.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
leanhop assist --demo
```

The example request is **“Add a CSV export for suppliers.”** LeanHop finds three details.

| What it adds | Where it came from |
| --- | --- |
| Preserve leading zeros in supplier IDs. | A requirement in the [current task](examples/suppliers.json). |
| Check that a name containing a comma stays in one field. | A test failed, passed on a later attempt and the change was approved and merged in the [sample history](examples/orders.jsonl). |
| Look for the existing CSV writer. | A [reviewed project note](examples/memory.json). |

The example is fictional. To try the decision yourself, run this command in a terminal.

```sh
leanhop assist --demo --confirm
```

Type `Add a CSV export for suppliers.` and review the exact proposed text. Press Enter to decline or type `y` to include it. LeanHop prints the result locally.

Now try a conflicting request.

```sh
printf '%s' 'Export suppliers as JSON only.' |
  leanhop assist --demo --format prompt
```

The output is exactly `Export suppliers as JSON only.` No CSV instructions are added. Omit `--format prompt` to see why LeanHop stayed silent.

## Use it for your own task

Save a brief as `task.json` in a trusted location. Use a short description and checks you are comfortable sharing with the coding agent.

```json
{
  "id": "PAY-1245",
  "repo": "payments",
  "category": "refund",
  "goal": "Support partial refunds.",
  "topics": ["refund", "refunds"],
  "criteria": [
    "Keep cumulative refunds within the original payment amount.",
    "Verify that retrying the same request cannot refund twice."
  ]
}
```

```sh
printf '%s' 'Implement PAY-1245' | leanhop assist --task task.json
```

That is enough for the first task. For later tasks, keep short, reviewed practices in a reusable `--memory` file. Use `--history` for LeanHop 0.1 event logs or `--postgres` to read an existing local event table. [How to supply project history](docs/CONTEXT.md)

## Review before connecting an agent

Start with the local preview. The [integration guide](docs/CONNECT.md) shows how to approve a specific request, test the hook and simulate an MCP client without making a model call.

Without matching approval, `--format prompt` returns the original text, `--format context` writes zero bytes and the hook and MCP tool return no added context. A changed request or proposal needs a fresh review. Local JSON previews contain evidence and proposals. Keep them out of agent input.

## What to expect

- The CLI supplies at most three additions within a 512-byte default budget. Use `--max-bytes` to change it. Bytes measure text size, not model tokens.
- Matching uses English action words, task IDs and whole topics. It can miss conflicts and paraphrases. Review the text even when the rules find no conflict. It cannot see what an agent already knows outside the supplied input.
- The read-only MCP tool cannot record your conversation. The separate recorder saves supplied text only in full mode. The receiving agent can see any context you pass along.
- Reducing follow-up requests is the goal. Compare completed work with the same acceptance tests before drawing conclusions about cost.

## Development

The Rust library exposes `Assistant::assist`. [The library example](src/lib.rs) uses the same engine as the CLI. Run `cargo test --locked` or [verify all build modes](tests/README.md).

The review-first CLI replaces the old CLI and Rust API. Offline reporting remains available. Use `record` for new runs. The former team and hosted advisor commands remain removed. No system service is installed. PostgreSQL indexing creates tables only on explicit request.

[Apache License 2.0](LICENSE) · [Imran Sarwar](https://github.com/isarwarfp) and LeanHop contributors
