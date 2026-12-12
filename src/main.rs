use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use leanhop::{
    adapters::Capture, advisor, integrations, parse_stream, reconstruct, team, Event, Store,
};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::PathBuf,
    process::{Command, ExitCode, Stdio},
};

#[derive(Parser)]
#[command(
    version,
    about,
    before_help = "Start here\n  leanhop demo                         Open a sample dashboard\n  leanhop analyze --agent codex --open run.jsonl\n                                       Inspect your own saved turn"
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Suggest a better prompt. Read it on stdin to keep it out of shell history.
    Suggest {
        /// Opt into aggregate evidence for this project in local PostgreSQL.
        #[arg(long)]
        repo: Option<String>,
        /// Override the inferred category to match your own taxonomy.
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Print the setup command or JSON for a coding tool. Never edits settings.
    Connect {
        #[arg(value_parser=["codex","claude","cursor","hook","mcp"])]
        client: String,
    },
    /// Serve the read-only suggest_prompt MCP tool over stdio.
    Mcp {
        /// Enable aggregate history for this repository only.
        #[arg(long)]
        repo: Option<String>,
    },
    /// Handle a Codex or Claude Code UserPromptSubmit hook without blocking.
    Hook,
    /// Open an offline dashboard with 32 fictional tasks. No setup required.
    Demo {
        /// Save the demo here without launching a browser.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Generate a local encryption key. Store it outside the checkout.
    Keygen,
    /// Create or update LeanHop tables on a local PostgreSQL database.
    Init,
    /// Start a task. With --private read its requirement from stdin.
    Start {
        task: String,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        category: String,
        #[arg(long)]
        brief: Option<String>,
        #[arg(long)]
        private: bool,
        #[arg(long)]
        compare: bool,
    },
    /// Import normalized events, transactionally and without raw text.
    Import { file: PathBuf },
    /// Execute Codex CLI once, reading the prompt from stdin.
    Run {
        task: String,
        #[arg(long)]
        resume: Option<String>,
        #[arg(long)]
        model: Option<String>,
        /// Mark this prompt as a correction or a change to the scope.
        #[arg(long,value_parser=["correction","scope-change"])]
        reason: Option<String>,
    },
    /// Analyze one saved agent invocation on stdin without a database or network.
    Analyze {
        /// Saved JSONL file. Omit to read a pipeline from stdin.
        file: Option<PathBuf>,
        /// Open the report in your browser.
        #[arg(long)]
        open: bool,
        #[arg(long,value_parser=["codex","qwen","claude","cursor","gemini","copilot"])]
        agent: String,
        #[arg(long, default_value = "local")]
        task: String,
        /// Count one developer prompt.
        #[arg(long)]
        submitted: bool,
        /// Also save the standalone HTML dashboard to a new file.
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Emit the full task as JSON on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Import one agent turn from JSONL on stdin. Set --submitted for a developer turn.
    Capture {
        task: String,
        #[arg(long,value_parser=["codex","qwen","claude","cursor","gemini","copilot"])]
        agent: String,
        #[arg(long)]
        submitted: bool,
        #[arg(long)]
        session: Option<String>,
        /// Stable ID for this invocation. Supply the same ID when retrying.
        #[arg(long)]
        capture_id: Option<String>,
        /// Explicitly classify a developer-submitted turn.
        #[arg(long,requires="submitted",value_parser=["correction","scope-change"])]
        reason: Option<String>,
    },
    /// Record a named acceptance check.
    Check {
        task: String,
        name: String,
        #[arg(value_parser=["pass","fail","unknown"])]
        result: String,
    },
    /// Record a correction or scope change. Private tasks accept details on stdin.
    Note {
        task: String,
        #[arg(value_parser=["correction","scope_change","clarification"])]
        kind: String,
        #[arg(long)]
        evidence: Option<String>,
    },
    /// Import selected fields from a Jira Cloud ticket into a private task.
    Jira {
        task: String,
        site: String,
        key: String,
        #[arg(long)]
        field: Option<String>,
    },
    /// Read PR status and reviews using the authenticated gh CLI.
    Pr {
        task: String,
        repo: String,
        number: u64,
    },
    /// Suggest a brief from earlier comparable tasks. For AI, supply a reviewed goal via stdin.
    Advise {
        task: String,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        send: bool,
        #[arg(long)]
        allow_host: Option<String>,
    },
    /// Create a self-contained HTML or JSON report. Use --input for database-free replay.
    Report {
        #[arg(long,conflicts_with_all=["demo","json"])]
        team: bool,
        #[arg(long)]
        task: Option<String>,
        #[arg(long, conflicts_with = "demo")]
        input: Option<PathBuf>,
        #[arg(long)]
        demo: bool,
        #[arg(long)]
        private: bool,
        #[arg(long)]
        json: bool,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Record whether an identified recommendation was applied, accepted or declined.
    Feedback {
        task: String,
        suggestion: String,
        #[arg(value_parser=["applied","accepted","declined"])]
        decision: String,
    },
    /// Delete the selected task permanently and block re-import.
    Forget {
        task: String,
        #[arg(long)]
        confirm: String,
    },
    /// Create a single-use invitation. The printed token is secret.
    Invite { team: String, member: String },
    /// Remove a team member and their shared summaries.
    Revoke { team: String, member: String },
    /// Serve the local team pilot API.
    TeamServer {
        #[arg(long, default_value_t = 7685)]
        port: u16,
    },
    /// Redeem LEANHOP_TEAM_TOKEN as a one-time invitation.
    Register,
    /// Preview a minimized contribution. Use --send to publish to the local team server.
    Share {
        task: String,
        work: String,
        #[arg(long)]
        send: bool,
    },
    /// Read eligible team comparisons.
    TeamStats,
}
fn stdin_text() -> Result<String> {
    let mut text = String::new();
    io::stdin().take(262145).read_to_string(&mut text)?;
    ensure!(
        text.len() <= 262144 && !text.trim().is_empty(),
        "provide 1–262144 bytes on stdin"
    );
    Ok(text)
}
fn load(db: &mut Store, id: &str) -> Result<Event> {
    db.load(Some(id), false)?
        .into_iter()
        .find(|e| e.kind == "task.started")
        .context("task not found")
}
fn record(db: &mut Store, events: &[Event]) -> Result<()> {
    eprintln!("{} events stored", db.append(events)?);
    Ok(())
}
fn finish(
    db: &mut Store,
    start: &Event,
    mut events: Vec<Event>,
    capture_id: Option<&str>,
    reason: Option<&str>,
) -> Result<()> {
    if let Some(reason) = reason {
        let prompt = events
            .iter_mut()
            .find(|e| e.kind == "prompt.submitted")
            .context("missing developer prompt")?;
        prompt.data["classification"] = json!(reason.replace('-', "_"));
    }
    if start.data["compare"] == true {
        let last = events.last().context("missing turn events")?;
        let turn = last.turn.as_deref().context("missing turn ID")?;
        let e = integrations::checkpoint(start, turn, false).unwrap_or_else(|_| {
            Event::new(
                &start.task,
                "capture.gap",
                json!({"reason":"checkpoint unavailable"}),
            )
        });
        events.push(e.with_turn(last.session.as_deref().context("missing session ID")?, turn));
    }
    if let Some(id) = capture_id {
        let n = db.append_capture(&events, id)?;
        eprintln!("{n} events stored");
        Ok(())
    } else {
        record(db, &events)
    }
}
fn run(
    db: &mut Store,
    start: &Event,
    resume: Option<String>,
    model: Option<String>,
    reason: Option<&str>,
) -> Result<u8> {
    if start.data["private"] == true {
        db.load(Some(&start.task), true)?;
    }
    let prompt = stdin_text()?;
    let mut cmd = Command::new("codex");
    // Agent subprocesses should not inherit the database, encryption or team secrets.
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("LEANHOP_") {
            cmd.env_remove(k);
        }
    }
    cmd.arg("exec");
    if let Some(session) = &resume {
        ensure!(uuid::Uuid::parse_str(session).is_ok(), "use a thread UUID");
        cmd.args(["resume", session]);
    }
    if let Some(m) = &model {
        ensure!(leanhop::event::label(m), "invalid model");
        cmd.args(["-m", m]);
    }
    let mut child = cmd
        .args(["--json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("start codex exec")?;
    let mut pipe = child.stdin.take().context("missing Codex input pipe")?;
    let output = child.stdout.take().context("missing Codex output pipe")?;
    // Drain stdout while writing. A large prompt and a chatty startup can
    // otherwise fill both pipes and block forever.
    let input = prompt.clone();
    let writer = std::thread::spawn(move || pipe.write_all(input.as_bytes()));
    let mut capture = Capture::start(
        &start.task,
        "codex",
        Some(prompt),
        model.as_deref(),
        resume.as_deref(),
        start.data["private"] == true,
    );
    let read = capture.read(BufReader::new(output), true);
    let write = writer
        .join()
        .map_err(|_| anyhow::anyhow!("prompt writer stopped"))?;
    let status = child.wait()?;
    let saved = capture
        .finish(status.success() && write.is_ok() && read.is_ok())
        .and_then(|events| finish(db, start, events, None, reason));
    if !status.success() {
        if let Err(err) = saved {
            eprintln!("capture unavailable: {err}")
        }
        return Ok(status.code().unwrap_or(1) as u8);
    }
    write?;
    read?;
    saved?;
    Ok(0)
}
fn team_request(path: &str, body: Value) -> Result<Value> {
    let port = std::env::var("LEANHOP_TEAM_PORT")
        .unwrap_or("7685".into())
        .parse::<u16>()?;
    let token = std::env::var("LEANHOP_TEAM_TOKEN")?;
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .post(&format!("http://127.0.0.1:{port}/{path}"))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(body)
        .map_err(|_| anyhow::anyhow!("team request failed"))?;
    Ok(response.into_json::<Value>()?)
}
mod bridge;
mod output;
fn main() -> Result<ExitCode> {
    let command = Cli::parse().command;
    match command {
        Action::Connect { client } => println!("{}", bridge::setup(&client)),
        Action::Hook => {
            let input = stdin_text().unwrap_or_default();
            println!("{}", bridge::hook(&input));
        }
        Action::Mcp { repo } => {
            bridge::serve(io::stdin().lock(), io::stdout().lock(), repo.as_deref())?
        }
        Action::Suggest {
            repo,
            category,
            json,
        } => {
            use std::io::IsTerminal;
            let input = if io::stdin().is_terminal() {
                eprintln!("What do you want to build? Type your prompt and press return.");
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                line
            } else {
                stdin_text()?
            };
            let draft = bridge::proposal(input.trim_end(), repo.as_deref(), category.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&draft)?);
            } else {
                if draft.history.merged > 0 {
                    eprintln!(
                        "{} similar merged tasks · {} had failed checks · {} had scope changes",
                        draft.history.merged,
                        draft.history.with_failed_check,
                        draft.history.with_scope_change
                    );
                }
                if draft.additions.is_empty() {
                    eprintln!("Your prompt already covers scope and checks.");
                } else {
                    eprintln!("Suggested prompt · review before use");
                }
                println!("{}", draft.candidate);
            }
        }
        Action::Demo { out } => {
            let rows = reconstruct(&leanhop::demo::events()?, true)?;
            let open = out.is_none();
            output::html(out, open, &leanhop::dashboard(&rows, "Synthetic demo"))?;
        }
        Action::Analyze {
            file,
            open,
            task,
            agent,
            submitted,
            out,
            json,
        } => {
            let analysis = match file {
                Some(path) => leanhop::analyze(
                    &task,
                    &agent,
                    submitted,
                    BufReader::new(
                        File::open(&path).with_context(|| format!("read {}", path.display()))?,
                    ),
                )?,
                None => {
                    use std::io::IsTerminal;
                    ensure!(
                        !io::stdin().is_terminal(),
                        "provide a saved JSONL file or pipe one agent invocation into this command"
                    );
                    leanhop::analyze(&task, &agent, submitted, io::stdin().lock())?
                }
            };
            if open || out.is_some() {
                output::html(out, open, &analysis.html())?;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(analysis.task())?);
            } else {
                let t = &analysis.turn;
                let count =
                    |v: Option<u64>| v.map_or_else(|| "unknown".to_owned(), |n| n.to_string());
                println!("{task} · {} · {} · model {}", t.agent, t.status, t.model);
                println!(
                    "Tokens  {} input · {} output · {} workflow",
                    count(t.input),
                    count(t.output),
                    count(analysis.workflow_tokens)
                );
                println!(
                    "Activity  {} developer hops · {} tool completions · {} edits · {} gaps",
                    u8::from(t.hop),
                    t.tools,
                    t.edits,
                    analysis.gaps
                );
                if analysis.workflow_tokens.is_none() {
                    println!("Incomplete coverage. No workflow total can be inferred.");
                }
            }
        }
        Action::Keygen => println!("{}", leanhop::store::new_key()),
        Action::Register => println!("{}", team_request("register", json!({}))?),
        Action::TeamStats => println!(
            "{}",
            serde_json::to_string_pretty(&team_request("stats", json!({}))?)?
        ),
        Action::Report {
            task,
            input,
            demo,
            private,
            json,
            out,
            team,
        } => {
            let mut events = if demo {
                leanhop::demo::events()?
            } else if let Some(file) = input {
                parse_stream(BufReader::new(File::open(file)?))?
            } else {
                Store::connect()?.load(task.as_deref(), private)?
            };
            events.retain(|e| task.as_ref().is_none_or(|t| t == &e.task));
            ensure!(
                task.is_none() || !events.is_empty(),
                "no events for the requested task"
            );
            let rows = reconstruct(&events, private || demo)?;
            let mode = if demo {
                "Synthetic demo"
            } else if private {
                "Private history"
            } else {
                "Local report"
            };
            let stats = if team {
                Some(team_request("stats", json!({}))?)
            } else {
                None
            };
            let data = if json {
                serde_json::to_string_pretty(&rows)?
            } else {
                leanhop::report::dashboard_with_team(&rows, mode, stats.as_ref())
            };
            output::save(&out, &data)?;
            eprintln!("{} tasks → {}", rows.len(), out.display());
        }
        action => {
            let mut db = Store::connect()?;
            match action {
                Action::Init => db.init()?,
                Action::Import { file } => {
                    record(&mut db, &parse_stream(BufReader::new(File::open(file)?))?)?
                }
                Action::Start {
                    task,
                    repo,
                    category,
                    brief,
                    private,
                    compare,
                } => {
                    ensure!(
                        db.load(Some(&task), false)?.is_empty(),
                        "task already exists"
                    );
                    let (base, clean) = if compare {
                        let (b, c) = integrations::baseline()?;
                        ensure!(c, "comparison requires a clean checkout");
                        ensure!(std::env::var("LEANHOP_KEY").is_ok(), "set LEANHOP_KEY");
                        (Some(b), c)
                    } else {
                        (None, false)
                    };
                    let text = if private { Some(stdin_text()?) } else { None };
                    record(
                        &mut db,
                        &[
                            Event::new(
                                &task,
                                "task.started",
                                json!({"repo":repo,"category":category,"brief":brief,"base":base,"clean":clean,"compare":compare,"private":private}),
                            ),
                            Event::new(
                                &task,
                                "requirement.recorded",
                                json!({"revision":1,"reason":"initial"}),
                            )
                            .user(text),
                        ],
                    )?
                }
                Action::Run {
                    task,
                    resume,
                    model,
                    reason,
                } => {
                    let start = load(&mut db, &task)?;
                    return Ok(ExitCode::from(run(
                        &mut db,
                        &start,
                        resume,
                        model,
                        reason.as_deref(),
                    )?));
                }
                Action::Capture {
                    task,
                    agent,
                    submitted,
                    session,
                    capture_id,
                    reason,
                } => {
                    let start = load(&mut db, &task)?;
                    let events = Capture::from_log(
                        &task,
                        &agent,
                        session.as_deref(),
                        submitted,
                        io::stdin().lock(),
                    )?;
                    if capture_id.is_none() {
                        eprintln!("Recording a new turn. Use --capture-id for safe retries.");
                    }
                    finish(
                        &mut db,
                        &start,
                        events,
                        capture_id.as_deref(),
                        reason.as_deref(),
                    )?
                }
                Action::Check { task, name, result } => {
                    load(&mut db, &task)?;
                    let history = db.load(Some(&task), false)?;
                    let target = history
                        .iter()
                        .rev()
                        .find(|e| e.kind == "turn.started")
                        .and_then(|e| e.turn.as_ref());
                    record(&mut db,&[Event::new(&task,"check.finished",json!({"name":name,"result":result,"target":target,"evidence":"developer"})).user(None)])?
                }
                Action::Note {
                    task,
                    kind,
                    evidence,
                } => {
                    let start = load(&mut db, &task)?;
                    let text = if start.data["private"] == true {
                        Some(stdin_text()?)
                    } else {
                        None
                    };
                    let mut note = if kind == "correction" {
                        Event::new(
                            &task,
                            "intervention.recorded",
                            json!({"classification":kind}),
                        )
                    } else {
                        let n = db
                            .load(Some(&task), false)?
                            .iter()
                            .filter(|e| e.kind == "requirement.recorded")
                            .count();
                        Event::new(
                            &task,
                            "requirement.recorded",
                            json!({"revision":n+1,"previous":n,"reason":kind}),
                        )
                    };
                    if let Some(id) = evidence {
                        ensure!(
                            db.load(Some(&task), false)?.iter().any(|e| e.id == id),
                            "unknown evidence ID in this task"
                        );
                        note.refs.push(id)
                    }
                    record(&mut db, &[note.user(text)])?
                }
                Action::Pr { task, repo, number } => {
                    let start = load(&mut db, &task)?;
                    ensure!(
                        db.load(Some(&task), false)?
                            .iter()
                            .filter(|e| e.kind == "pr.linked")
                            .all(|e| e.field("repo") == repo && e.data["pr"] == number),
                        "task already linked to a different PR"
                    );
                    let previous = db.load(Some(&task), false)?;
                    let mut refresh = integrations::pull(&start, &repo, number)?;
                    for event in &mut refresh {
                        event.normalize()?;
                    }
                    refresh.retain(|e| {
                        let last = previous.iter().rev().find(|p| {
                            p.source == e.source
                                && p.kind == e.kind
                                && p.data["review"] == e.data["review"]
                                && p.data["revision"] == e.data["revision"]
                        });
                        last.is_none_or(|p| p.data != e.data)
                    });
                    record(&mut db, &refresh)?
                }
                Action::Jira {
                    task,
                    site,
                    key,
                    field,
                } => {
                    let start = load(&mut db, &task)?;
                    ensure!(
                        start.data["private"] == true,
                        "Jira requires a private task"
                    );
                    let text = integrations::jira(&site, &key, field.as_deref())?;
                    let history = db.load(Some(&task), true)?;
                    let prev = history
                        .iter()
                        .rev()
                        .find(|e| e.kind == "requirement.recorded")
                        .context("missing initial requirement")?;
                    if prev.text.as_ref() != Some(&text) {
                        let n = prev.data["revision"].as_u64().unwrap_or(1);
                        let mut e = Event::new(
                            &task,
                            "requirement.recorded",
                            json!({"revision":n+1,"previous":n,"reason":"jira"}),
                        );
                        e.source = "jira".into();
                        e.text = Some(text);
                        let mut link = Event::new(&task, "issue.linked", json!({}));
                        link.source = "jira".into();
                        link.text = Some(format!("{site}/{key}"));
                        e.refs.push(link.id.clone());
                        record(&mut db, &[link, e])?
                    }
                }
                Action::Advise {
                    task,
                    config,
                    send,
                    allow_host,
                } => {
                    let rows = reconstruct(&db.load(None, false)?, false)?;
                    let current = rows
                        .iter()
                        .find(|t| t["id"] == task)
                        .context("unknown task")?;
                    let config: Value = if let Some(file) = config {
                        serde_json::from_slice(&fs::read(file)?)?
                    } else {
                        serde_json::from_str(include_str!("../examples/leanhop.example.json"))?
                    };
                    let options = &config["recommendations"];
                    let name = options["profile"].as_str().context("missing profile")?;
                    let mut input = advisor::evidence(
                        &rows,
                        current,
                        options["max_history_tasks"].as_u64().unwrap_or(5) as usize,
                    );
                    println!("{}", serde_json::to_string_pretty(&advisor::rules(&input))?);
                    if name != "rules" {
                        let profile = &options["profiles"][name];
                        input["goal"] = json!(stdin_text()?);
                        eprintln!(
                            "Destination: {}\n{}",
                            advisor::endpoint(profile, allow_host.as_deref())?,
                            serde_json::to_string_pretty(&input)?
                        );
                        if send {
                            let result =
                                advisor::ask(profile, options, &input, allow_host.as_deref());
                            let (status, usage) = match result {
                                Ok((output, usage)) => {
                                    println!("{}", serde_json::to_string_pretty(&output)?);
                                    ("success", usage)
                                }
                                Err(_) => {
                                    eprintln!("Advisor unavailable or invalid. Using rules.");
                                    ("unavailable", Value::Null)
                                }
                            };
                            record(
                                &mut db,
                                &[Event::new(
                                    &task,
                                    "advisor.used",
                                    json!({"status":status,"model":profile["model"],"profile":name,"input":usage["prompt_tokens"],"output":usage["completion_tokens"]}),
                                )],
                            )?
                        } else {
                            eprintln!("Preview only. Use --send with the same reviewed input to request advice.")
                        }
                    }
                }
                Action::Feedback {
                    task,
                    suggestion,
                    decision,
                } => {
                    load(&mut db, &task)?;
                    let kind = if decision == "applied" {
                        "suggestion.applied"
                    } else {
                        "suggestion.decided"
                    };
                    record(
                        &mut db,
                        &[Event::new(
                            &task,
                            kind,
                            json!({"suggestion":suggestion,"decision":decision}),
                        )
                        .user(None)],
                    )?
                }
                Action::Forget { task, confirm } => {
                    ensure!(task == confirm, "confirm must match task ID");
                    db.forget(&task)?
                }
                Action::Invite { team, member } => {
                    println!("{}", team::invite(&mut db, &team, &member)?)
                }
                Action::Revoke { team, member } => team::revoke(&mut db, &team, &member)?,
                Action::TeamServer { port } => team::serve(&mut db, port)?,
                Action::Share { task, work, send } => {
                    let tasks = reconstruct(&db.load(Some(&task), false)?, false)?;
                    let summary = serde_json::to_value(team::summary(
                        tasks.first().context("unknown task")?,
                        work,
                    )?)?;
                    println!("{}", serde_json::to_string_pretty(&summary)?);
                    if send {
                        team_request("share", summary)?;
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
