# LeanHop product vision

Help developers get better results with fewer avoidable follow-ups and fewer total tokens. A solution must first satisfy the agreed criteria. A smaller token count cannot compensate for a failed check.

A developer should be able to open a merged pull request and answer **“What would I tell the agent at the start if I did this again?”** The answer needs evidence from the whole task, including the code that disappeared before the first commit.

## The unit of work is the task

A single task can outlive a chat, a model switch or a handoff to another developer. Start with a developer-selected repository, baseline and original requirement. Keep each clarification and scope change alongside the original. Link each prompt, attempted action, outcome and review to the relevant revision when there is evidence for the link.

The first user is an individual developer reviewing their own work. They control collection, can correct an association and can delete a task. A library lets another tool write the same record. Small adapters let developers keep their existing coding tools.

## From individual learning to team learning

Registered team members should be able to compare how they approach a specific use case. Start by categorizing tasks, then ask which brief or verification step improved acceptance results on comparable work. Keep each member’s private history separate from shared summaries. A team can adopt a practice, track its use and revisit it when tools or models change.

The [team proposal](docs/TEAMS.md) covers peer comparisons, group outcomes and a possible opt-in industry benchmark. Industry comparisons require enough independent organizations and a common measurement method. Advice should be specific to the use case and disclose which population supports it.

## Three questions that need different evidence

| Question | Evidence | Limit |
| --- | --- | --- |
| How far was this attempt from what shipped? | Compare the net patch at each captured checkpoint with the delivered patch. Show the reviewed revision separately. | Matching text can implement the wrong behavior. A refactor can change every line and preserve behavior. |
| Did the attempt satisfy the requirement at the time? | Versioned criteria, linked test outcomes, developer annotations and review feedback. | A new request in review cannot retroactively make the original attempt wrong. Unknown criteria stay unassessed. |
| What could have shortened the path? | A costly turn, its preceding failure, the correction and a later passing check. | A proposed improvement is a hypothesis. The same token spend might be necessary on a second run. |

Model behavior means visible responses, tool use, edits, retries, tests and usage under a reported model identifier. Private reasoning, hidden context and undocumented routing are outside the evidence.

## What makes the project worth building

[Existing tools](docs/RESEARCH.md) already connect prompts to commits, measure usage and coach developers. Our bet is that developers will find a **review of one delivered task** more useful when they can inspect the evidence behind each suggestion. Invest first in the portable event contract, adapter compatibility fixtures and reproducible comparisons. Keep the report replaceable.

Test that bet by asking developers to identify the largest observed usage interval, explain a failed criterion, distinguish an added requirement from a correction and choose one change for their next task. If the timeline alone answers those questions, resist adding a scoring system.

## Learning from the path

The first release can use a simple rule. When a named check fails, a developer supplies a missing example, and that check later passes, suggest moving the example into the initial acceptance criteria. Link all three records. Without a confirmed connection, show the sequence and ask the developer to classify it.

Later, a [configurable advisor](docs/RECOMMENDATIONS.md) can propose a more precise brief with **goal, constraints, examples, verification and open questions**. Give it only approved excerpts and computed facts. Require references for each claim and distinguish information known at kickoff from hindsight. Keep its model, template version, inputs, output and developer feedback separate from the task's usage. Never silently change a prompt or run generated instructions.

To test a rewrite, start from the same baseline in isolated workspaces, keep model settings, tools and checks fixed, and repeat both briefs. Compare acceptance results and review quality before turns, elapsed time and measured tokens. Record failed trials too. A single historical run cannot establish savings.

## Scope

**First release** covers one local checkout per task, multiple explicitly linked sessions, a pasted brief or Jira reference, one tested agent adapter, optional read-only GitHub data, and an offline lifecycle report. Tasks can finish without a PR. The report must still be useful. An optional self-hosted team pilot adds invitation-based registration and summary comparisons for selected tasks.

**Deferred** are automatic intent scoring, hosted analytics, employee rankings, universal IDE monitoring, live dashboards, vector search, training, automatic retries, monetary estimates, multi-repository attribution and autonomous optimization. The first release makes no claim to know which person or model authored each line.
