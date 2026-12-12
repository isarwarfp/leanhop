# How to read the report

The [current replay code](../src/report.rs) counts complete turn totals or non-overlapping request deltas, with verified input semantics. Other scopes and cumulative counters remain unknown. Text distance in the GitHub connector is restricted to regular merges with a matching first parent.

Proposed calculation rules, version 0.1. The [worked example](../examples/orders-report.html) uses the [event stream](../examples/orders.jsonl) and [symbolic evidence](../examples/orders-evidence.json). It shows the report a developer could request with private text and code comparison enabled.

## Hops and quality

A **hop** is one observed developer-initiated turn on a task. Count the initial turn as one. A tool call, subagent, API retry or queued message within the same turn does not start another hop. Match developer submissions to turn starts before counting. For partial captures, report observed hops and label coverage. A handoff between agents need not be a new hop unless a developer starts another turn.

The orders example has three hops. One follow-up corrects the implementation and one addresses new scope. Preserve both in total effort. Keep scope changes separate from corrections when judging a prompt.

Compare completion, agreed checks and review outcomes first. Record advisor usage separately. When counters are comparable, total workflow tokens equal agent tokens plus all advisor calls. For example, 9,000 agent tokens plus 1,200 advisor tokens exceed an unassisted 10,000-token run by 200 even if a hop was saved. Missing usage precludes a savings claim.

## Time, iterations and usage

A merge imported from an older project can predate the local task start. The report retains the historical merge time and returns `null` for elapsed seconds in this case. Equal timestamps still give zero seconds.

* Count distinct developer submissions, turns, tool calls, named test attempts and developer-confirmed corrections separately. An iteration can be useful exploration. A repeated edit alone cannot establish waste.
* Report wall time from task start to confirmed merge, or label the last observed boundary for an unfinished task. Show the union of complete turn intervals separately. Never equate elapsed time with human labor or inference time. Flag gaps and clock inversions.
* Group usage by the finest non-overlapping scope with verified coverage. Select one authoritative stream. Prefer complete request records, otherwise use a covering turn total once. Keep a session-only total unallocated. Never spread it across prompts or files. If incomplete, report a known subtotal, coverage and unknown intervals.
* For inclusive counters, total = input + output. For verified disjoint cache categories, include cache reads and writes exactly once. Never add nested reasoning or cache subsets twice. Cumulative deltas require consecutive compatible readings and a known baseline. Do not infer price, latency or efficiency from a token count.
* Group by reported model when the usage record or verified request link supports it. Keep requested models, unresolved routes and unknowns distinct. A turn total includes context, tools and responses. It is not the length of the prompt.

## Two comparisons with Git

1. **Reviewed** — identify a submitted approval and its commit. Inspect subsequent reviews, dismissals and later pushes. Show observed approval of that revision only. A stale or incomplete review history cannot establish final-head approval or policy compliance.
2. **Delivered** — require confirmed merge and the actual change introduced on the target branch. For a verified ordinary merge compare the merge commit with its first parent. For verified squash compare the squash commit with its parent. After rebase require the full landed range, including the parent before its first commit. A single last commit is insufficient. With ambiguous boundaries show the reviewed comparison only, if available.
3. **Comparable scope** — use the same path selection and diff algorithm for all patches. Compare each checkpoint against the clean task baseline, the reviewed head against its verified PR merge base, and the delivered result against its pre-merge base. For v1 withhold numeric comparison if bases differ, paths are ambiguous, unrelated changes are mixed in, or snapshots are missing or partial. Report reasons, excluded binaries and ignored files. Do not compare with today's branch tip.

## A reproducible measure of textual distance

For each eligible net patch, form a multiset of nonblank changed lines keyed by a task-specific keyed digest of relative path, addition/deletion sign and line bytes. Normalize line endings only. Preserve duplicates and ignore hunk offsets. Use the same key and rules across checkpoints. This reduces raw code retention. It still reveals equality and change patterns.

For checkpoint A and target D, count shared occurrences by summing the smaller count for each key. The union size is |A| + |D| − shared. **Text distance = 1 − shared / union**. Show both counts. If the union is empty report no changes. Count checkpoint-only and target-only lines separately. Formatting, moved code, renames and alternative implementations limit interpretation. Net snapshots miss work between captures. No percentage describes semantic drift or wasted tokens.

| Attempt | Keys in checkpoint | Shared with M | Union | Text distance |
| --- | --- | ---: | ---: | ---: |
| 1 | header, loop, naive, return | 3 | 7 | 57.1% |
| 2 | header, loop, writer, return, test | 5 | 6 | 16.7% |
| 3 | header, loop, writer, return, test, filter | 6 | 6 | 0% |

Here the approved H2 and landed M patches match. The filter arrived in revision 2 after review. Attempt 2 passes the original check despite its remaining distance from M. Only the naive line disappears between attempts 1 and 2. That is one observed removal, with no inference about the time it took.

## Requirement evidence and recommendations

For each criterion and checkpoint show the latest linked pass, fail, conflict or unknown. Do not carry a pass across changed code without fresh evidence. Mark criteria introduced later as out of scope for earlier attempts. A test verifies only what it covers. Merge does not certify every requirement.

In the example, usage is 3,000 + 6,000 + 1,000 = 10,000 observed tokens. The second turn represents 60% of measured volume. The evidence supports suggesting an example with a comma at kickoff. It cannot establish that the 6,000 tokens were avoidable. The later filter belongs in a scope-change note. A future model should ask whether cancelled orders belong in the export, rather than silently inserting that later decision into the original requirement.
