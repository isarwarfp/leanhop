# Validating LeanHop on public projects

This test answers two questions. Can LeanHop reconstruct the published token counts? Does it preserve the distinction between an agent finishing its work and a patch passing evaluation?

## Run the offline check

From a source checkout with Rust and the locked dependencies available, generate an offline report in a new directory.

```sh
cargo test --locked --example replay_public
out="$(mktemp -d)"
cargo run --locked --quiet --example replay_public > "$out/runs.jsonl"
cargo run --locked --quiet --bin leanhop -- report --input "$out/runs.jsonl" -o "$out/runs.html"
```

Open `runs.html` in the printed directory. In **Trajectory**, select the Requests task with 54 requests. The last request used 30,666 tokens. Across the run, 796,672 cached input tokens were included in 957,764 observed tokens. The chart and table make the individual requests visible. The total alone cannot establish waste or monetary cost.

## Where the measurements come from

The public [SWE-bench experiments](https://github.com/SWE-bench/experiments) archive includes [run A](https://github.com/SWE-bench/experiments/tree/40f164d5b8f1d249bf95a6df8b74b577fd8e519d/evaluation/verified/20260217_mini-v2.0.0_gpt-5-mini) and [run B](https://github.com/SWE-bench/experiments/tree/40f164d5b8f1d249bf95a6df8b74b577fd8e519d/evaluation/verified/20260219_mini-v2.0.0_gpt-5-2-codex). We chose the same six issue IDs from both runs before reading their evaluation outcomes. The model names in the replay come from the individual responses. The archive directory for B mentions Codex while the responses report `gpt-5.2-2025-12-11`.

| Issue | A requests | A tokens | A resolved | B requests | B tokens | B resolved |
| --- | ---: | ---: | :---: | ---: | ---: | :---: |
| Astropy 12907 | 12 | 78,269 | Yes | 20 | 272,965 | Yes |
| Django 10097 | 13 | 93,135 | No | 12 | 81,791 | No |
| Requests 1142 | 17 | 147,785 | Yes | 54 | 957,764 | Yes |
| pytest 5262 | 14 | 135,945 | Yes | 21 | 154,793 | Yes |
| Sphinx 10323 | 14 | 128,106 | Yes | 43 | 867,630 | No |
| SymPy 11618 | 9 | 44,281 | No | 35 | 511,204 | Yes |

All 12 runs submitted a patch. The benchmark grader marked eight resolved. The 264 calls account for 3,473,668 tokens. We replay the grader's recorded outcomes. We do not rerun these 12 patches. These are selected examples and provide no basis for ranking models or estimating LeanHop savings.

The [fixture](../tests/public/runs.json) contains only public identifiers, file hashes, outcome flags, call counts and numeric request records. Each record contains the start and end Unix timestamps, input, output, cached input, reasoning and the provider's separate total. The [Rust example](../examples/replay_public.rs) gives LeanHop the input and output counters and reserves the provider total for independent verification. Cached input and reasoning are subsets. The example verifies every request, replays a reversed duplicate stream and checks for false human actions or approvals.

One automated benchmark invocation maps to one turn. No human prompt count can be inferred. The timing window runs from the first request to the last response. Synthetic replay receipt times follow that window. The evaluator's check is attached at the end with an unknown source time. An open delivery status means no merge was supplied. See the check result for the benchmark outcome.

The corpus runs in normal tests without external services. To independently recheck the archived data, run `python3 tests/public/verify_sources.py` with curl and network access. The script compares both SHA-256 digests per run and the extracted fields. It never executes a recorded command or writes raw trajectories into the checkout. See the [Requests trajectory](https://swe-bench-submissions.s3.amazonaws.com/bash-only/20260219_mini-v2.0.0_gpt-5-2-codex/trajs/psf__requests-1142/psf__requests-1142.traj.json) and its [evaluation](https://swe-bench-submissions.s3.amazonaws.com/bash-only/20260219_mini-v2.0.0_gpt-5-2-codex/logs/psf__requests-1142/report.json).

## Repeated prompt suggestions

We passed each distinct public issue description to the offline prompt helper twice. The released v0.1.0 helper added text a second time for four of six issues, totaling 518 extra characters. With the fix, the second pass preserved all six candidates exactly. Five of six issues received a suggestion on the first pass. The complete benchmark prompts already contained instructions and received no additions. Character counts do not measure token savings.

Run `cargo build --locked` and then `python3 tests/public/verify_sources.py --leanhop target/debug/leanhop` to recheck the original issue text in memory. The local rule engine receives the description through standard input. The test verifies preservation and a stable second pass. It never submits a prompt to an AI service.

## A separate test with an actual merge

[semver PR 241](https://github.com/dtolnay/semver/pull/241) contains a regression test followed by the implementation. In a disposable clone, `test_less_than` failed at [35d918d](https://github.com/dtolnay/semver/commit/35d918d334cdecc9725e217f460b90f478b5dabd) and passed at [5742fc2](https://github.com/dtolnay/semver/commit/5742fc2f584dc14b46199d797de65305fe9b5144). Both revisions fail an unrelated parse-error string comparison on Rust 1.85. All 31 tests passed after the fix on Rust 1.52.0, using the project's compiler compatibility settings and a local workaround to link old Rust archives on modern macOS.

The LeanHop CLI started comparison at the merge's first parent, recorded the checks and refreshed the real PR twice. The second refresh inserted no duplicate observations. The merge had no recorded approving review. No agent usage was available. A [regression test](../tests/replay.rs) now requires unknown elapsed time when the merge predates local capture.

## How to measure whether a suggestion actually helps

1. Reserve new public issues with known failing tests. Hide the accepted solution and grader tests from the model. Keep benchmark tasks out of the advice history.
2. Run the original and suggested briefs in separate clean checkouts of the same starting commit. Keep the agent, model version, allowed tools, context, budgets and stopping rules fixed. Randomize order and repeat each pair.
3. Grade both patches against the same hidden tests, existing suite and human acceptance criteria. Record failed, partial and timed-out runs, including any advice cost. Separate developer interventions from automated calls.
4. Report pass and regression rates first. For pairs where both pass, compare total tokens, paid cost where known, elapsed time and developer hops. Report missing data, sample size and uncertainty. Require held-out results before recommending a workflow as more efficient.

This controlled experiment has not yet been run. Neither archived run received LeanHop advice.
