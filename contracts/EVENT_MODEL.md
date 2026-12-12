# Development event contract · draft 0.1

The [current validator](../src/event.rs) accepts a subset of this vocabulary. Metadata fields are allowlisted. Private text is supplied separately through the Rust API. Import rejects unsupported records and reports leave unsupported counters unallocated.

One JSON object per line, UTF-8. This is a proposed design contract. [Example input](../examples/orders.jsonl) is synthetic. The collector supplies local IDs and receipt times. An SDK producer supplies source identity, event kind, available context and payload.

## Envelope

| Field | Rule |
| --- | --- |
| v, id | Major.minor string and immutable event ID unique within the store. |
| task, session, turn | Local task ID required. Session and turn IDs optional. A turn belongs to exactly one session. Task-level facts such as a merge have neither. |
| source, stream, seq | Adapter name, immutable source-stream instance and positive ordinal. Unique together within a task. Preserve IDs on replay. A session can span several invocations. |
| at, received | Source occurrence time in RFC 3339 UTC if known, otherwise null. Receipt time required. Mark wrapper-observed times using the wrapper as source or a time_basis of receipt. |
| kind, data | Stable event type and typed, filtered payload. Unknown values stay missing or null. Zero requires explicit evidence. |
| refs | Optional list of related event IDs. Allow unresolved links. Use typed payload fields for the meaning of a link. |
| actor | developer, agent, reviewer, system or unknown. Describes the observed action. An agent checkpoint does not establish line authorship. |

Streams carry version and capability metadata on registration, including client version when known. A CLI run uses its own stream ID and line ordinal. For an imported file retain a stable import ID. For GitHub use repository, object type, native ID and observed revision or normalized state change to reconcile overlapping pages and polls before assigning ordinals. Distinguish a replay from a new delivery with the same text. If identity cannot be recovered, flag possible duplicates and exclude ambiguous usage from totals.

## Vocabulary

| Kind | Data and interpretation |
| --- | --- |
| task.started | repo, base, clean, capture modes, optional initial classification and allowed scope. Repository IDs are local. |
| task.classified | Primary category, taxonomy version, optional tags, complexity at kickoff, brief version, source and confirmation. Preserve earlier classifications. |
| suggestion.decided / suggestion.applied | Suggestion ID, decision or actual later use, template version and authorized experiment link. The analysis output itself remains separate. |
| issue.linked | Opaque local tracker reference, source update time and selected field version. Keep site, issue ID, display key and imported text in protected storage when allowed. |
| requirement.recorded | revision, optional previous revision, criteria IDs, text_ref if retained and reason such as initial, clarification or scope_change. Append revisions. |
| session.started / session.ended | Agent, client version, native session reference and initial state, or terminal outcome. A stop for a turn need not close a session. |
| prompt.submitted | Unique message ID, revision, optional text_ref and origin. Multiple messages can share a turn. |
| turn.started / turn.ended | Requested model if known, optional provider turn ID, or terminal status. Model selection differs from observed service. |
| model.observed / response.recorded | Reported model or route with source, or visible response reference and status. Omit hidden reasoning. |
| tool.started / tool.ended | Call ID, tool category and outcome if available. Retain both attempts and failures. |
| edit.observed | Reported tool ID, opaque file key, operation and status. Proposed and applied changes differ. |
| usage.reported | scope, scope_id, basis, semantics, optional model and nonnegative integer counters. See below. |
| checkpoint.recorded | Local revision label, base, scope completeness and optional patch_ref. Checkpoints can also represent reviewed or delivered trees. |
| check.finished | Named check, target checkpoint, criterion, result and evidence source. A test harness or developer must provide the mapping. |
| intervention.recorded | Developer classification, related event IDs and optional explanation reference. A follow-up prompt alone proves no correction. |
| pr.linked / review.recorded / pr.merged | Repository and PR identity, review ID, state, reviewed SHA and optional text_ref, or confirmed merge result, method if known, head and pre-merge base. |
| capture.gap / link.recorded | Missing capability or interval and reason, or explicit relation between IDs with supporting source. Corrections can supersede prior links. |

A provider's raw names belong in adapter fixtures. Comparable outputs come from normalization. Observations include attributed user statements, such as a developer classifying a correction. Counts and text overlap are derived. Model suggestions and possible misunderstandings belong to separate findings with evidence IDs, producer and version, never to the observation stream.

## Example usage record

```json
{"v":"0.1","id":"e16","task":"orders","session":"s1","turn":"t2","source":"codex","stream":"run2","seq":2,"at":null,"received":"2026-12-01T09:11:00Z","kind":"usage.reported","actor":"system","data":{"scope":"turn","scope_id":"t2","basis":"delta","semantics":"inclusive_io","input":5000,"output":1000}}
```

* Scope is request, turn or session. Basis is a non-overlapping delta or cumulative snapshot. For cumulative counters require a stable series ID, order and baseline. Handle resets as gaps. Do not mix overlapping scopes.
* Semantics identify whether input includes cache reads/writes and output includes reasoning. The example uses inclusive totals. Preserve optional cache_read, cache_write and reasoning counters separately. Unsupported semantics allow raw counters only.
* Prefer explicit links and native IDs. Within each stream preserve sequence. Across streams respect known dependencies, then occurrence or receipt time with a stable ID tie-break. Display uncertain ordering. Never assign a session by nearest timestamp alone.
* Accept additive fields within a major version only through the privacy allowlist. Skip unsupported kinds with a gap. Reject unsupported major versions with a safe diagnostic. Never keep raw rejected payloads.

## Advice boundary

For each analysis run retain a decision time, allowed evidence references, category, template version and separate advisor usage in the analysis store. A later suggestion decision and application can link back to that run. Never reclassify the advisor call as a coding turn. The [next task example](../examples/next-task.json) separates private task details, evidence selection, the approved model input and illustrative output.

## Team boundary

The event stream stays personal by default. A [team contribution](../docs/TEAMS.md) is a separate, minimized projection with its own version and sharing policy. The authenticated server supplies membership identity. It never trusts a tenant ID in an uploaded event. A category or template absent from a historical stream is unknown.

## Example conventions

The [companion file](../examples/orders-evidence.json) stands in for protected content with readable examples and symbolic line keys. Labels B, H1, H2 and M stand in for Git object IDs. All clocks are synthetic. Session s1 spans three wrapped runs. The test runner and human annotations supply evidence that the CLI alone cannot. Production adapters must not emit these fixture shortcuts as real Git or model identifiers.
