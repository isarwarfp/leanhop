# Storage and learning over time

**Current implementation.** See [personal storage](../migrations/001.sql), [team storage](../migrations/002.sql) and [capture receipts](../migrations/003.sql). In a single [PostgreSQL transaction](https://www.postgresql.org/docs/current/tutorial-transactions.html), LeanHop checks tombstones and the invocation ID, writes its receipt and appends the turn. This also serializes concurrent retries on the same task. Events and encrypted text share a row. Analytical projections are calculated on demand. Retention scheduling, encrypted pending records and managed backups remain planned.

**Decision for 0.1** — use PostgreSQL for both personal history and the optional team workspace. Each developer keeps a local database. A [team deployment](TEAMS.md) has its own database of approved summaries. The goal is to compare tasks across months or years while capture continues. Database age alone is a poor selection criterion. The decisive factors are how many writers will operate, which histories need to be joined and whether developers accept a database service.

## Alternatives

| Choice | Where it fits | Decision |
| --- | --- | --- |
| [SQLite](https://www.sqlite.org/whentouse.html) | Embedded, low setup, good for long personal histories. A single writer at a time is often fine for one CLI. | Prefer it if zero-service installation becomes the strongest requirement. Do not maintain two backends in v1. |
| [PostgreSQL](https://www.postgresql.org/docs/current/mvcc-intro.html) | Concurrent transactions, joins across projects and sessions, relational constraints and [JSONB](https://www.postgresql.org/docs/current/datatype-json.html) for evolving event details. | Recommended given the focus on historical analysis and independent collectors. Requires installation, upgrades, durable storage and recovery procedures. |
| [ClickHouse](https://clickhouse.com/docs/intro) | A potential analytical replica for wide scans over many teams and time ranges. | Defer. First measure query plans, p95 report and write latency, event volume and the cost of constructing HTML. A second store cannot fix client rendering. If scans dominate after indexing and rollups, benchmark a projection of consented summaries, including deletion propagation and freshness checks. |
| [DuckDB](https://duckdb.org/docs/current/connect/concurrency) | Exploratory scans of exported, de-identified snapshots. | Consider later for offline experiments if analytical reads interfere with ingestion. Avoid another copy of sensitive content by default. |
| [pgvector](https://github.com/pgvector/pgvector) | Optional similarity search within PostgreSQL. | Defer until a benchmark shows useful matches missed by structured filters. Similar prompts may have different constraints. Embeddings also need consent, versioning and deletion. |

No dedicated time-series store or warehouse initially. The important relationships cross timestamps, sessions, code revisions and reviews. Reconsider after measuring event growth, report latency and query plans on representative workloads.

## Data layout

1. **Keep the evidence.** Append neutral events with typed IDs, timestamps, kind, schema, source and ordering keys. Put validated variable fields in JSONB. Keep private text in a separate encrypted table. Enforce uniqueness on task, source, stream and sequence. A task-local replay index orders committed events independently of a provider's clock.
2. **Make common questions cheap.** Project typed rows for sessions, turns, per-scope usage, criteria, checks and PR states. Index turns by session and ordinal, usage by task and turn, and reviews by repository, PR and reviewed commit. Prefer [multicolumn indexes](https://www.postgresql.org/docs/current/indexes-multicolumn.html) aligned with measured filters. Avoid a blanket JSONB index.
3. **Preserve comparable outcomes.** Key task outcomes by task, evidence revision and metric version. Store task type, declared complexity band if known at start, brief template version, model coverage, counts, elapsed intervals, first-check status, review rounds, final disposition and data gaps. Index by repository, task type and completion date. Keep unsuccessful and abandoned tasks visible.
4. **Record each experiment.** Store suggestion ID, evidence references, proposed template version, producing rule or model, developer decision, actual subsequent task and observed result. Acceptance of a suggestion and its use on a later task are distinct events. Disable cross-task comparisons for incompatible metric versions unless both are recalculated.
5. **Scale from measurements.** Start unpartitioned. Add cached summaries or [materialized views](https://www.postgresql.org/docs/current/rules-materializedviews.html) with a visible refresh time if needed. Consider [partitioning](https://www.postgresql.org/docs/current/ddl-partitioning.html) only after measuring retention or query pressure. Preserve deduplication across time boundaries before changing unique keys.

## Example learning loop

A developer wants to know whether adding an edge case to the opening brief improves CSV export tasks.

* Register the task type and brief version before work starts. Record whether the example was actually included. Avoid retrospectively classifying tasks using their outcomes.
* Compare similar tasks in the same repository with compatible acceptance checks, complexity, agent and model settings. Show the eligible count, unmatched cases, missing usage and model changes. Keep unknown models out of model-specific conclusions.
* Compare first-check pass rate and completion rate first. Then compare median turns, median measured tokens for tasks with complete coverage, review corrections and elapsed time. State each denominator. A lower token count with more abandoned tasks is a warning.
* If the groups are too small or differ substantially, show individual cases and say the evidence is insufficient. A trend can justify a new experiment. Use repeated, controlled trials for a claim that the prompt caused an improvement.

The initial release stores this evidence and offers simple historical summaries. A later model can retrieve selected comparable tasks and suggest a brief. It does not need the whole database in context or automatic training on private prompts.

## Durability and privacy

- Keep PostgreSQL on a local socket or loopback by default. Use persistent storage outside the checkout. Do not expose the database directly to remote plugins.
- During an outage, assign stable delivery keys before queuing. Write only filtered, encrypted records to a size-limited local queue. Acknowledge database persistence only after commit. Replay on reconnect and clear acknowledged copies. Warn on full disk, unavailable keys or a full queue. Deleting a task also cancels pending records.
- Offer separate retention controls for structured history, private content, comparisons and model outputs. Long-lived numerical outcomes rarely require retaining full source text. Preserve enough context to explain the remaining numbers and mark expired evidence. Remove dependent findings when requested.
- Propose scheduled encrypted [PostgreSQL backups](https://www.postgresql.org/docs/current/backup.html) with a separately recoverable key backup and regular isolated restore tests. Agree recovery targets before choosing dump frequency or point-in-time recovery. Verify replay counts and report reproduction, account for pending records and reapply deletions before a restored store is used. A container volume alone is no backup.
