//! Resolve observations in event order. Timing alone cannot establish causation.
use crate::Event;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) enum Change<'a> {
    Correction(&'a str),
    Scope(&'a str),
    Mixed,
    AfterCorrection,
    Unclassified,
}

pub(super) struct Prompt<'a> {
    pub id: &'a str,
    pub change: Change<'a>,
}

#[derive(Default)]
pub(super) struct Evidence<'a> {
    pub prompts: BTreeMap<(&'a str, &'a str), Prompt<'a>>,
    pub scope_changed: bool,
    pub failing: BTreeMap<&'a str, &'a str>,
    pub first_recovery: Option<Recovery<'a>>,
}

pub(super) struct Recovery<'a> {
    pub name: &'a str,
    pub failure: &'a str,
    pub pass: &'a str,
}

impl<'a> Evidence<'a> {
    /// Gather task evidence in order without inferring correction links from timing alone.
    pub fn collect(events: &'a [Event]) -> Self {
        let mut evidence = Self::default();
        let mut links = Links::default();
        for event in events {
            match event.kind.as_str() {
                "requirement.recorded" if event.field("reason") == "scope_change" => {
                    evidence.scope_changed = true;
                    if let Some(revision) = event.data["revision"].as_u64() {
                        links.revisions.insert(revision, &event.id);
                    }
                }
                "intervention.recorded" if event.field("classification") == "correction" => {
                    links.record_correction(event);
                }
                "check.finished" if !event.field("name").is_empty() => evidence.check(event),
                "prompt.submitted" => {
                    let Some(key) = event.session.as_deref().zip(event.turn.as_deref()) else {
                        continue;
                    };
                    let change = links.classify(event);
                    evidence.scope_changed |= matches!(change, Change::Scope(_) | Change::Mixed);
                    evidence.prompts.insert(
                        key,
                        Prompt {
                            id: &event.id,
                            change,
                        },
                    );
                }
                _ => {}
            }
        }
        evidence
    }

    /// Track the most recent test outcome and any observed recovery.
    fn check(&mut self, event: &'a Event) {
        let name = event.field("name");
        match event.field("result") {
            "fail" => {
                self.failing.insert(name, &event.id);
            }
            "pass" => {
                if let Some(failure) = self.failing.remove(name) {
                    self.first_recovery.get_or_insert(Recovery {
                        name,
                        failure,
                        pass: &event.id,
                    });
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Links<'a> {
    corrections: BTreeMap<&'a str, &'a str>,
    revisions: BTreeMap<u64, &'a str>,
    after_correction: bool,
}

impl<'a> Links<'a> {
    /// Remember a correction and the evidence it references.
    fn record_correction(&mut self, note: &'a Event) {
        self.after_correction = true;
        self.corrections.insert(&note.id, &note.id);
        for id in &note.refs {
            self.corrections.insert(id, &note.id);
        }
    }

    /// Distinguish a requirement revision from an explicitly linked correction.
    fn classify(&mut self, prompt: &'a Event) -> Change<'a> {
        // Either the note points to this prompt, or the prompt names the note.
        let linked = self
            .corrections
            .get(prompt.id.as_str())
            .copied()
            .or_else(|| {
                prompt.refs.iter().find_map(|id| {
                    self.corrections
                        .get(id.as_str())
                        .copied()
                        .filter(|&note| note == id)
                })
            });
        let revision = prompt.data["revision"]
            .as_u64()
            .and_then(|r| self.revisions.remove(&r));
        let declared = prompt.field("classification");
        let correction = linked.is_some() || declared == "correction";
        let revised = revision.is_some() || declared == "scope_change";
        let after_note = std::mem::take(&mut self.after_correction);
        match (correction, revised) {
            (true, true) => Change::Mixed,
            (true, false) => Change::Correction(linked.unwrap_or(&prompt.id)),
            (false, true) => Change::Scope(revision.unwrap_or(&prompt.id)),
            _ if after_note => Change::AfterCorrection,
            _ => Change::Unclassified,
        }
    }
}
