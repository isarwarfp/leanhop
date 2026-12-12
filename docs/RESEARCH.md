# Landscape and integration evidence

Desk review on 12 December 2026. These are documented capabilities and project claims. No agents were instrumented. Versions, event coverage and failure paths still need fixture tests. No market size or accuracy estimates are assumed.

## Where the proposal overlaps

| Existing work | What it already addresses | Design consequence |
| --- | --- | --- |
| [Entire CLI](https://github.com/entireio/cli) and [AgentLogs](https://agentlogs.ai/) | Open-source session capture and links to commits. AgentLogs describes transcript capture at session end. | Consider imports. Keep task identity independent of who committed or whether there was a commit. |
| [Git AI](https://github.com/git-ai-project/git-ai/blob/main/README.md) | Git-based attribution connecting code to prompts, models and agents. | Treat attribution as optional evidence. Measure edits that vanished before a commit, and keep human corrections explicit. |
| [Decant](https://github.com/dosu-ai/decant) | Local cross-agent session search, token, cost and timing analysis, with trajectory interchange. | Token dashboards alone are a weak reason to switch. Evaluate [ATIF](https://docs.harborframework.com/agents/atif) as a session import/export format before inventing another public transcript format. |
| [Langfuse](https://langfuse.com/docs/observability/overview) and its [Cursor plugin](https://github.com/langfuse/cursor-observability-plugin) | LLM tracing, usage, evaluations and coding-agent turns. | Reuse available trace relationships. Add versioned requirements and Git outcomes above the trace. |
| [Prompt Sensei](https://github.com/chengzhongwei/Prompt-sensei) | Local coaching, prompt refinement and consent-based history analysis. | A rewrite needs to explain which observed failure or review it addresses and when that information became available. |
| [DX AI pull request overview](https://docs.getdx.com/reports/ai-code-overview/) | Compares delivery, review and revert measures across estimated AI contribution bands. | Focus on a developer inspecting one task. Preserve the difference between correlation and causation. |

**Opportunity to validate.** Combine the original intent, the cost of each recorded attempt, the specific correction, and both reviewed and merged revisions in a report that can be audited offline. The table establishes overlap. It cannot establish that nobody else does this.

## What adapters could observe

### Codex

* **First integration** — a developer deliberately runs a task through a CLI wrapper. [Non-interactive mode](https://developers.openai.com/codex/noninteractive/) documents JSON Lines on stdout, thread start, turn start/completion/failure, item events and errors. The wrapper knows the submitted input and requested configuration because it supplies them. The output stream alone need not contain the original prompt or actual model. Preserve the process exit code and keep stderr separate.
* [CLI event definitions](https://github.com/openai/codex/blob/main/codex-rs/exec/src/exec_events.rs) give a thread ID, item IDs, command outcomes, patch paths/kinds/status and usage fields. Assign a local invocation and turn ordinal when native turn IDs are missing. File-change events do not supply a complete workspace history. The [JSONL processor](https://github.com/openai/codex/blob/main/codex-rs/exec/src/event_processor_with_jsonl_output.rs) tracks usage deltas. Pin and test resume behavior before combining turns.
* [Hooks](https://developers.openai.com/codex/hooks/) offer prompt and tool lifecycle events in supported clients. A client managing a thread through [App Server](https://developers.openai.com/codex/app-server/) can observe item notifications, turn diffs and thread usage updates. A diff update can replace a previous aggregate. Neither path implies unrestricted access to arbitrary desktop or IDE sessions.

### Claude Code

* [Hooks](https://code.claude.com/docs/en/hooks) provide events including SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, PostToolUseFailure and Stop. Capture session and tool IDs when present. A transcript path can be available. Reading its contents requires a separate choice.
* [OpenTelemetry monitoring](https://code.claude.com/docs/en/monitoring-usage) documents user_prompt, api_request and tool_result events. API request data includes model, duration and distinct input, output, cache-read and cache-creation counts. Input excludes those cache categories. Use request IDs for deduplication where available. Do not combine counters with the underlying requests.
* Prompt logging is disabled by default. A queued prompt may share a prompt ID with another message. Join requests once at the supported granularity. Validate any link from hook to telemetry on a supported build before attributing tokens to a message. Avoid turning on raw API logging.

### Cursor

* [Agent hooks](https://cursor.com/docs/hooks) describe beforeSubmitPrompt, preToolUse, postToolUse, afterFileEdit, stop and session lifecycle signals. Preserve conversation, generation, tool identifiers and model labels where supplied. A requested route such as Auto does not identify a backend model. Tab and Agent have different events.
* The [experimental Langfuse integration](https://github.com/langfuse/cursor-observability-plugin) reports per-turn usage on stop in supported builds and missing fields on older ones. This is implementation evidence, weaker than a stable cross-version contract. Validate against pinned builds before enabling totals. A context-window count at compaction is not consumption.
* [Reports of missing IDs](https://forum.cursor.com/t/cursor-hooks-intermittently-emit-empty-conversation-id-session-id-on-tool-execution-events/167095) motivate a negative fixture. Quarantine ambiguous records. Do not mine private IDE databases or assume that a hook covers manual edits.

### Qwen Code and Jira Cloud

* [Qwen Code headless output](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/headless.md) includes structured messages and results. Its [hooks](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/hooks.md) offer another source of user and tool events. Treat message usage and result totals as potentially overlapping.
* [Jira Cloud Get issue](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issues/#api-rest-api-3-issue-issueidorkey-get) can supply selected fields. Confirm the requirements before linking a session. The [integration walkthrough](INTEGRATIONS.md) covers the trust boundary and other coding clients.

### Git and GitHub

* [Git diff](https://git-scm.com/docs/git-diff) compares states. It cannot recover intermediate uncommitted changes after they disappear or prove authorship. Capture explicit checkpoints while work happens.
* Read the linked [pull request](https://docs.github.com/en/rest/pulls/pulls#get-a-pull-request), [reviews](https://docs.github.com/en/rest/pulls/reviews#list-reviews-for-a-pull-request) and [inline review comments](https://docs.github.com/en/rest/pulls/comments#list-review-comments-on-a-pull-request). Record observation time, review state and reviewed commit. Preserve changes of state across syncs. A poll can miss intervening changes.
* Before merge, GitHub may expose a test merge SHA. After merge the field depends on the merge method. Confirm merge status, then resolve the actual Git objects. [Comparison rules](MEASUREMENT.md) explain when to withhold a result.
