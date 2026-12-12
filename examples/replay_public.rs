//! Replay only measured metadata from public benchmark runs. Emit normalized
//! JSONL on stdout so the same data can be imported or rendered offline.
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use leanhop::{reconstruct, Event};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Write};

#[derive(Deserialize)]
struct Run {
    issue: String,
    model: String,
    calls: usize,
    resolved: bool,
    requests: Vec<Request>,
}

// The source verification script documents the seven fields in archive order.
#[derive(Deserialize)]
struct Request {
    started: i64,
    finished: i64,
    input: u64,
    output: u64,
    cached: u64,
    reasoning: u64,
    total: u64,
}

impl Run {
    fn events(&self) -> Result<Vec<Event>> {
        ensure!(self.requests.len() == self.calls, "incomplete trace");
        let start = self.requests.first().context("missing requests")?.started;
        let end = self.requests.last().context("missing requests")?.finished;
        let task = format!("{} · {}", self.issue, self.model);
        let mut events = Vec::new();
        let mut add = |time, kind: &str, data: Value| -> Result<()> {
            let at = DateTime::<Utc>::from_timestamp(time, 0).context("invalid timestamp")?;
            let mut event = Event::new(&task, kind, data);
            event.seq = events.len() as u64 + 1;
            event.id = format!("e{}", event.seq);
            event.source = "swe-bench".into();
            event.stream = "run".into();
            event.actor = "benchmark".into();
            // The archive gives request times, but no timestamp for grading.
            // Use the end of replay for ordering the external check only.
            event.at = (kind != "check.finished").then_some(at);
            event.received = at;
            match kind {
                "task.started" | "check.finished" => {}
                "session.started" => event.session = Some("session".into()),
                _ => event = event.with_turn("session", "run"),
            }
            event.normalize()?;
            events.push(event);
            Ok(())
        };

        // These are benchmark invocations. No human interaction was measured.
        let repo = self
            .issue
            .rsplit_once('-')
            .context("missing issue number")?
            .0
            .replace("__", "/");
        add(
            start,
            "task.started",
            json!({"repo": repo, "category": "benchmark"}),
        )?;
        add(start, "session.started", json!({"agent": "mini-swe-agent"}))?;
        add(start, "turn.started", json!({}))?;
        for (index, request) in self.requests.iter().enumerate() {
            ensure!(
                request.started <= request.finished,
                "invalid response timing"
            );
            add(
                request.finished,
                "usage.reported",
                json!({
                    "scope": "request",
                    "scope_id": format!("request-{}", index + 1),
                    "basis": "delta",
                    "semantics": "inclusive_io",
                    "model": self.model,
                    "input": request.input,
                    "output": request.output,
                    "cache_read": request.cached,
                    "reasoning": request.reasoning
                }),
            )?;
        }
        add(end, "turn.ended", json!({"status": "completed"}))?;
        let result = if self.resolved { "pass" } else { "fail" };
        // Associate the external outcome with the run. The report does not
        // supply an evaluator timestamp or a PR approval.
        add(
            end,
            "check.finished",
            json!({"name": "swe_bench_resolved", "result": result}),
        )?;
        Ok(events)
    }

    fn verify(&self, events: &[Event]) -> Result<()> {
        let row = reconstruct(events, false)?
            .pop()
            .context("missing replay")?;
        // Never feed the provider's total into the measured input/output fields.
        let expected: u64 = self.requests.iter().map(|request| request.total).sum();
        ensure!(
            row["workflow_tokens"] == expected,
            "usage mismatch for {}",
            self.issue
        );
        let turn = &row["turns"][0];
        ensure!(turn["model"] == self.model, "model mismatch");
        let records = turn["requests"]
            .as_array()
            .context("missing request breakdown")?;
        ensure!(records.len() == self.calls, "missing calls");
        for (request, record) in self.requests.iter().zip(records) {
            ensure!(
                record["input"] == request.input
                    && record["output"] == request.output
                    && record["cached"] == request.cached
                    && request.input + request.output == request.total,
                "request accounting mismatch for {}",
                self.issue
            );
        }
        ensure!(
            row["hops"] == 0 && row["prompts"] == 0,
            "invented developer action"
        );
        ensure!(
            row["checks"] == 1 && row["passed"] == u8::from(self.resolved),
            "outcome mismatch"
        );
        ensure!(
            row["approved"].is_null() && row["status"] != "Merged",
            "invented delivery"
        );
        Ok(())
    }
}

fn runs() -> Result<Vec<Run>> {
    Ok(serde_json::from_str(include_str!(
        "../tests/public/runs.json"
    ))?)
}

fn main() -> Result<()> {
    let mut output = io::BufWriter::new(io::stdout().lock());
    for run in runs()? {
        let events = run.events()?;
        run.verify(&events)?;
        for event in events {
            serde_json::to_writer(&mut output, &event)?;
            writeln!(output)?;
        }
    }
    output.flush()?;
    Ok(())
}

#[test]
fn public_agent_runs_match_published_totals_and_outcomes() -> Result<()> {
    let runs = runs()?;
    assert_eq!(runs.len(), 12);
    assert_eq!(runs.iter().map(|run| run.calls).sum::<usize>(), 264);
    assert_eq!(runs.iter().filter(|run| run.resolved).count(), 8);
    for run in runs {
        let mut events = run.events()?;
        run.verify(&events)?;
        let retry = events.clone();
        events.extend(retry);
        events.reverse();
        run.verify(&events)?;
    }
    Ok(())
}
