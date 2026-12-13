# LeanHop releases

## 0.2.0

**Breaking changes to the CLI and Rust API.** This release connects evidence from one delivered task to a reviewed suggestion for the next one.

### What's new

- Record iteration boundaries, recover supported uncommitted changes from an encrypted vault and reuse Git commits without copying the repository. Replay a historical revision without inventing a prompt or duration.
- Verify a GitHub merge against the expected PR head and the actual landed commit. A local acceptance is a separate outcome. Rechecking the same merge does not trigger a second automatic model call.
- Inspect a separate case conclusion in HTML, JSON or the optional local PostgreSQL index. Compare correction work, reported usage, analysis overhead, elapsed time and patch differences. Test a proposed improvement with matched runs.
- Preview a task-specific check or reviewed project lesson. Release it to a compatible coding agent only after exact approval. An optional post-delivery model can suggest changes to the starting prompt, requirements and execution order.

### Upgrade from 0.1.0

Back up existing databases, exports and keys. Keep the [0.1.0 instructions](https://github.com/isarwarfp/leanhop/tree/v0.1.0) available for workflows that still depend on the older binary. Replace existing editor commands and restart running MCP processes after upgrading.

| Previous workflow | In 0.2.0 |
| --- | --- |
| `leanhop demo` | `leanhop report --demo -o demo.html`, then open the file in a browser. |
| `suggest`, `connect` or MCP `suggest_prompt` | Preview with `assist --task task.json`. Configure [approved context](docs/CONNECT.md) through `get_task_context` or the prompt hook. Existing hook settings do not grant approval. |
| `start`, `capture`, `analyze` or raw provider logs | Start a new [recording](docs/TRACKING.md) with a clean checkout, task file and vault. The recorder expects LeanHop observations or a supported Claude Code hook payload. Native provider logs require translation. |
| `pr` and `advise` | Use `conclude` for GitHub delivery and `optimize` for an explicit new review. The previous advisor profiles are gone. |
| Database required for capture | Local vaults work independently. [Existing normalized 0.1 event exports and compatible local event tables](docs/REPORTING.md#with-existing-data) remain readable. Event schema 0.1 is separate from application version 0.2.0. There is no automatic conversion to encrypted vaults. |
| Jira connector, team server and shared statistics | Removed. Provide a reviewed task file. Local PostgreSQL indexing does not provide multi-user access controls. |
| Rust `Store`, provider adapters or `full` feature | Review the [public API](src/lib.rs). The default features are `cli` and `postgres`. Use `--no-default-features` for the library without those features. |

### Validation limits

The automated suite exercises disposable Git repositories, PostgreSQL, model responses from a local test fixture and replayed GitHub responses. A read-only check of [LeanHop PR #1](https://github.com/isarwarfp/leanhop/pull/1) verified the merge path. Original prompts and usage were unavailable for that historical replay. These checks do not validate model advice, savings or end-to-end live capture for every editor.

See [the current integration limits](README.md#what-connects-today) and [verification commands](tests/README.md).
