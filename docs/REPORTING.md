# Did a prompt use fewer tokens?

Run `leanhop report --demo -o demo.html` and open the file. Choose **Compare**. The built-in tasks, failed checks and token counts are fictional. Use a new filename on each run.

## From the recorder

Use [recording and replay](TRACKING.md) to create a vault. Open the **Trajectory** tab to see each turn’s measured distance from the locally accepted or merged revision. Select a row to compare observed usage, checkpoints and test evidence. Local acceptance and a verified PR merge are different outcomes.

```sh
leanhop report --vault /private/path/task-a -o task.html
leanhop report --vault /private/path/task-a --vault /private/path/task-b --pairs pairs.json -o paired.html
```

## With existing data

```sh
leanhop report --input examples/orders.jsonl -o orders.html
leanhop report --postgres --task orders -o db-orders.html
```

The first command reads a normalized LeanHop event export (schema 0.1). The second uses the local read-only database connection described in [Context](CONTEXT.md). The report works without an AI account. It never writes to the database or sends prompts to a model.

- **Overview and Trajectory** show where tokens went. A large turn can include growing context or cache reads. Its size alone cannot establish waste.
- **Usage** breaks down measured tokens by agent, model and category. A dash indicates missing information. An asterisk marks partial task usage.
- **Compare** groups existing brief variants descriptively. Without two explicitly matched attempts, token reduction is unavailable.
- **Tasks and Insights** let you inspect recorded checks, corrections, reviews and supporting events.

## Compare two prompts on the same work

1. Start two independent attempts from the same clean revision. Keep the issue, tool permissions, agent, model version, context budget, test suite and stop rule fixed. Randomize which attempt runs first. Give each run a distinct LeanHop task ID. Use the original prompt in one arm and use the reviewed LeanHop suggestion in the other.
2. Collect normalized events from your integration, including usage, retries, model observations and final results for all checks. Include every separate model call for advice as an `advisor.used` event. Record interruptions or missing usage as `capture.gap`. A prompt preview or an MCP response has no provider token counts. The recorder accepts supplied counters. Arrange both runs separately and record any missing data.
3. Put both runs in the same event export. Create a JSON list naming the matching runs and what changed. Do not put prompt text in labels.

```json
[
  {
    "prompt_type": "Edge case examples",
    "baseline": "suppliers-original",
    "assisted": "suppliers-guided"
  }
]
```

Try the complete [fictional events](../examples/trials.jsonl) and [pair list](../examples/pairs.json).

```sh
leanhop report --input examples/trials.jsonl --pairs examples/pairs.json -o trials.html
leanhop report --input examples/trials.jsonl --pairs examples/pairs.json --json -o trials.json
```

Use `--postgres` in place of `--input FILE` for local database runs. In JSON, the assisted row carries the `comparison` object. CSV export includes the pair, signed change, check outcomes and exclusion reason. HTML filters keep pairs only when both runs are visible.

## Read the result

Check the pass counts first. A lower pass rate is a reason to investigate even when fewer tokens were used. Compare counts only where both runs have completed turns, matching repository, clean starting revision, category, known agent and observed model, identical named checks passing after the final turn, and complete recorded workflow usage. A reused or unknown task ID invalidates the pair list. The operator is responsible for matching the actual task, tool and model versions and confirming which suggestion was used. Event metadata cannot establish those facts alone.

Workflow tokens include measured input, output and reported advisor calls. Input counts cache reads and writes once under the provider's recorded semantics. A turn delta takes precedence over request deltas. A missing counter or capture gap disqualifies a pair. Absent advisor events assume there were no separate calls. The percentage uses pooled totals across eligible pairs.

```text
reduction = original tokens − assisted tokens
percent   = 100 × reduction / original tokens
```

A negative result means the assisted run used more tokens. A zero baseline has no defined percentage. The demo's three eligible pairs used 24,000 and 20,500 tokens respectively. The 14.6% difference excludes a fourth pair whose assisted run failed. These numbers demonstrate the calculation. They cannot establish effectiveness or monetary savings. Cache prices, model rates and subscriptions vary.

## Privacy and limits

Keep reports private. They include task and repository identifiers, test names and event metadata. The CLI excludes prompt text by default and omits changed-line fingerprints. Reports can include opaque object identifiers. A full vault export with --show-prompts contains sensitive plaintext. The synthetic demo includes fictional text. A PostgreSQL read uses the public event record column and a 10,000-record limit. Use a smaller export for longer histories. The CLI accepts JSONL files up to 64 MiB with a 4,000,000-byte line limit and at most 10,000 selected records. Use --task to narrow the selection. The dashboard is self-contained and holds its selected timeline in memory.

## Case conclusion

Completed tasks include a separate **Case conclusion** table. Use **Compare all turns** to find the measured tokens and seconds on corrections and compare them with scope changes. Distance is one minus the multiset Jaccard similarity between two patches from the same base. Unmatched lines count additions and deletions in the earlier patch absent from the delivery. Work merged elsewhere since the base and formatting changes can affect this metric. Neither measure establishes wasted effort, authorship or semantic drift.

The JSON field `conclusion` is null until delivery. It includes coverage, correction totals and elapsed time through acceptance or merge. Active time counts the union of measured turn intervals. Unknown counters stay null. Reported analysis tokens include retries. The table shows observed effort. Actual savings require comparable successful runs. The optional model proposal is separate. Use `report --vault DIR --show-conclusion` to include sensitive proposed wording without exporting the prompt log. Inspect before sharing.

After syncing a completed vault with `--postgres`, query the separate table with the following SQL. The summary and suggestions are encrypted in the vault. The database holds their object reference and measured statistics.

```sql
SELECT task, outcome, commit_sha, stats->>'workflow_tokens' AS tokens,
       stats->>'active_seconds' AS active_seconds,
       stats->>'correction_tokens' AS correction_tokens,
       stats->'patch'->>'last_distance' AS final_distance
FROM leanhop_conclusions ORDER BY recorded_at DESC;
```
