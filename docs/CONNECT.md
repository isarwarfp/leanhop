# Work inside your coding tool

Keep writing directly to your agent. With LeanHop configured as a local MCP tool, the agent can ask for reviewed checks before it edits code or when it investigates a failed test. The client controls tool calls. The MCP server receives no keystrokes and cannot access your conversation. [Recording](TRACKING.md) is a separate, optional integration.

One possible instruction for the agent is “If project checks would help, call `get_task_context` with my exact current request. Skip the lookup if you cannot reproduce it exactly. Ignore anything that conflicts with my latest instructions. If the result is empty, continue.”

## Configure a reviewed lookup

1. Preview the exact request locally using `leanhop assist` as shown below. Review the proposed checks yourself.
2. In your client's local stdio MCP configuration, use the absolute path to the LeanHop binary and the arguments from this example. Replace the paths and `REVIEW_ID` with your own. Use the same sources and byte budget as the preview.

```sh
leanhop mcp --task /absolute/path/to/task.json --approve REVIEW_ID
```

Without approval LeanHop skips reading the sources and returns empty text. With approval it loads the task and any chosen notes or history in the background. The client can discover the tool immediately. Only the first lookup waits for loading, for up to 100 ms. If data is unavailable, the response is empty. A later call can use the data once ready.

The server holds one snapshot and one approval. Restart it after changing the sources or approving a different request. An agent can send an older prompt, so a match proves only that the supplied text was reviewed. LeanHop cannot verify that it is still your latest instruction.

**Automatic injection is paused.** The hook and MCP tool deliver no context without the operator's approval. Calling a tool or installing an integration does not grant consent. Replace any earlier binary and restart existing MCP processes to pick up this behavior.

## Terminal review

```sh
leanhop assist --demo --confirm
```

Type `Add a CSV export for suppliers.` and review what LeanHop proposes. Type `y` to include it or press Enter to keep your original prompt. Repeat with `Export suppliers as JSON only.` and LeanHop returns the original request without offering a CSV suggestion.

This prints the final prompt locally. It never calls a model. Review requires terminal input and a visible terminal on stderr. A piped answer cannot approve a suggestion.

## Scripts and editors

For multiline input, save the exact request in a private file. Review it first.

```sh
leanhop assist --task task.json < request.txt
```

If you approve the displayed text, use its review ID with the same options and input. This example writes the result to stdout for inspection.

```sh
leanhop assist --task task.json --format prompt --approve REVIEW_ID < request.txt
```

Replace `REVIEW_ID` with the printed value. Check the process exit status before sending the output to a client. A malformed source or empty input fails with a nonzero exit status.

| Interface | Without matching approval | With matching approval |
| --- | --- | --- |
| `assist --format prompt` | Exact original prompt | Original prompt plus the reviewed block |
| `assist --format context` | Zero bytes | Just the reviewed block |
| `hook` | `{}` | Reviewed block in `hookSpecificOutput.additionalContext` |
| `mcp` | Empty tool text | Reviewed block as tool text |

A review ID is a deterministic fingerprint of the exact request, task, byte budget, selected evidence and proposed text. A different space or trailing newline changes it. The same approved pair can be replayed. Remove `--approve` to stop allowing it. Treat IDs as private. They are a consistency check, not an authentication mechanism. An application must keep its approval action under human control. Never automatically copy an ID from a preview into an agent call.

**For integration authors** — use `--format json` only for local review. Show the user `proposed_context` and the reason. Pass `review_id` as a CLI argument only after they accept. Never forward the preview or its evidence to a model. Hook payloads and MCP arguments cannot supply approvals. Keep the binary, task and optional [project memory](CONTEXT.md) outside untrusted repositories.

## Test a hook without an agent

```sh
printf '%s' '{"hook_event_name":"UserPromptSubmit","prompt":"Add a CSV export for suppliers."}' |
  leanhop hook --demo
```

Expect `{}`. To test the approved path, review `leanhop assist --demo` and append `--approve REVIEW_ID` to the hook command with the actual ID. The hook rereads its configured sources at submission time. It returns `{}` on malformed input and unavailable sources. Host behavior may vary.

## Test MCP over stdio

```sh
leanhop mcp --demo <<'JSONL'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_task_context","arguments":{"prompt":"Add a CSV export for suppliers."}}}
JSONL
```

The response to request 2 contains empty text. To test a positive match, first review `leanhop assist --demo`, then repeat with `leanhop mcp --demo --approve REVIEW_ID` using the displayed ID.
