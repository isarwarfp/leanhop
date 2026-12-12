# From Jira to a reviewed change

**Integration roadmap.** For the working CLI, supported subsets and tested limits, see the [quick start](QUICKSTART.md). Existing code supports explicit ticket reads, PR refresh, Codex execution and limited single-turn stream imports. The wider workflow below is the intended design. Live accounts were not used for testing.

## Walkthrough for OPS-71

1. **Choose the ticket.** Paste its brief or authorize a read-only Jira Cloud import. Select a site and key. Request only the fields needed using [Get issue](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issues/#api-rest-api-3-issue-issueidorkey-get), for example `GET /rest/api/3/issue/OPS-71?fields=summary,description,updated,issuetype`. Resolve optional acceptance criteria through the site's [field configuration](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issue-fields/). Do not assume one universal custom field.
2. **Confirm the requirement.** Parse [Atlassian Document Format](https://developer.atlassian.com/cloud/jira/platform/rest/v3/intro/) where applicable. Show the selected goal and acceptance checks for confirmation. Keep a protected link to the site and issue ID, display key, source update time and local revision. If access fails, use an explicitly supplied brief or mark the source unavailable. No issue creation, status transition, attachment download or ticket comment is required.
3. **Prepare the prompt.** For the [synthetic supplier ticket](../examples/next-task.json), preserve names containing commas and leading zeros in IDs. The [advisor](RECOMMENDATIONS.md) can draw on the previous CSV export. The developer reviews the suggested brief, changes it or skips it. Treat ticket text as untrusted input, following [OWASP guidance](https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html). Never let issue content authorize tools or change the configured model.
4. **Work in the chosen tool.** A wrapper can pass the accepted brief to a supported CLI. In an existing editor, copy the brief and explicitly bind that conversation, or use a future plugin. Link each session to the same local task ID, Git baseline and active requirement revision. If work starts in Cursor and moves to Claude Code, preserve two sessions. A pasted suggestion is not proof of submission.
5. **Reconcile changes.** Collect available events and separate Git checkpoints. A later Jira edit triggers a new proposed revision. Confirm whether the goal changed before assigning it to later prompts. Preserve the earlier version. Repeated reads of unchanged selected fields should not create fresh requirements.
6. **Check delivery.** Link named test outcomes to checkpoints and attach a PR explicitly. Inspect the approved commit and delivered patch separately. A ticket marked Done proves neither approval nor merge. Carry forward only authorized outcomes and caveats.

## Which interface provides the evidence?

| Coding tool | Proposed collection path | What to keep uncertain |
| --- | --- | --- |
| [Codex CLI](https://developers.openai.com/codex/noninteractive/) | Wrap `codex exec --json`. Capture supplied input according to policy, thread ID, item outcomes and completed-turn usage when present. | No automatic visibility into pre-existing IDE chats. A requested model may differ from the actual route. |
| [Claude Code hooks](https://code.claude.com/docs/en/hooks) and [OpenTelemetry](https://code.claude.com/docs/en/monitoring-usage) | Link prompt and tool events to session IDs. Use enabled request telemetry for model and usage. Deduplicate request IDs before grouping. | Multiple messages can share a prompt ID. Missing prompt content or unlinked usage stays unknown. |
| [Cursor Agent](https://cursor.com/docs/hooks) | Configure supported prompt, tool, edit and stop hooks. Keep conversation and generation IDs when available. | Version-dependent usage, incomplete IDs and Auto routing. A context size is not a token bill. Validate separately from Tab completions. |
| [Qwen Code headless](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/headless.md) and [hooks](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/hooks.md) | Wrap `qwen -p … --output-format stream-json` or opt into supported prompt and tool hooks. Check session, message and result records. | Verify usage scope before counting. Never add a terminal aggregate to its component messages. |
| [GitHub Copilot CLI](https://docs.github.com/en/copilot/reference/hooks-reference) and [Gemini CLI](https://geminicli.com/docs/cli/headless/) | Evaluate Copilot session, prompt and tool hooks and Gemini headless structured output in separate adapters. | Available fields depend on the client and mode. Do not generalize to all IDE extensions. |
| Internal agents, direct APIs and other models | Integrate the Rust SDK, JSON Lines importer or an authorized trace exporter at the application that calls the model. Supply request IDs, model, tools and usage when known. | A model API alone cannot reveal an unobserved IDE edit, test result or human decision. |

**Qwen Code is a client. Qwen is also a model family.** If another editor calls a Qwen model, use that editor's events. If Qwen gives LeanHop advice, record its cost under the advisor. Keep agent name, requested model, reported model and advisor model separate.

## Minimum useful fallback

With a closed agent, a user can still explicitly record the requirement, accepted brief, Git checkpoints, test results and PR. Mark prompt history, usage, model or hop count unavailable wherever missing. Never infer them from elapsed time or diff size. A team member can share a minimized result without transferring the underlying Jira issue or chat.

Each adapter must publish its tested client versions and capability matrix. Validate event order, duplicate delivery, cancellation, model changes, usage scope, redaction and missing IDs on a disposable task before claiming support. The [research notes](RESEARCH.md) contain additional source details.
