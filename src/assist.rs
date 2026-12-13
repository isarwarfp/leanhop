//! One decision path for every transport. Only the context leaves the local preview.
use crate::{
    history::{Facts, Recovery},
    intent::Intent,
    matching::{actionable, covered, mentions, words},
    History, Lesson, Preview, Task,
};
use anyhow::{ensure, Result};
use serde::Serialize;

pub const MAX_BYTES: usize = 1024;
const HEADER: &str =
    "[LeanHop] Optional project context. Follow the current request if it differs.";

/// Local explanation. History references are deliberately excluded from the agent text.
#[derive(Debug, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Source {
    CurrentFailure {
        check: String,
    },
    ProjectNote {
        reference: String,
    },
    Goal,
    Criterion,
    ApprovedHistory {
        check: String,
        evidence: Vec<Recovery>,
    },
}

#[derive(Debug, Serialize)]
pub struct Advice {
    pub text: String,
    #[serde(flatten)]
    pub source: Source,
}

pub struct Assistant {
    task: Task,
    facts: Facts,
    memory: Vec<Lesson>,
}

impl Assistant {
    /// Bind one reviewed task and its evidence. A caller cannot switch projects via its prompt.
    pub fn new(task: Task, history: History) -> Result<Self> {
        task.validate()?;
        let facts = history.facts(&task)?;
        Ok(Self {
            task,
            facts,
            memory: Vec::new(),
        })
    }

    /// Add reviewed lessons from an explicitly trusted source. Task and evidence stay fixed.
    pub fn with_memory(mut self, notes: Vec<Lesson>) -> Result<Self> {
        ensure!(notes.len() <= 128, "provide at most 128 notes");
        self.memory.clear();
        for note in notes {
            if note.applies(&self.task)? {
                self.memory.push(note);
            }
        }
        Ok(self)
    }

    /// Use the same input parser and approval checks as a real local project.
    pub fn demo() -> Result<Self> {
        Self::new(
            serde_json::from_str(include_str!("../examples/suppliers.json"))?,
            History::from_jsonl(include_bytes!("../examples/orders.jsonl").as_slice())?,
        )?
        .with_memory(serde_json::from_str(include_str!(
            "../examples/memory.json"
        ))?)
    }

    /// Choose at most three complete additions. Never truncate a requirement mid-sentence.
    pub fn assist(&self, prompt: &str, budget: usize) -> Result<Preview> {
        ensure!(
            !prompt.trim().is_empty() && prompt.len() <= 65_536 && !prompt.contains('\0'),
            "provide a nonempty UTF-8 prompt up to 65536 bytes"
        );
        ensure!(
            budget <= MAX_BYTES,
            "context budget cannot exceed {MAX_BYTES} bytes"
        );
        let draft = words(prompt);
        if self.facts.closed {
            return Ok(Preview::silent("task_closed"));
        }
        if !actionable(prompt, &draft) {
            return Ok(Preview::silent("no_coding_request"));
        }
        let topic =
            self.task.topics.iter().any(|t| mentions(&draft, t)) || mentions(&draft, &self.task.id);
        if !topic {
            return Ok(Preview::silent("unrelated_task"));
        }
        let intent = match Intent::check(&draft, &self.task) {
            Ok(intent) => intent,
            Err(reason) => return Ok(Preview::silent(reason)),
        };

        let mut result = Preview::silent("already_covered_or_no_evidence");
        for item in self.candidates() {
            if !intent.permits(&item.text) {
                continue;
            }
            if covered(&draft, &item.text) || result.suggestions.iter().any(|s| s.text == item.text)
            {
                continue;
            }
            let line = match item.source {
                Source::CurrentFailure { .. } => "Last recorded check failed",
                Source::ProjectNote { .. } => "Project note",
                Source::Goal => "Task",
                Source::Criterion => "Acceptance check",
                Source::ApprovedHistory { .. } => "Previously failed, then passed on approved work",
            };
            let header = if result.proposed_context.is_empty() {
                HEADER
            } else {
                ""
            };
            let add = format!("{header}\n- {line}: {}", item.text);
            if result.proposed_context.len() + add.len() > budget {
                if result.suggestions.is_empty() {
                    result.reason = "budget_too_small";
                }
                break;
            }
            result.proposed_context.push_str(&add);
            result.suggestions.push(item);
            result.reason = "relevant_context";
            if result.suggestions.len() == 3 {
                break;
            }
        }
        result.bytes = result.proposed_context.len();
        result.bind(&self.task, prompt, budget)
    }

    /// Prefer the current task's failures and requirements over recurring historical checks.
    fn candidates(&self) -> Vec<Advice> {
        let mut items = Vec::new();
        let mut prior = Vec::new();
        for (name, text) in &self.task.checks {
            let Some(check) = self.facts.checks.get(name) else {
                continue;
            };
            if check.declined {
                continue;
            }
            match check.latest.as_deref() {
                Some("fail") => items.push(Advice {
                    text: text.clone(),
                    source: Source::CurrentFailure {
                        check: name.clone(),
                    },
                }),
                None if !check.prior.is_empty() => prior.push((
                    check.prior.len(),
                    Advice {
                        text: text.clone(),
                        source: Source::ApprovedHistory {
                            check: name.clone(),
                            evidence: check.prior.clone(),
                        },
                    },
                )),
                _ => {}
            }
        }
        items.push(Advice {
            text: self.task.goal.clone(),
            source: Source::Goal,
        });
        for text in &self.task.criteria {
            items.push(Advice {
                text: text.clone(),
                source: Source::Criterion,
            });
        }
        prior.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
        items.extend(prior.into_iter().map(|(_, item)| item));
        items.extend(self.memory.iter().map(|note| Advice {
            text: note.lesson.clone(),
            source: Source::ProjectNote {
                reference: note.reference.clone(),
            },
        }));
        items
    }
}
