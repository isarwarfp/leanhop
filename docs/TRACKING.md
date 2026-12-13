# Record, replay and learn

Use a **trusted, clean Git checkout** on macOS or Linux. Recording reads Git history and diffs. The optional `conclude --fetch` downloads missing public Git objects. The recorder never stages files, makes commits, changes branches, installs hooks or pushes. Keep your key, task, vault and reports outside the checkout. A separate vault is required for every task.

## First task

Check `leanhop --version` for 0.2.0. If needed, [install the CLI](../README.md#install-leanhop-020) or build with `cargo build --locked --release` and put the binary on your PATH. Start in the repository you want to measure. Choose an existing private parent directory and a new vault path. The example uses a temporary key for a disposable trial. Keep a real key in your secret manager. Losing it makes the vault unreadable.

```sh
umask 077
export LEANHOP_KEY="$(openssl rand -hex 32)"
V="$HOME/leanhop-example"
leanhop record --vault "$V" --task /absolute/path/to/task.json --privacy changes --agent "My editor" </dev/null
```

Use the [sample task](../examples/suppliers.json) as a template. It needs a unique task ID. Reuse the same key and vault on later invocations. Supply the key only to the LeanHop process in a production integration, never through an agent prompt. Do not initialize a new vault within a monitored checkout.

| Mode | Stored evidence |
| --- | --- |
| `metadata` (default) | Task ID, category, repo, revision IDs, time, counters, check names, change counts and client labels. No recoverable patches, prompts or replies. |
| `changes` | Adds encrypted patch chunks and line fingerprints. Committed code stays in Git. |
| `full` | Adds the task brief and submitted prompt and response content. Requires explicit consent, especially in shared environments. |

The recorder can read local diffs in any mode to compute counts. It cannot reliably identify secrets in source or messages. Avoid sensitive files and use a dedicated checkout. Labels, test names and IDs are metadata and can appear in reports, SQL or a selected model request.

## Bring your own coding agent

A trusted adapter starts each turn before edits, records intermediate boundaries and closes the turn when the agent stops. These are sample observations. Replace the counts with real deltas or omit them. Each line is a separate command to illustrate the boundary.

```sh
echo '{"event":"prompt","text":"Add a CSV export for suppliers."}' | leanhop record --vault "$V"
# Let the agent edit. Save a draft before a subsequent rewrite.
echo '{"event":"checkpoint"}' | leanhop record --vault "$V"
# The next observation also captures the current patch.
echo '{"event":"end","model":"actual-model-id","input":2400,"output":600,"response":"Added export."}' | leanhop record --vault "$V"
echo '{"event":"check","name":"comma_in_name","passed":false}' | leanhop record --vault "$V"
```

Repeat with `"classification":"correction"` or `"classification":"scope_change"` on the next prompt if known. Send a passing check only if it ran. Use `"failed":true` on a failed end, or `{"event":"gap"}` to mark missing evidence. Missing usage stays unknown. The default `inclusive_io` counts input including cache. If fresh input and cache are separate, use `"semantics":"disjoint_cache"` and supply both `cache_read` and `cache_write`.

For continuous capture, keep one `leanhop record --vault "$V" --watch-ms 1000` process open with JSON Lines on stdin. Each accepted line emits a JSON acknowledgement. Only one process can open a vault at once. Polling samples only active turns in changes or full mode. It misses edits reverted between samples and cannot establish authorship. Prefer explicit checkpoints from the agent. If interrupted, resume the same vault and finish the open turn. Do not mix the open stream with short-lived hooks.

## Conclude on a GitHub merge

Choose one ending per vault. Use `conclude` for GitHub or the local `accept` event below for offline work. Local acceptance closes the vault permanently.

1. Install and authenticate the GitHub CLI with read access to the PR and reviews. Record the task as above. Finish the last turn and close any continuous recorder so the watcher can open the vault.
2. On the final feature branch, check that the full local HEAD is the exact PR head. A commit-backed checkpoint must name that SHA. In changes or full mode the last workspace patch can also match its exact diff. Metadata-only recording requires the commit at the end of the last turn.
3. Run this from the feature branch. Replace the example repository and PR number. Keep the terminal open while waiting.

```sh
leanhop conclude --vault "$V" --repo OWNER/REPO --pr 42 \
  --head "$(git rev-parse HEAD)" --watch --fetch
leanhop report --vault "$V" --show-conclusion -o "$HOME/case-42.html"
```

The foreground watcher queries [GitHub's pull request API](https://docs.github.com/en/rest/pulls/pulls) through `gh api` every 60 seconds. Omit `--watch` for a single check. There is no daemon or webhook installation. The equivalent [GitHub event](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request) is `pull_request.closed` with `pull_request.merged == true`.

| Evidence | Decision |
| --- | --- |
| Open, including approved | Wait. A preview merge SHA can change. |
| Closed without merging | Return without closing the vault or invoking a model. |
| Different head, missing history or API error | Stop. Check the revision and retry explicitly. |
| Closed, merged, timestamp and merge SHA verified | Compare with the landed revision. Record the merge and generate a conclusion. |
| Same completed merge again | Return the stored proposal. No automatic repeat model charge. |

The result may differ from the head on squash and rebase. Git must contain the head and the landed revision, both descending from the recorded base. Optional `--fetch` downloads a missing public GitHub result into the trusted checkout's object database. It leaves branches and working files alone. For private repositories, fetch through your normal authenticated workflow first. Keep a reachable branch or tag for later replay. When another commit changes the head, capture the new work before restarting with its SHA.

LeanHop stores review metadata from up to 1,999 reviews. An approval means a non-dismissed APPROVED review on the same PR and final head, submitted by merge time. This does not certify every branch protection rule. Raw review text stays out of the vault.

### Configure the analysis model

Without a model LeanHop saves deterministic recommendations. To request a single analysis when the merge is first verified, add the following options **to the first conclude invocation**. Start [Ollama](https://docs.ollama.com/api/openai-compatibility) locally and choose a model available in `ollama list`. This example uses a Qwen model. Substitute a smaller installed model if resources are limited.

```sh
# Start the server separately if it is not already running.
ollama serve
# In another terminal, with the original vault key available
leanhop conclude --vault "$V" --repo OWNER/REPO --pr 42 \
  --head "$(git rev-parse HEAD)" --watch --fetch --model qwen3.5:35b
```

Add `--with-text` only with a full vault and an approved loopback endpoint. This allows bounded excerpts of the task, prompts, replies and recent diffs. Otherwise the model gets measured turn data, check and model labels, summary statistics and a proposed plan. Add `--postgres` to index the result locally.

The model runs as a reviewer with no tools. It proposes a case summary, prompt wording, requirements to clarify, an efficiency experiment, reusable steps and supporting turns. A schema check rejects invalid outputs and references. You still need to check the advice for accuracy. The report measures observed work independently. An interrupted or invalid model call never rolls back the merge. Use `leanhop optimize --vault "$V" --model qwen3.5:35b` to retry deliberately. Include `--postgres` when refreshing a database copy.

## Local acceptance

After you review and commit the finished work through your normal workflow, identify the accepted revision explicitly. The recorder saves this as local acceptance. PR approval and merge still require their own evidence.

```sh
printf '{"event":"accept","commit":"%s"}\n' "$(git rev-parse HEAD)" | leanhop record --vault "$V"
leanhop inspect --vault "$V"
leanhop report --vault "$V" -o "$HOME/leanhop-journey.html"
```

## Reuse checkpoints another tool already saved

If you have only Git commits, initialize with `--base` and send `{"event":"revision","commit":"FULL_LOCAL_SHA"}` for each historical checkpoint. This records a coverage gap, keeps developer hops, usage and time unknown and makes no claim about the original prompt.

For earlier work, add `--base FULL_START_SHA` when initializing a clean checkout. Use a starting ancestor of HEAD. Send the original prompt records in order and supply a full existing local commit SHA on every checkpoint and end. Historical time is unknown. A tool-specific ID alone cannot reconstruct a patch.

```json
{"event":"end","commit":"FULL_LOCAL_SHA","external_ref":"tool-checkpoint-42"}
```

This reuses Git objects without modifying history. A tool such as [Entire](https://github.com/entireio/cli/blob/main/docs/architecture/sessions-and-checkpoints.md) can provide references through a bridge. LeanHop does not parse arbitrary provider transcript stores or fetch missing Git objects. Keep the referenced commits reachable in the original repository. Uncommitted text changes use encrypted, compressed, per-file chunks relative to the starting revision. Unchanged chunks are reused within the vault.

## Optional Claude Code bridge

Initialize a vault with `--agent "Claude Code"`. In the trusted [Claude Code hook configuration](https://code.claude.com/docs/en/hooks), use the same command for UserPromptSubmit, PostToolUse on relevant editing tools, Stop and StopFailure. Keep the recorder and key loader outside the project. Have your wrapper supply the key privately to this command.

```sh
/absolute/path/to/leanhop record --vault /absolute/path/to/vault --claude-hook
```

The bridge expects the checkout root as cwd and binds the first session ID. It ignores transcript paths, never sends agent instructions, and returns an empty JSON object even on recording errors. It reads the prompt and optional final message only from the hook payload. It cannot recover token counts or a model ID from those lifecycle messages. Use a separate measured JSONL adapter if you need usage. No configuration is installed automatically. Other clients can use the JSONL interface. MCP remains the read-only advice interface.

## Inspect the path

`leanhop inspect --vault "$V" --event 4` writes exactly one retained artifact to stdout. Use an index listed as available. An early patch can survive later overwrites. Inspect sensitive content in a trusted viewer. Never execute it. A committed diff is re-read from Git and checked against its original keyed fingerprint. Missing commits, corrupt objects and wrong keys fail closed.

The report shows code distance from each final turn checkpoint to the accepted patch. It compares multisets of keyed file names and changed lines. Zero means equal measured changes. Formatting and scope changes can increase the distance. This metric cannot determine semantic correctness. Click a bar to see its turn. For full vaults only, `--show-prompts` on report includes private prompt text and any saved proposal in a readable file. Keep this file local. Repeat `--vault` with distinct tasks using the same key and a [pair manifest](REPORTING.md) to compare original and assisted work.

## Learn after acceptance

Acceptance creates a rules-based proposal. For a model review, preview the evidence first. The default URL for an explicit model request is `http://127.0.0.1:11434/v1/chat/completions`. Use a Chat Completions endpoint supporting JSON output. Set `LEANHOP_MODEL_URL` and optionally `LEANHOP_MODEL_KEY` for another provider. Use only a trusted endpoint. A hosted HTTPS endpoint receives summary evidence, including check names and the candidate plan. No model is called by default.

```sh
leanhop inspect --vault "$V" --evidence
leanhop optimize --vault "$V" --model YOUR_MODEL
```

To run this automatically after acceptance, give the accepting record process `--model YOUR_MODEL`. It performs the analysis after saving the acceptance. Use a separate worker when the editor must return immediately. The model receives turn costs, check outcomes, patch distances and the initial plan. Only full-mode loopback requests support `--with-text`, which adds up to 500 characters per task, prompt or reply and up to 1,200 characters from each of three recent patches. Preview with `inspect --evidence --with-text`. The 48,000-byte evidence limit is independent of model token limits. The optimizer records reported input and output tokens. An unknown charge stops a complete savings claim.

Proposals remain unvalidated. Inspect the cited turns. For a full vault, export one step with `leanhop inspect --vault "$V" --lesson 1` to a private, newly created file. Review or edit it before using it as [project memory](CONTEXT.md). The agent still needs [exact approval](CONNECT.md). Compare quality and actual usage before calling a strategy better.

## Optional backends

- `leanhop optimize --vault "$V" --postgres` indexes a completed run using a local `LEANHOP_DATABASE_URL`. It creates `leanhop_events`, `leanhop_plans` and `leanhop_conclusions` if absent. The transaction writes metadata and object references only. The proposal stays encrypted in the vault. Repeating the sync checks existing rows and rejects conflicts. Supplying `--postgres` on the accepting record process also indexes the result. Reporting and assistance queries remain read-only.
- `leanhop archive --vault "$V" --to s3://BUCKET/PREFIX` uploads the encrypted object directory and sealed index to a session-specific prefix. It uses AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, optional AWS_SESSION_TOKEN and AWS_REGION (default us-east-1). For MinIO add `--endpoint https://YOUR-HOST` or a local IPv4 loopback endpoint. This is an explicit backup operation. It uploads all encrypted objects on each invocation. Keep keys separate. To restore, download that session prefix to a private folder preserving index.lh and objects/. Committed patches still need the original repository path and Git objects. There is no automatic cloud sync.

## Boundaries

One repository and editing session per vault. The recorder bounds observations and combined diffs at 32 MiB each and limits a task to 10,000 events. Huge inputs fail rather than being silently truncated. More than 50,000 changed lines can be replayed without a distance score. Unsupported binary data, some secret-like paths and special files can suppress whole checkpoints. The Rust function count is an approximate Tree-sitter count on added fragments, not a complete semantic diff. A vault stores its checkout path. Keep Git and the encrypted vault available together. The collector does not provide user isolation for a shared service.
