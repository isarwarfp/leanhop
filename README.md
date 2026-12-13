# LeanHop

**Find out why a coding task took three prompts, then give your agent a better starting point next time.**

LeanHop is a local Rust CLI and library for developers who use AI coding agents. It connects the prompts, edits, test results and token counts you record to the code you accept or merge. You can see where a correction took time, which requirements arrived later and what to try on a similar task.

[Try the offline demo](#try-it-in-two-commands) · [Record a real task](docs/TRACKING.md) · [Connect an agent](docs/CONNECT.md) · [Upgrade from 0.1](CHANGELOG.md)

## A concrete example

You ask for a CSV export. A test fails because `Lee, Sam` becomes two columns. You ask the agent to use the existing CSV writer. Later, someone asks to exclude cancelled orders.

In the fictional demo, the CSV correction took **6,000 of 10,000 tokens**. The last 1,000 tokens went toward the new requirement. For the next export, try giving the agent the comma example and pointing it to the existing writer before it edits code. Run the same checks to see whether that actually helps.

![Fictional LeanHop report showing three turns, the CSV correction, a scope change and a suggested test for the next task](docs/trajectory.png)

## Install LeanHop 0.2.0

Choose one method. The demo needs no database, AI account or repository access.

```sh
brew install isarwarfp/tap/leanhop
```

Already installed through Homebrew? Run `brew update` and `brew upgrade isarwarfp/tap/leanhop`. Check that `leanhop --version` prints `leanhop 0.2.0` before using the commands below.

[GitHub Releases](https://github.com/isarwarfp/leanhop/releases/tag/v0.2.0) provides Apple Silicon macOS and x86-64 Linux archives, SHA-256 checksums and a standalone sample dashboard. The macOS binary is not notarized. To build from source with Rust 1.85 or newer, run

```sh
cargo install --locked --git https://github.com/isarwarfp/leanhop.git --tag v0.2.0 leanhop
```

## Try it in two commands

```sh
leanhop report --demo -o demo.html
leanhop assist --demo
```

1. Open `demo.html` in your browser. Select the correction in **Trajectory**, then expand **Compare all turns** in **Case conclusion**. Use **Compare** to see how a failed comparison affects the results. Choose a new output filename on repeat runs.
2. Read the terminal preview for a *new* supplier export. It draws on the [supplier task](examples/suppliers.json), the [earlier order export](examples/orders.jsonl) and a [reviewed project note](examples/memory.json). It suggests keeping leading zeros, testing a comma in a name and checking the existing writer. Nothing is sent to a model.

To see what happens when the new request conflicts with that history, try

```sh
printf '%s' 'Export suppliers as JSON only.' | leanhop assist --demo
```

LeanHop explains why it withheld the CSV suggestions. Use `leanhop assist --demo --confirm` for an interactive preview.

## Where it helps on a real task

| Stage | What you do | What LeanHop gives you |
| --- | --- | --- |
| Before the first prompt | Put the goal, acceptance criteria and check descriptions in a [task file](docs/CONTEXT.md). | A short preview of relevant checks, even with no previous tasks. |
| During each iteration | Connect a [recorder](docs/TRACKING.md#bring-your-own-coding-agent) and supply the events your tool observes. Label a correction or scope change when you know which it is. | A timeline of turns, checkpoints, checks, durations and reported usage. In changes or full mode you can recover captured drafts overwritten before commit. |
| At delivery | Choose [local acceptance](docs/TRACKING.md#local-acceptance) or [GitHub merge verification](docs/TRACKING.md#conclude-on-a-github-merge) for this vault. | A [case conclusion](docs/REPORTING.md#case-conclusion) with coding and analysis tokens, correction time and changed lines compared with the delivered patch. |
| After delivery | Review the suggested steps. Optionally [ask a model](docs/TRACKING.md#configure-the-analysis-model) to review the evidence. | A proposed improvement to the prompt, requirements or order of work. Review each lesson before reuse. |
| On the next similar task | Supply reviewed notes or eligible history. Compare two [matched runs](docs/REPORTING.md#compare-two-prompts-on-the-same-work) with the same checks. | A way to test whether a change reduced tokens while preserving passing results. |

For a first task, copy [the example brief](examples/suppliers.json) into a trusted location, replace the example values and remove the sample `started_at` unless you know the real start time. Preview your own request with `leanhop assist --task task.json`. This alone does not start recording.

## What connects today

| Tool | Available in 0.2 | Still manual or missing |
| --- | --- | --- |
| Claude Code | [Opt-in recording hook](docs/TRACKING.md#optional-claude-code-bridge) for prompts, edit checkpoints and turn endings. | The hook cannot supply model identity or token counts. |
| Codex, Cursor, Qwen and other clients | CLI preview, approved context through compatible stdio MCP clients, and a common JSON Lines recording format. | Recording needs a bridge that supplies events and actual usage. There is no universal background recorder or inline typing assistant. |
| GitHub | The foreground `conclude --watch` command checks a pinned PR every minute through the authenticated GitHub CLI. | Start the watcher yourself. Approval alone does not finalize work. A changed head requires a new check. |
| Jira or another issue tracker | Copy selected requirements into the task file. | No automatic issue import or synchronization. |

### What stays private

- Each recording uses a local encrypted vault outside your Git checkout. **Metadata is the default.** Choose `changes` to retain supported patches or `full` to also keep supplied task and conversation text. Keep the key separately. Local HTML exports are readable files.
- During development, MCP and the prompt hook return context only for a matching [human approval](docs/CONNECT.md). Matching can miss conflicts. The current request takes priority.
- After delivery, rules work offline. A model call requires `--model`. Its default input is summary evidence, including check names. `--with-text` adds bounded private excerpts only for a full vault and a loopback model. PostgreSQL indexing and encrypted S3 uploads are [separate choices](docs/TRACKING.md#optional-backends).

### What the numbers can tell you

A changed line can reflect a bug fix, formatting or a new requirement. Patch distance measures text differences. It cannot establish that the agent misunderstood the task. Missing usage stays unknown. Correction tokens are a place to investigate, and savings require a comparison. LeanHop has no validated general savings rate, automatic model training or shared industry benchmark.

## Rust library and development

```sh
cargo add leanhop --git https://github.com/isarwarfp/leanhop.git --tag v0.2.0 --no-default-features
```

See the [library example](src/lib.rs) for `Assistant::assist`. The library also exposes `tracking::Run` and `reconstruct`. From a checkout, use `cargo run --locked -- report --demo -o demo.html` or [run the test suite](tests/README.md).

[Apache License 2.0](LICENSE) · [Imran Sarwar](https://github.com/isarwarfp) and LeanHop contributors
