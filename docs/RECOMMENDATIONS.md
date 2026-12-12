# Choosing the LeanHop recommendation model

**Current implementation.** [The CLI](QUICKSTART.md) uses [offline rules and an optional Chat Completions client](../src/advisor.rs). It selects earlier merged or failed tasks by repository, category and time cutoff. The submitted goal is supplied explicitly. The response requires a brief, checks, questions and known evidence IDs. Event examples below illustrate the target design. Per-criterion validation, automatic redaction, training and controlled evaluation are not implemented.

A coding agent such as Claude Code implements the task. An optional **advisor** reviews selected evidence and suggests a brief and checks. Switching the advisor must leave the coding agent, its model, its credentials and its permissions alone.

## One setting to switch profiles

Change `recommendations.profile` in a trusted, user-owned copy of the example configuration. Keep secrets in a credential store or environment variable. The repository example is inert. A checkout or Jira description must never pick an endpoint or enable data sharing.

| Value | Proposed behavior | When to use it |
| --- | --- | --- |
| `rules` | No model, network request or inference cost. Surface a linked failure, confirmed correction and passing rerun. | Default, including when private content cannot leave the device. |
| `local_qwen` | Send a reviewed summary to a local [Ollama Chat Completions endpoint](https://docs.ollama.com/api/openai-compatibility) with [qwen3:8b](https://ollama.com/library/qwen3:8b). | A first candidate to evaluate on a machine that can run it. The model would need to be installed separately. |
| `company` | Use an approved HTTPS gateway, deployment ID and key from `LEANHOP_ADVISOR_KEY`. The example domain is deliberately invalid. | Teams with an existing compatible model service. |

For the local profile, changing `model` selects another installed model served by the same protocol. The `openai_chat` adapter uses a base URL ending in `/v1` plus `/chat/completions`. Different protocols, such as native Anthropic Messages or OpenAI Responses, need their own adapters or a translating gateway. Test the endpoint's message, output-limit and token reporting behavior first. An editor subscription does not provision LeanHop credentials.

Provide a trusted profile file. The client rejects redirects, requires an explicit host for HTTPS requests and blocks obvious cloud aliases in the loopback profile. It cannot verify how a model server routes requests internally. Check the preview and server policy before sending. Invalid responses trigger a rules fallback. Configuration errors stop the request.

## Target workflow for improving recommendations

1. **Start with the current task.** Confirm the goal, constraints, criteria and category. Use the information available now. Keep the original brief and the proposed one separately.
2. **Select permitted history in PostgreSQL.** Filter by user or authorized workspace, repository, category, compatible checks and evidence available before the recommendation. Include relevant failures as well as successes. Compare like model and tool versions when drawing cost conclusions. Rank by similarity of the work, then recency. No match means no historical claim.
3. **Build a small input.** Use up to five comparable tasks in the example policy. Create short facts with opaque references. Keep the mapping to event IDs local. Verify coverage and compute numbers outside the model. Remove unrelated history, credentials, private notes and raw patches. Only reviewed fields can be included.
4. **Ask for one actionable suggestion.** The model gets the current brief, its criteria and the selected facts. It returns a proposed brief, one check per criterion, open questions, evidence IDs and limitations. Separate past experience from current requirements. A reference proves where a claim came from, not that the interpretation is correct.
5. **Validate and review.** Reject missing criteria, unknown references and unsupported numeric claims. Require a human to confirm meaning and any new scope. Treat output as untrusted text. The advisor has no shell, ticket-writing, agent-control or repository permissions.
6. **Measure later.** Record the suggestion version, user decision, actual application, agent and advisor usage, test outcomes, corrections, approval and merge. Compare similar tasks over time. Recommend a recurring practice only when evidence supports it. Re-evaluate after model or workflow changes.

This is retrieval over versioned records. New outcomes update the evidence available to the next request. No automatic fine-tuning, transcript upload or model training is required.

## Worked example

The [orders task](../examples/orders-report.html) had a failed comma-in-name test and a later filter added in review. The [next task](../examples/next-task.json) concerns suppliers. Its Jira key and internal notes stay local. The advisor receives only `approved_input`. The proposed advice preserves leading zeros in supplier IDs, adds a comma test and asks which suppliers to include. It never imports the previous rule about cancelled orders.

The example has only one precedent. It supports a test idea. It cannot establish a typical saving. With no suitable history, show a generic checklist labeled as such or abstain.

## Budget and evaluation

The illustrative caps are 2,400 input and 400 output tokens per recommendation, including instructions and protocol overhead in the input budget. Drop lower-ranked facts before shortening requirements. If the required context cannot fit or the limit cannot be enforced, skip inference. Start with one optional recommendation at kickoff. Do not query another model on every tool call.

Select models with held-out tasks from the same category. Freeze each task at kickoff and hide its eventual solution, tests introduced later and review history. Compare rules alone, a local model and an approved hosted model under the same constraints. Test injection attempts, evidence fidelity and preservation of requirements before measuring quality, cost and latency.

A proposal that saves one coding turn but breaks an acceptance check loses. Among comparable successful runs, report both human follow-ups and total tokens, including the advisor's input, output and retries. If one improves while the other worsens, display the trade-off. Keep incompatible model tokenizers separate for comparisons. See [measurement rules](MEASUREMENT.md).

## Local operation in 0.1

The Next time panel is deterministic and available without a model. Explicit correction links, separately recorded scope changes, failed checks and their reruns feed the plan. A high token count alone is a reason to inspect the point. A linked correction can include indispensable work. Copying a prompt never sends it. Edit the placeholders and validate it against the current requirements.

The optional advisor receives the reviewed goal, category and limited summaries of eligible prior tasks, including available workflow and correction counts. The preview shows the actual outgoing evidence. The system prompt and protocol fields are added by the client. A profile can set `timeout_seconds` from 1 to 300. Local HTTP defaults to 120 seconds and remote HTTPS to 30. A timeout or invalid model response keeps the rules recommendation and makes advisor cost unknown.
