# Choose what the agent may see

## Current task

Start with [a task file](../examples/suppliers.json). Use the same ID, repository and category as your history. Keep one task active per integration. Select another file when you change tasks.

- `goal` is the current outcome and `criteria` lists individual conditions. Both can appear in the model input.
- `topics` contains whole words or phrases. A coding request must mention a topic or task ID. Bare follow-ups such as “Fix the failing tests” are too ambiguous. Name the task and format explicitly.
- `checks` optionally maps recorded test names to **your approved instructions**. A test name alone never becomes an instruction.
- `started_at` optionally sets the evidence cutoff in RFC 3339 format. For a new task use its real start time. If omitted LeanHop uses the load time. An earlier recorded task start takes precedence.

Use `--task` with a file you reviewed. Keep private Jira discussions, credentials and customer records out of these files. LeanHop cannot verify a ticket, source file or recommendation for you.

## Reuse a previous solution

Keep one [memory file](../examples/memory.json) outside untrusted repositories. After a successful review, record the smallest useful lesson, for example which existing implementation to inspect. Include a local reference for yourself. The engine considers a note only when the repository and category match exactly and the current goal contains a topic from the note.

A note is a human assertion. The engine does not look up the reference or claim the lesson is correct. Only the reviewed lesson can reach the agent. Review it again if the implementation changes.

## Check a previous failure

From this checkout, try the same task first with and then without the history file.

```sh
printf '%s' 'Add a CSV export for suppliers.' |
  leanhop assist --task examples/suppliers.json --memory examples/memory.json \
    --history examples/orders.jsonl --format json
```

In the example, `comma_in_name` failed in event `e11` and passed in `e19`. Review `e33` approved the same PR and head as merge `e34`. The output gives you the supporting event IDs. The agent gets the corresponding check wording from the task file. An unrelated review request to filter orders stays out.

Only prior work with a matching repository and category is eligible. A missing approval, dismissal, different PR head, later regression, conflicting classification or late evidence disqualifies that precedent. The engine counts each supporting task once and favors checks seen on more tasks. These records establish a sequence of observations. They cannot establish why a test passed.

A current failure takes priority over other hints. A current passing result or a recorded decline suppresses the matching historical hint. The goal and criteria come before historical suggestions and project notes. A merged current task receives no additions.

### PostgreSQL

Use `--postgres` in place of `--history` with the local connection string in `LEANHOP_DATABASE_URL`. This interface reads the `leanhop_events` table from [indexed 0.2 recordings](TRACKING.md#optional-backends) or compatible 0.1 history. It opens a read-only transaction on a local socket or loopback host, selects the current task and up to 50 matching merged candidates, and reads only evidence event types. It never requests the encrypted `sealed` column. No key is required. The database connection must be available to the process running the integration.

The file reader accepts normalized JSON Lines with schema version 0.1 up to 64 MiB total and 4,000,000 bytes per line. The database path rejects more than 10,000 selected records. Narrow the export if needed. No history is updated or inferred from conversations.

## Inspect the decision

Use `--format json` locally. The `reason` field explains a silent response. `suggestions` identifies where each proposed addition came from. `bytes` measures the UTF-8 length of `proposed_context` including labels. If you approve a nonempty suggestion, prompt mode adds two newlines between the original text and the approved context. A budget between 0 and 1,024 bytes is supported. If the next item cannot fit, LeanHop stops before it.

## When LeanHop stays silent

- A question, slash command, explanation, review, unrelated request or existing LeanHop block.
- A restrictive instruction such as “only”, “without” or “do not edit”.
- Different or multiple recognized file formats or data stores, or conflicting import and export requests.
- A technology specified in the task but unconfirmed in the prompt. A direct reference such as “Implement PAY-1245” can identify the pinned task for local review.

The engine also checks each candidate. It omits notes, checks and criteria that introduce a recognized format or store outside the request. A word-overlap check suppresses instructions already present in the prompt. These are limited English heuristics. They cannot resolve every technology choice, business rule or change of intent.

Suppressed proposals have no review ID. For all other proposals, [explicit review](CONNECT.md) is required before delivery. The assistance commands do not persist prompts. The separate [recorder](TRACKING.md) can retain supplied prompts in full mode.
