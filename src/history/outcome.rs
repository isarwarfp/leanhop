//! An old check is relevant only when it recovered before an approved merge.
use crate::event::Event;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Recovery {
    pub task: String,
    pub pr: u64,
    pub failure: String,
    pub pass: String,
    pub review: String,
    pub merge: String,
}

/// Find one failure/pass pair per task, excluding later regressions and post-merge fixes.
pub(super) fn recovery(rows: &[Event], name: &str) -> Option<Recovery> {
    let mut merges = rows.iter().filter(|e| e.kind == "pr.merged");
    let merge = merges.next()?;
    if merges.next().is_some() || merge.field("head").is_empty() {
        return None;
    }
    let pr = merge.data["pr"].as_u64().filter(|&n| n > 0)?;
    let mut failed = None;
    let mut recovered = None;
    for event in rows
        .iter()
        .filter(|e| e.kind == "check.finished" && e.field("name") == name)
    {
        if event.time() > merge.time() {
            return None;
        }
        match event.field("result") {
            "fail" => {
                failed = Some(event);
                recovered = None;
            }
            "pass" if failed.is_some_and(|f| f.time() < event.time()) => {
                recovered.get_or_insert(event);
            }
            "pass" => {}
            _ => {
                failed = None;
                recovered = None;
            }
        }
    }
    let failure = failed?;
    let pass = recovered?;
    let review = approval(rows, merge)?;
    Some(Recovery {
        task: merge.task.clone(),
        pr,
        failure: failure.id.clone(),
        pass: pass.id.clone(),
        review: review.id.clone(),
        merge: merge.id.clone(),
    })
}

/// A later dismissal supersedes the earlier approval, even with its original timestamp.
fn approval<'a>(rows: &'a [Event], merge: &Event) -> Option<&'a Event> {
    let reviews = || {
        rows.iter()
            .filter(|e| e.kind == "review.recorded" && e.data["pr"] == merge.data["pr"])
    };
    reviews().find(|r| {
        !r.field("review").is_empty()
            && r.field("state") == "APPROVED"
            && r.field("commit") == merge.field("head")
            && r.time() <= merge.time()
            && !reviews().any(|other| {
                other.field("review") == r.field("review")
                    && other.id != r.id
                    && other.received >= r.received
            })
    })
}
