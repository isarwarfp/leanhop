# LeanHop architecture proposal

**Target design.** For implemented behavior use the [0.1 quick start](docs/QUICKSTART.md). The current CLI buffers one invocation, commits its normalized events in PostgreSQL and builds projections at report time. There is no automatic offline queue, OS key storage or backup service.

**Decision requested** — start with a Rust library and CLI, a versioned event contract, PostgreSQL on the developer's machine, and offline JSON and HTML reports. Prove one path from requirement to merge with wrapped Codex CLI runs and an explicitly linked GitHub PR. PostgreSQL is the only required service for durable history and analysis. A bounded local queue covers short outages.

## Boundaries

```mermaid
flowchart TD
  A[CLI and Rust SDK] --> P[Validate and apply capture policy]
  B[Opt-in agent adapters] --> P
  C[Local Git and read-only GitHub import] --> P
  J[Confirmed brief or Jira revision] --> P
  P --> S[(PostgreSQL events and protected content)]
  P -. during outage .-> Q[Encrypted pending records]
  Q -. replay .-> S
  S --> T[Rebuild task timeline]
  T --> M[Compute metrics and evidence references]
  M --> R[Offline HTML and JSON]
  M -. approved summaries .-> API[Team API]
  API --> DB[(Team PostgreSQL)]
  DB --> TR[Use-case comparisons]
  M -. approved prior facts .-> L[Rules or optional advisor]
  L -. suggested brief .-> H[Developer review]
  H -. accepted input .-> A
```

The CLI connects directly to a user-owned local PostgreSQL instance. Personal mode needs no separate LeanHop daemon. Team mode adds a self-hosted API. Start with modules in a library and one CLI binary in a Cargo workspace. Split crates when multiple consumers need independent releases. See [library boundaries](crates/README.md) and [adapter boundaries](adapters/README.md).

1. **Start.** Choose the capture policy, select a repository and record the baseline and confirmed [task revision](docs/INTEGRATIONS.md). A task ID is independent of branch, chat and PR. Prefer a clean isolated checkout for trustworthy comparisons. A dirty start still permits a timeline.
2. **Capture.** The wrapper records the supplied prompt according to policy, passes it to the agent via stdin where supported and consumes structured output incrementally. Distinguish tool requests, tool results and observed file changes. Record the agent version, requested model and reported model separately. Never silently rerun a failed command.
3. **Checkpoint.** With permission, compare the selected paths against the starting commit at each turn boundary and before handoffs. Include explicitly allowed new files. Do not stage anything, create commits, install global hooks or retain raw patches by default. A checkpoint describes the workspace, including concurrent edits.
4. **Reconcile.** The developer binds a session or PR to a task. On explicit refresh, read paginated GitHub data and inspect available Git objects. Cache the source time and sync completeness. Offline reports use the last known state with an as-of date. Never fetch or push implicitly.
5. **Project and report.** Rebuild sessions, usage intervals, tests and revision links from [events](contracts/EVENT_MODEL.md). Compute [versioned measures](docs/MEASUREMENT.md) once and render the same view to JSON and HTML. Each number lists supporting event IDs, scope and exclusions. Rule suggestions live in a separate section.
6. **Advice for the next task.** Default to deterministic rules. An optional [configurable advisor](docs/RECOMMENDATIONS.md) receives a user-approved, bounded set of facts and excerpts. Validate returned references, show the proposed brief beside the original, record feedback and isolate analyzer usage. No model is necessary to reconstruct a task.

## Optional team deployment

A self-hosted Rust API authenticates members, enforces team boundaries and accepts versioned task contributions. Keep the same PostgreSQL engine with separate personal and shared stores. A team member can use the configured team endpoint for shared summaries without giving the server access to their personal database. Personal reports continue during a team outage. Pending uploads require reauthorization against current membership and sharing policy.

Use task categories and template versions from the first capture. The [team design](docs/TEAMS.md) covers registration, cross-member comparisons, multi-contributor deduplication and future industry benchmarks. No third-party benchmark service runs in the first version.

## Storage and recovery

Use PostgreSQL locally through the Rust [postgres client](https://docs.rs/postgres/latest/postgres/). Provide a local container option with a persistent volume or reuse an existing instance. Use a dedicated database and restricted application role. Keep credentials outside events and separate migration permissions from normal capture. See [storage and longitudinal learning](docs/STORAGE.md) for alternatives, indexing, backup and evaluation.

| Logical table | Key and purpose |
| --- | --- |
| repositories, tasks | Opaque local IDs, repository association, baseline and capture policy. |
| events | Event ID, source identity, schema, times, optional session and turn, kind and validated payload. Unique source delivery key within a task. Keep common fields typed and use JSONB for allowlisted event details. Primary replay input. |
| content | Task-scoped reference, field type, encrypted bytes and key version. Can expire independently of event metadata. |
| sessions, turns, requirements, links | Rebuildable indexes for task membership, revisions and explicit associations. Unresolved references remain visible. |
| usage, checkpoints, checks, reviews | Rebuildable typed projections for grouping counters, comparing changes and inspecting acceptance evidence. |
| analysis_runs, findings | Decision cutoff, evidence IDs, template version, advisor profile, requested and reported models, inference usage, limitations, suggested action and feedback. Invalidate if evidence expires. |
| task_outcomes, recommendation_feedback | Versioned comparable results, suggestion adoption and later task outcomes. |

Persist each accepted record and its content atomically. Assign a task-local sequence under a task row lock. Commit each projection update with its last applied sequence. Replay after a crash. Keep interrupted sessions incomplete. On database failure, queue filtered, encrypted records locally and mark them pending. Replay idempotently at the next connection. On queue failure show a warning, record a gap when possible and preserve agent execution. Never fall back to plaintext logs. A missed hook can be irrecoverable.

Use source-scoped identities to deduplicate deliveries, including repeated GitHub polls. Same identity with conflicting content creates a diagnostic. Changed review states are separate observations. Do not silently coalesce identical prompts. Late records rebuild only the affected task. Record adapter, schema and calculation versions so results can be reproduced.

## Privacy choices

| Mode | What the developer gets |
| --- | --- |
| Metadata by default | Opaque references, timestamps, tool classes, outcomes, model labels and available usage. No verbatim requirement, prompt, code, commands, responses or review text. Text-based coaching unavailable. |
| Private task history, explicitly enabled | Original requirement, revisions and each observable prompt, filtered before storage. Separate switches for response excerpts and review text. Show omissions. This is the intended mode for a personal retrospective. |
| Code comparison, separately enabled | Task-keyed fingerprints of changed lines with path and sign, plus counts and revision IDs. Raw source remains in the workspace or Git. |

Apply a field allowlist, path exclusions and secret filtering before persistence, including failures and diagnostics. Treat redaction as fallible. Exclude credentials, environment dumps, raw tool output, hidden reasoning and unrelated files. Never follow symlinks out of the selected root. Avoid global chat-history scans.

Use an OS credential store for task keys and authenticated encryption for private fields. Fail closed if key storage is unavailable. PostgreSQL metadata and exported reports can still be sensitive. Restrict local permissions, offer expiry and task deletion, remove derived findings and keys, and document that backups and standalone exports require separate cleanup. No promise of forensic erasure.

Default exports omit private text. Require explicit selection to include it. Escape all displayed content, use local assets and disable scripts in the first HTML format. Keep GitHub, Jira and model credentials outside the event stream. No telemetry leaves the machine through LeanHop by default. The chosen agent still follows its own network policy.

## Why Rust

| Choice | Reason and trade-off |
| --- | --- |
| Rust, [clap](https://docs.rs/clap/latest/clap/) and [Serde](https://serde.rs/) | A distributable collector and typed library share one decoder. Rust involves more build and packaging work than a Python prototype. Parsing reliability and portability matter more here than CPU speed. |
| PostgreSQL and the installed Git CLI | Straightforward transactions, local joins and familiar Git semantics. Use argument arrays, machine-readable output, no external diff tools or text conversion. Test paths, renames and working tree differences explicitly. |
| [Askama](https://docs.rs/askama/latest/askama/), CSS and inline SVG | Static reports can include timelines, bar charts and expandable evidence without a running server or Node installation. Use escaped templates and accessible tables. |
| JSON Lines at the plugin boundary | A TypeScript editor extension or Python analysis notebook can integrate without linking Rust. Later, a TypeScript UI can consume the same report model if users need interactive comparisons. |

Python is attractive for exploratory analysis and TypeScript for editor-native UX. Keep both optional. Revisit the stack if real plugin packaging or report iteration is the bottleneck. Managed hosting, a message broker and an always-on local collector each need a demonstrated use case.
