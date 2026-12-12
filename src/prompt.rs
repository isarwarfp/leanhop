//! Offline prompt suggestions. No model call, file access or persistence.
use serde::{Deserialize, Serialize};

/// Aggregated outcomes for an explicitly selected repository and category.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
pub struct History {
    pub merged: u64,
    pub with_failed_check: u64,
    pub with_scope_change: u64,
}

/// A candidate for review. The user's wording always comes first.
#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub category: String,
    pub candidate: String,
    pub additions: Vec<String>,
    pub history: History,
}

fn contains(words: &str, terms: &[&str]) -> bool {
    words
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| terms.contains(&word))
}

/// A conservative English-language hint. The caller can supply a category instead.
pub fn category(prompt: &str) -> &'static str {
    let words = prompt.to_lowercase();
    if contains(
        &words,
        &["bug", "fix", "crash", "broken", "fails", "regression"],
    ) {
        "bug_fix"
    } else if contains(&words, &["refactor", "restructure", "rename"]) {
        "refactor"
    } else if contains(&words, &["csv", "export", "import"]) {
        "data_export"
    } else if contains(&words, &["database", "migration", "schema", "postgres"]) {
        "database"
    } else if contains(
        &words,
        &["performance", "speed", "faster", "optimize", "optimise"],
    ) {
        "performance"
    } else if contains(&words, &["feature", "add", "build", "implement", "create"]) {
        "feature"
    } else {
        "general"
    }
}

fn acceptance_check(category: &str, lower: &str) -> &'static str {
    match category {
        "bug_fix" => {
            "Reproduce the failure first. Add a regression test that fails before the fix \
             and passes afterwards."
        }
        "refactor" => {
            "Capture existing behavior with a focused test, then rerun it after the refactor."
        }
        "data_export" if contains(lower, &["csv"]) => {
            "Check a CSV round trip with commas, quotes and empty fields."
        }
        "data_export" => {
            "Verify a round trip with empty fields and identifiers that start with zero."
        }
        "database" => {
            "Exercise the migration on disposable data and verify the existing records still load."
        }
        "performance" => {
            "Measure the same workload before and after the change and confirm the results still match."
        }
        _ => "Confirm the expected result with one concrete example and a focused check.",
    }
}

/// Suggest a short extension to a coding request. Original requirements stay intact.
/// Advice is heuristic. No text from earlier prompts is interpolated.
pub fn suggest(prompt: &str, category: &str, history: History) -> Suggestion {
    let lower = prompt.to_lowercase();
    let mut additions = Vec::new();
    let tests = contains(
        &lower,
        &[
            "test",
            "tests",
            "testing",
            "verify",
            "validation",
            "checks",
            "regression",
            "benchmark",
        ],
    );
    let scope = contains(
        &lower,
        &[
            "scope",
            "only",
            "exclude",
            "preserve",
            "unchanged",
            "constraints",
            "without",
        ],
    );
    // A proposed brief may return through a hook or another editor. A rule's
    // wording need not contain any of the keywords that initially triggered it.
    let check = acceptance_check(category, &lower);
    if !tests && !prompt.contains(check) {
        if history.with_failed_check > 0 && category != "bug_fix" {
            additions.push(format!(
                "Start with the acceptance check before editing. {check}"
            ));
        } else {
            additions.push(check.to_owned());
        }
    }
    if !scope {
        let line = if history.with_scope_change > 0 {
            "Confirm which cases are included before editing. Treat new requirements as a separate step."
        } else if category == "refactor" {
            "Keep the public API and behavior unchanged unless a change is explicitly requested."
        } else {
            "Keep the change focused on the request. Ask about ambiguous behavior before broadening it."
        };
        if !prompt.contains(line) {
            additions.push(line.to_owned());
        }
    }
    let candidate = if additions.is_empty() {
        prompt.to_string()
    } else {
        format!("{prompt}\n\n{}", additions.join(" "))
    };
    Suggestion {
        category: category.into(),
        candidate,
        additions,
        history,
    }
}

/// Automatic hooks should stay quiet during ordinary conversation, host commands
/// and explicit planning questions. Never promote user content to system context.
pub fn hook(prompt: &str) -> Option<String> {
    let prompt = prompt.trim();
    let lower = prompt.to_lowercase();
    let cat = category(prompt);
    if cat == "general"
        || prompt.starts_with('/')
        || prompt.ends_with('?')
        || lower.starts_with("how ")
        || lower.starts_with("why ")
        || contains(
            &lower,
            &["explain", "discuss", "review", "suggest", "plan", "leanhop"],
        )
    {
        return None;
    }
    let draft = suggest(prompt, cat, History::default());
    let tip = draft.additions.first()?;
    Some(format!("LeanHop suggests this addition. {tip}"))
}
