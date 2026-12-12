# Suggest a stronger prompt inside your coding tool

Try **one** of these options. There is no background collector. You choose whether to use the suggestion, and the original task remains intact.

## Start with the CLI

Run `leanhop suggest` and type a coding request. Or pipe a multi-line brief into stdin. For example, try “Add CSV export for orders”. The default rules keep that goal and offer a CSV round-trip check for commas, quotes and empty fields. If the prompt already describes the scope and checks, it can pass through unchanged.

## Ask directly in an editor

Register the local read-only [MCP tool](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) once. Run the command that fits your editor, then start a new session. If the editor cannot find LeanHop, substitute the absolute executable path printed by `command -v leanhop`.

| Client | Setup |
| --- | --- |
| [Codex](https://developers.openai.com/codex/mcp/) | `codex mcp add leanhop -- leanhop mcp` |
| [Claude Code](https://code.claude.com/docs/en/mcp) | `claude mcp add --transport stdio leanhop -- leanhop mcp` |
| [Cursor](https://cursor.com/guides/coding-agent-mcp) | Run `leanhop connect cursor`. Merge the printed entry into the project's `.cursor/mcp.json` or your user `~/.cursor/mcp.json`. |
| Another stdio MCP client | Start `leanhop` with the single argument `mcp`. Use `leanhop connect mcp` for a JSON example. |

```json
{
  "mcpServers": {
    "leanhop": { "command": "leanhop", "args": ["mcp"] }
  }
}
```

Ask in chat, **“Use LeanHop to improve this brief. Show me the suggested version before editing. Add CSV export for orders.”**

The client decides whether to call `suggest_prompt`. The client and its model can see the supplied request and proposed text. LeanHop itself makes no model request, does not persist the conversation and cannot run commands through this tool. The host can still charge for its own model usage. Disable or remove this server in your client to disconnect it.

## Get an automatic tip

For clients with a supported [Codex](https://developers.openai.com/codex/hooks/) or [Claude Code](https://code.claude.com/docs/en/hooks) UserPromptSubmit hook, run `leanhop connect hook`. Merge the result into `.codex/hooks.json` for a trusted Codex project or `.claude/settings.local.json` for Claude Code. Review and enable the hook in the client. Preserve any existing hooks.

```json
{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "leanhop hook", "timeout": 5 }] }
    ]
  }
}
```

The hook looks for common English coding requests and skips most questions, commands and acknowledgments. It returns one fixed suggestion as a host message and optional model context. It never echoes user text into higher-priority instructions, blocks submission, replaces the prompt or contacts a model. The client controls visibility. Remove the entry to stop it. A submitted prompt has already reached the client when this hook runs. Use `leanhop suggest` first when you need to review the exact wording before sending anything.

## Personalize using prior outcomes

Default suggestions are local rules. To include history on the CLI, set your [local connection](QUICKSTART.md) and run `leanhop suggest --repo storefront --category data_export`. For MCP, the maintainer can start `leanhop mcp --repo storefront` with the same database variable available to the child process. Avoid credentials in checked-in config. The model cannot select another repository. The native hook stays database-free.

Only merged tasks with the same starting repository and category count. Tasks with later reclassification are excluded. The query returns task counts for merges, failed checks and scope changes. Multiple failed attempts on one task count once. The result can suggest earlier tests or clarifying the scope. It does not expose past prompts, issue text, code or check names. The aggregates themselves may be sensitive. Use a private client if necessary.

The classifier is a small English keyword heuristic and cannot assess correctness. Model-written briefs are a separate opt-in [advisor](RECOMMENDATIONS.md) feature. Neither path proves lower cost. Compare matched tasks with the same acceptance checks.
