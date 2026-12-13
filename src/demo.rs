//! Deterministic fictional sessions, processed by the same pipeline as local data.
use crate::{parse_stream, Event};
use anyhow::Result;
use chrono::{Duration, TimeZone, Utc};
use serde_json::{json, Value};

/// Build the bundled historical tasks from fictional labels and timing data.
pub fn events() -> Result<Vec<Event>> {
    let mut all = parse_stream(include_bytes!("../examples/orders.jsonl").as_slice())?;
    let evidence: Value = serde_json::from_str(include_str!("../examples/orders-evidence.json"))?;
    for e in &mut all {
        let key = match e.id.as_str() {
            "e2" => "r1",
            "e4" => "p1",
            "e13" => "p2",
            "e21" => "review1",
            "e22" => "r2",
            "e23" => "p3",
            _ => "",
        };
        e.text = evidence["text"][key].as_str().map(String::from);
        if e.kind == "checkpoint.recorded" {
            let keys = evidence["patches"][e.field("revision")]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    use std::fmt::Write;
                    let mut text = String::new();
                    for byte in v.as_str().unwrap().as_bytes() {
                        write!(text, "{byte:02x}").unwrap();
                    }
                    format!("{text:0>64}")
                })
                .collect::<Vec<_>>();
            e.data["keys"] = json!(keys)
        }
    }
    let examples = [
        ("Payment retry handling", "Bug fix", "idempotent_retry"),
        ("Account search", "Feature", "empty_query"),
        ("Tenant cache isolation", "Bug fix", "separate_keys"),
        ("Index order history", "Database", "query_plan"),
        ("Extract billing rules", "Refactor", "invoice_totals"),
        ("Profile validation", "Feature", "missing_name"),
        ("Nightly reconciliation", "Database", "row_count"),
        ("Receipt rendering", "Feature", "currency_format"),
        ("Webhook deduplication", "Bug fix", "duplicate_event"),
        ("Simplify routing", "Refactor", "route_parity"),
        ("Backfill delivery dates", "Database", "missing_date"),
        ("Audit log export", "Data export", "escaped_fields"),
    ];
    for n in 0..31usize {
        let (name, category, check) = examples[n % examples.len()];
        let (agent, model) = [
            ("Codex", "Model A"),
            ("Claude Code", "Model B"),
            ("Cursor", "Unknown"),
            ("Qwen Code", "Model C"),
            ("Codex", "Model B"),
        ][n % 5];
        let id = format!("LH-{} · {name}", 120 + n);
        let mut now = Utc.with_ymd_and_hms(2026, 12, 2, 8, 0, 0).unwrap()
            + Duration::minutes((n as i64 / 3) * 1440 + (n % 3) as i64 * 177);
        let mut seq = 0;
        let mut add = |kind: &str, data: Value, turn: Option<usize>, mins: i64| {
            now += Duration::minutes(mins);
            seq += 1;
            let mut e = Event::new(&id, kind, data);
            e.id = format!("D{n}-{seq}");
            e.stream = format!("s{n}");
            e.seq = seq;
            e.at = Some(now);
            e.received = now;
            e.source = "synthetic".into();
            if turn.is_some() || kind == "session.started" {
                e.session = Some(format!("s{n}"))
            }
            if kind == "prompt.submitted" {
                e.actor = "developer".into()
            }
            e.turn = turn.map(|t| format!("t{t}"));
            all.push(e);
        };
        add(
            "task.started",
            json!({"repo":"storefront","category":category,"brief":if (n+n/12)%2==0{"A"}else{"B"}}),
            None,
            0,
        );
        add("session.started", json!({"agent":agent}), None, 0);
        let count = [3, 2, 1, 4, 2, 3, 1, 2, 2, 4, 1][n % 11];
        for j in 0..count {
            let turn = Some(j);
            add("prompt.submitted", json!({"origin":"developer"}), turn, 1);
            add("turn.started", json!({}), turn, 0);
            if model != "Unknown" {
                add("model.observed", json!({"model":model}), turn, 0)
            }
            add(
                "tool.ended",
                json!({"outcome":"completed","category":"test"}),
                turn,
                1,
            );
            if !(n % 9 == 2 && j == 0) {
                add(
                    "usage.reported",
                    json!({
                        "input": 1300 + (n * 647 + j * 731) % 4100,
                        "output": 430 + (n * 327 + j * 53) % 930,
                        "scope": "turn",
                        "scope_id": format!("t{j}"),
                        "semantics": "inclusive_io",
                        "basis": "delta"
                    }),
                    turn,
                    0,
                )
            }
            add(
                "turn.ended",
                json!({"status":if n%13==3&&j+1==count{"failed"}else{"completed"}}),
                turn,
                (2 + (n + j) % 8) as i64,
            );
            let fail = j + 1 < count && (n + j) % 2 == 0 || n % 13 == 3;
            add(
                "check.finished",
                json!({"name":check,"result":if fail{"fail"}else{"pass"}}),
                None,
                1,
            );
            if fail && j + 1 < count {
                add(
                    "intervention.recorded",
                    json!({"classification":"correction"}),
                    None,
                    0,
                )
            }
        }
        if n % 13 != 3 && n % 10 != 5 {
            add("pr.linked", json!({"pr":n+150}), None, 3);
            if n % 8 != 4 {
                add(
                    "review.recorded",
                    json!({"state":"APPROVED","commit":"H","pr":n+150,"review":"R"}),
                    None,
                    16 + (n * 31 % 107) as i64,
                );
                add(
                    "pr.merged",
                    json!({"head":"H","result":"M","pr":n+150}),
                    None,
                    3,
                )
            }
        }
    }
    Ok(all)
}
