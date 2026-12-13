//! Local, deterministic matching. Prefer a missed suggestion over an interruption.

/// Normalize separators and case so a topic matches complete words or phrases.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Look for a contiguous phrase without matching substrings of unrelated words.
pub fn mentions(draft: &[String], phrase: &str) -> bool {
    let parts = words(phrase);
    !parts.is_empty() && draft.windows(parts.len()).any(|w| w == parts)
}

/// Suppress tips already present in the draft, allowing minor changes in word order.
pub fn covered(draft: &[String], advice: &str) -> bool {
    let terms = words(advice);
    let important: Vec<_> = terms
        .iter()
        .filter(|w| {
            !matches!(
                w.as_str(),
                "a" | "an"
                    | "the"
                    | "is"
                    | "and"
                    | "in"
                    | "to"
                    | "of"
                    | "for"
                    | "that"
                    | "check"
                    | "verify"
                    | "preserve"
                    | "when"
                    | "with"
                    | "after"
            )
        })
        .collect();
    if important.is_empty() {
        return mentions(draft, advice);
    }
    important.iter().filter(|w| draft.contains(w)).count() * 4 >= important.len() * 3
}

/// Avoid intervening in questions, slash commands and reviews.
pub fn actionable(prompt: &str, draft: &[String]) -> bool {
    !prompt.trim_start().starts_with('/')
        && !prompt.contains('?')
        && !prompt.contains("[LeanHop]")
        && !["explain", "why", "review", "discuss"]
            .iter()
            .any(|phrase| mentions(draft, phrase))
        && [
            "add",
            "implement",
            "build",
            "update",
            "fix",
            "test",
            "create",
            "support",
            "export",
            "change",
            "write",
            "resolve",
            "refactor",
            "handle",
            "migrate",
            "retry",
            "correct",
            "run",
        ]
        .iter()
        .any(|phrase| mentions(draft, phrase))
}
