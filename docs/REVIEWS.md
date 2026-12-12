# LeanHop 0.1 review log

Ten sequential passes on the first implementation. Each pass examined a different failure mode. All figures in the HTML demonstration are synthetic.

| Pass | Finding and change | Verification |
| --- | --- | --- |
| 1 · Visual clarity | Chart scaling rounded a roughly 40k peak up to 80k. Tightened the scale, added per-turn input and output numbers, improved focus on metric switches and corrected singular labels. | Chrome at 1440, 1024, 390 and 320 px. Verified tooltips, navigation, details and CSV download. |
| 2 · Accounting | Turn totals alone omitted the advisor's cost. Added separately reported observed, advisor and complete workflow counts. Unknown coverage no longer appears as zero in the usage breakdown. | [Replay tests](../tests/replay.rs) distinguish unavailable, partial, zero and cached usage and cover 10,000 + 1,200 tokens. |
| 3 · Persistence | Two competing starts could overwrite the effective baseline. Added PostgreSQL uniqueness constraints for starts and requirement revisions. | [Database tests](../tests/postgres.rs) reproduced the conflict, then verified replay, rollback, protected content and tombstones on PostgreSQL 16. |
| 4 · Agent boundaries | A second terminal record could silently contaminate the same turn. Reject ambiguous imports and remove LeanHop environment secrets from the Codex child. | [Adapter fixtures](../tests/adapters.rs) and CLI subprocess assertions. |
| 5 · Delivery evidence | Two missing PR IDs compared equal. Require a real review and PR identity, matching head, compatible baseline and current review state. | [Delivery tests](../tests/delivery.rs) cover stale approvals, dismissals, duplicates, empty patches and a real disposable Git repository. |
| 6 · Advisor | An unsupported guarantee passed the structural checks. Added common claim screening, response size bounds and a reported output cap check. | [Advisor tests](../tests/advisor.rs) check evidence cutoff, invented references, destination restrictions and a local mock Chat Completions exchange. Language screening is heuristic. |
| 7 · Teams | A separate summary calculator could publish a total despite incomplete coverage. Reused the workflow total, including advisor overhead. | Three active members, a second team, invitation replay, conflicting work aliases, suppression and revocation on PostgreSQL. |
| 8 · Comparison | Aggregate totals obscured differences in work mix. Added grouped brief comparisons with coverage, checks, hops and feedback. Sorted variants together and tightened narrow-screen navigation. | Exercised Compare and other tabs at all four widths. Reviewed the comparison layout and added width and content assertions. |
| 9 · End-to-end capture | Repeated PR refreshes differed on missing versus null fields. Normalize before comparing. Exclude replay duration from execution time. Consolidated hash formatting after strict lint checks. | [CLI test](../tests/cli.rs) with PostgreSQL and mock Codex and GitHub executables covers nonzero exit, recovery, duplicate refresh, exports and deletion. |
| 10 · Release and reproducibility | Documentation still described a design-only project. Replaced the entry points, separated target design from shipped behavior, pinned build dependencies and made browser screenshots use a temporary directory. | Fresh build, full integration suite, Clippy, formatting, local link checks and [browser test](../tests/browser/dashboard.cjs). |

## Remaining limits

No live Jira, GitHub, coding-agent or hosted model credentials were used for this review. A passing fixture is evidence about the parser only. The team service is a local pilot. Reports are offline snapshots, the CLI buffers a turn before writing and no background capture or automatic recovery queue runs. See the [roadmap](../ROADMAP.md).
