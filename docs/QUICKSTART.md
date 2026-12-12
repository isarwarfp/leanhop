# Using LeanHop locally

For a first look, run `leanhop demo`. For a saved single turn, run `leanhop analyze --agent codex --submitted --open run.jsonl`. Both commands work offline with no PostgreSQL setup. Choose an agent from the table below. Use the agent's JSONL event output. The standalone report has no original run time. To avoid opening a browser, use `-o my-report.html` instead of `--open`.

### A better second prompt

Record why you are following up as you go. For a corrective Codex turn, pipe the next prompt into `leanhop run work-42 --reason correction`. For a changed target use `--reason scope-change`. These labels are your assessment. Use either an explicit prompt label or a separate note for the same intervention to avoid counting it twice. The Trajectory tab separates each case, highlights the largest measured turn and offers a prompt to copy and edit. No prompt is sent automatically.

## 1. Set up a private database

Use an existing local PostgreSQL server with a dedicated personal database. PostgreSQL 16 was used for development. On macOS or Linux, start from an installed CLI or build it from the checkout. Skip database creation if your administrator already provided one. LeanHop accepts local sockets and loopback database hosts only.

```sh
# Only when building from the checkout
# cargo build --locked
# export PATH="$PWD/target/debug:$PATH"
createdb leanhop
export LEANHOP_DATABASE_URL="host=/tmp dbname=leanhop user=$(whoami)"
leanhop init
leanhop --help
```

Use the socket directory of your PostgreSQL installation. For a server listening on loopback, use `host=127.0.0.1 port=5432` and your local credentials. The connection is local and unencrypted. Keep credentials outside the checkout. The migrations create LeanHop tables without dropping existing data.

## 2. Try a recorded task

```sh
leanhop import examples/orders.jsonl
leanhop import examples/orders.jsonl
leanhop start suppliers --repo r1 --category data_export --brief B
leanhop advise suppliers
leanhop report -o /tmp/leanhop-history.html
```

The first import stores 35 events. The second stores zero. This uses synthetic history in your database, so use a separate test database. Advice considers completed or failed tasks in the same repository and category, with evidence available before task start. The earlier order example suggests moving the comma-in-name check into the opening brief. Avoid claiming predicted savings from a single task.

## 3. Capture a real coding session

Switch to the Git checkout where the agent should work. Pick opaque IDs and labels. Metadata mode omits the prompt and response content from storage. This command **runs Codex** with its existing permissions and may change files and consume model credits. LeanHop passes the prompt through stdin and relays the agent's raw JSONL to your terminal. Terminal logs may contain sensitive text.

```sh
leanhop start work-42 --repo storefront --category bug_fix --brief A
printf '%s\n' 'Reproduce the CSV quoting bug and add a regression test.' | leanhop run work-42
leanhop check work-42 csv_round_trip fail
leanhop note work-42 correction
printf '%s\n' 'Use the existing CSV writer and test a name with a comma.' | leanhop run work-42
leanhop check work-42 csv_round_trip pass
leanhop report --task work-42 -o /tmp/work-42.html
```

Only record checks you actually ran. The two example runs use separate Codex threads. To continue the same thread, add `--resume THREAD_UUID` to the second run using the thread ID emitted by Codex. Use `--model MODEL` to request a model. A request is not evidence of which model served the turn.

An optional `--evidence EVENT_ID` on a correction links the failed check from the timeline. Use `note work-42 scope_change` when the requirement changes. Track a practice with `feedback work-42 csv-example applied`. The ID is your own stable label. Decisions also accept `accepted` and `declined`.

### Other coding clients

```sh
leanhop capture work-42 --agent qwen --submitted --capture-id turn-01 < one-turn.jsonl
```

Supply one line-delimited JSON object per event and **one invocation per import**. Use `--submitted` only for a developer-initiated turn and `--session ID` to bind a known session. Reuse a stable `--capture-id` only for retries of the same invocation within that task. An identical normalized replay stores zero new events. Changed normalized observations conflict. Raw text, ingestion time and checkout state are excluded from the comparison. Omit the ID only when each run should count as a new invocation. Add `--reason correction` or `--reason scope-change` to label a submitted turn. Use normalized `import` for multi-turn replay. Imports use receipt time and leave turn duration unknown. No hooks are installed.

| Agent value | Accepted input subset |
| --- | --- |
| `codex` | `exec --json` thread, item and turn events. |
| `claude`, `qwen` | Assistant and terminal result records. Claude totals require disjoint cache counters. Tool hooks are also recognized. |
| `cursor` | One turn of collected JSON hook records with `hook_event_name`, such as afterFileEdit, postToolUse and stop. No inferred usage. |
| `gemini` | Tool results and a terminal result with input and output in stats. |
| `copilot` | Prepared hook records with `hook_event_name` for tool completion and session end. |

Adapters are partial. Validate against your installed version before interpreting metrics. Use [normalized events](../contracts/EVENT_MODEL.md) when your client differs. Additive unknown payload fields are discarded, unsupported event types reject the import, and ambiguous usage stays unallocated.

## 4. Private history and code comparison

Generate a key once with `leanhop keygen` and save it in your credential manager. Supply the same 64-character hex value as `LEANHOP_KEY` for private history and comparisons. A lost key cannot decrypt existing history. Do not commit the key or put it in a shared environment.

```sh
printf '%s\n' 'Export supplier names and preserve IDs.' | leanhop start OPS-71 --repo storefront --category data_export --brief B --private --compare
leanhop jira OPS-71 example.atlassian.net OPS-71
leanhop pr OPS-71 owner/repository 42
leanhop report --task OPS-71 --private -o /tmp/ops-private.html
```

These commands illustrate separate steps. Replace the site and repository with your own, then run the agent and tests between the ticket and PR commands. Jira Cloud requires `LEANHOP_JIRA_EMAIL` and `LEANHOP_JIRA_TOKEN` for [API token authentication](https://developer.atlassian.com/cloud/jira/platform/basic-auth-for-rest-apis/). Select an optional criteria field with `--field customfield_12345`. Import reads summary, description and the selected field. It appends a protected revision when the text changes. Inspect the result yourself. Jira content is never automatically passed to the agent.

GitHub requires authenticated `gh` read access. Refresh explicitly. The current connector records PR state, review state and commit identities. It omits comment text. For an eligible regular two-parent merge, have the Git objects locally available. Squash, rebase, missing objects and differing bases do not produce a delivered distance. Untracked files make a checkpoint incomplete. Comparisons use keyed hashes of nonblank changed lines, relative paths and change signs. They describe the workspace including concurrent edits.

Private tasks read text on stdin for start and note. Wrapped Codex prompts and visible final messages can also be retained. Text is encrypted using XChaCha20-Poly1305. Metadata stays readable. There is no comprehensive secret detector. Supply only text you are permitted to retain. A private export contains decrypted text. A task's metadata and global labels may also be identifying.

Use `leanhop forget TASK --confirm TASK` to delete local history and reserve that ID against replay. Exports, backups, logs and team contributions are separate. Before using long-lived data, arrange and test your own PostgreSQL backups and key recovery.

## 5. Optional AI recommendations

Copy [the example](../examples/leanhop.example.json) to a trusted file outside the repository. Set `recommendations.profile` to `local_qwen` for a separately running local Ollama server with the configured model. First preview, then explicitly send the approved goal.

```sh
leanhop advise OPS-71 --config "$HOME/leanhop.json" < reviewed-goal.txt
leanhop advise OPS-71 --config "$HOME/leanhop.json" --send < reviewed-goal.txt
```

The second command recomputes the context. Review task labels and check names before sending. The model sees the supplied goal and summarized evidence. It receives no direct database, shell or Git access. For `company`, replace the placeholder URL and deployment, supply `LEANHOP_ADVISOR_KEY` and pass `--allow-host HOST`. See [limitations and evaluation](RECOMMENDATIONS.md).

## 6. Team pilot

Run the host using a dedicated local database. Use separate personal databases for contributors. Only the operator should have credentials for the host database. This is a trusted local pilot without production single sign-on, public network access or per-user database permissions.

1. The host runs `leanhop init`, creates an invitation with `leanhop invite TEAM MEMBER` and runs `leanhop team-server` on loopback port 7685.
2. The member supplies the secret invitation as `LEANHOP_TEAM_TOKEN` and runs `leanhop register`. Replace the environment value with the returned member token. Do not paste either token into logs.
3. Preview `leanhop share TASK WORK_ALIAS`. Repeat with `--send` to submit the displayed summary. Use a shared opaque work alias to avoid counting the same delivery twice. Only its first contributor can update it.
4. Use `leanhop team-stats` or `leanhop report --team -o /tmp/team.html`. The **Compare** tab includes pooled categories with at least three members. This threshold alone does not ensure anonymity.
5. The host can run `leanhop revoke TEAM MEMBER` to remove access and the member's shared rows. Existing exports remain outside that process.

For a different loopback port use `team-server --port PORT` and set `LEANHOP_TEAM_PORT` on clients. An offline team report contains both selected personal data and team aggregates. Do not distribute it without review.
