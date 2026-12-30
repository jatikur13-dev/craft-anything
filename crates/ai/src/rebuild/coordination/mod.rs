#![forbid(unsafe_code)]
mod format;
mod inspect;
mod mechanics;
mod memory_graph;
mod motion;
pub(super) mod walk;
pub(super) fn inspect_game(
    input: &Path,
    output: &Path,
    settings: &craft_anything_engine::Settings,
    systems: bool,
    mechanics: bool,
    concepts: Option<&Path>,
) -> Result<serde_json::Value> {
    format::inventory(input, output, settings, systems, mechanics, concepts)
}
mod probe;
mod project;
pub(super) mod reference;
mod skills;

/// Read only accepted reports from project memory, including the evidence clock.
/// Never scan arbitrary drafts or start a provider on this path.
pub(super) fn game_report(project: &Path) -> Result<serde_json::Value> {
    let root = project.join(".craft-team");
    let mut state = project::load(&root)?;
    state.references(&root)?;
    let meta = skills::status(&root, &state)?;
    let routing = state.routing.as_ref().ok_or("No game reports")?;
    require(!routing.notes.is_empty(), "No specialist report has been accepted yet")?;
    let mut timeline = serde_json::Value::Null;
    if let Some((ticket, digest)) = &state.motion_proof {
        require(ticket.len() == 24 && ticket.bytes().all(|b| b.is_ascii_hexdigit()), "Invalid timeline order")?;
        let dir = project::ticket_dir(&root, ticket);
        plain(&dir)?;
        let body = read(&dir.join("motion-report.json"), 128 * 1024)?;
        require(hash(body.as_bytes()) == *digest, "Timeline changed after acceptance")?;
        timeline = serde_json::from_str(&body)?;
    }
    Ok(serde_json::json!({"phase":state.phase,"revision":state.revision,"catalog":meta["catalog_sha256"],
        "specialists":routing.notes,"video":motion::timeline(&root)?,"timeline":timeline,
        "scope":"Static subsystem references and observed video. No live player input."}))
}
pub(super) fn status(project: &Path) -> Result<serde_json::Value> {
    let root = project.join(".craft-team");
    plain(&root)?;
    let state = project::load(&root)?;
    skills::status(&root, &state)
}

use craft_anything_evidence::sha256_hex as hash;
#[cfg(test)]
mod tests;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn require(ok: bool, msg: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(msg.to_owned().into()) }
}
fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn plain(p: &Path) -> Result<()> {
    let m = fs::symlink_metadata(p)?;
    require(!m.is_symlink(), "Symbolic links are not project data")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        require(m.file_attributes() & 0x400 == 0, "Reparse point refused")?;
    }
    Ok(())
}
fn read(p: &Path, n: usize) -> Result<String> {
    plain(p)?;
    let f = File::open(p)?;
    require(f.metadata()?.is_file(), "Expected regular file")?;
    let mut s = String::new();
    f.take(n as u64 + 1).read_to_string(&mut s)?;
    require(s.len() <= n, "Input exceeds size limit")?;
    Ok(s)
}
// Append only. Publish a fully flushed file in the same directory, never replace a snapshot.
fn write(p: &Path, s: &str) -> Result<()> {
    let dir = p.parent().ok_or("Missing parent")?;
    plain(dir)?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let temp = dir.join(format!(".pending-{}-{nonce}", std::process::id()));
    let mut out = OpenOptions::new().write(true).create_new(true).open(&temp)?;
    out.write_all(s.as_bytes())?;
    out.sync_all()?;
    drop(out);
    let publish = fs::hard_link(&temp, p);
    fs::remove_file(temp)?;
    publish?;
    Ok(())
}

fn workspace(root: &Path) -> &Path {
    root.parent().unwrap_or(root)
}

use crate::{BackendConfig, BackendKind};
use craft_anything_engine::{
    CancelToken,
    evidence::{ErrorCode, ToolError},
    workspace::Workspace,
};
use project::{Builder, Phase, State};

pub(super) fn validate(config: &BackendConfig, ws: &Workspace) -> std::result::Result<(), ToolError> {
    if config.kind != BackendKind::AgentCli
        || config.ssh_host.as_deref().is_some_and(|host| !host.trim().is_empty())
        || !matches!(config.model.as_str(), "codex" | "claude-code")
    {
        return Err(ToolError::invalid("Select a local Claude Code or Codex builder for this team."));
    }
    if ws.manifest.app_in_root {
        return Err(ToolError::invalid("A team needs a project with its own app/ folder."));
    }
    Ok(())
}

/// Pick a configured profile by name. Never substitute a different account for an explicit choice.
pub(super) fn lead_for<'a>(cfg: &'a crate::AiConfig, name: Option<&str>) -> std::result::Result<&'a crate::BackendEntry, ToolError> {
    let eligible = |b: &&crate::BackendEntry| {
        b.config.kind == BackendKind::AgentCli && b.config.model == "claude-code" && b.config.ssh_host.as_deref().is_none_or(|h| h.trim().is_empty())
    };
    let mut leads = cfg.enabled().filter(eligible);
    let lead = match name {
        Some(name) => leads.find(|b| b.config.name == name),
        None => cfg.backend_for(crate::Role::Lead).filter(eligible).or_else(|| leads.next()),
    };
    lead.ok_or_else(|| ToolError::invalid("Enable the chosen local Claude Code profile in Settings → AI to lead this team."))
}

pub(super) fn verify_accounts(builder: Option<crate::Billing>) -> std::result::Result<(), ToolError> {
    if builder != Some(crate::Billing::Subscription) {
        return Err(ToolError::invalid("A team requires a verified subscription sign-in for the builder. API billing is disabled."));
    }
    Ok(())
}

pub(super) enum Outcome {
    Completed,
    Capacity(&'static str),
}
pub(super) fn outcome(
    result: std::result::Result<String, ToolError>,
    failure: Option<crate::TurnFailure>,
    eligible: bool,
) -> std::result::Result<Outcome, ToolError> {
    match (result, failure.map(|v| v.kind), eligible) {
        (Ok(_), _, _) => Ok(Outcome::Completed),
        (Err(_), Some(crate::FailureKind::UsageLimit), true) => Ok(Outcome::Capacity("subscription usage limit")),
        (Err(_), Some(crate::FailureKind::ContextLimit), true) => Ok(Outcome::Capacity("context limit")),
        (Err(err), _, _) => Err(err),
    }
}
pub(super) struct Team {
    pub standby_codex: bool,
    pub pause_after_decode: bool,
    pub pause_after_analysis: bool,
    pub root: std::path::PathBuf,
    pub goal: String,
    pub game: bool,
    pub stack: String,
    pub deep: bool,
    pub pause_at_checkpoint: bool,
}

impl Team {
    pub fn run(
        &self,
        config: &BackendConfig,
        prompt: &str,
        stop: &CancelToken,
        mut report: impl FnMut(String),
        mut native: impl FnMut(bool, &str) -> std::result::Result<Outcome, ToolError>,
    ) -> std::result::Result<String, ToolError> {
        let root = self.root.as_path();
        let builder = if config.model == "codex" { Builder::Codex } else { Builder::Claude };
        let mode = if self.deep { "deep" } else { "clean-room" };
        let transport = "Craft";
        let result = (|| -> Result<String> {
            require(!self.standby_codex || builder == Builder::Codex, "Codex standby requires a local Codex builder.")?;
            if !root.try_exists()? {
                project::init(root, &short(&self.goal, 2048), builder, self.game)?;
                write(&root.join("mode.txt"), mode)?;
                if self.goal.chars().count() > 2048 {
                    write(&root.join("reference/owner-goal.txt"), &self.goal)?;
                }
                reference::attach(root)?;
            }
            project::check_dirs(root)?;
            require(read(&root.join("mode.txt"), 32)? == mode, "Switch back to the project's original study mode to use this memory.")?;
            project::edit(root, |state| {
                if let Some(info) = &state.takeover {
                    if state.phase == Phase::Done && state.ticket.is_none() {
                        state.takeover = None;
                        state.save(root, "New follow-up returns to primary coordinator")?;
                    } else {
                        require(
                            self.standby_codex && info.profile == config.name,
                            "Continue with the same Codex builder and enable Codex standby to resume this transfer.",
                        )?;
                    }
                }
                skills::enable(root, state, &self.stack, &craft_anything_engine::settings::config_dir().join("team-skills.json"))?;
                if self.pause_after_analysis {
                    require(
                        matches!(state.phase, Phase::Study | Phase::Decode | Phase::Analyze)
                            && state
                                .routing
                                .as_ref()
                                .is_some_and(|r| r.video && !r.notes.contains_key("analyst-claude") && !r.notes.contains_key("analyst-codex")),
                        "Pause after analysis requires a video reference with an outstanding analyst turn.",
                    )?;
                }
                if self.pause_after_decode {
                    require(
                        state.phase == Phase::Study
                            && state
                                .routing
                                .as_ref()
                                .is_some_and(|r| r.binary && !r.notes.contains_key("decoder-claude") && !r.notes.contains_key("decoder-codex")),
                        "Pause after decode needs a new team with game package evidence",
                    )?;
                }
                drive(
                    root,
                    state,
                    builder,
                    prompt,
                    stop,
                    &mut |text| {
                        if (self.pause_at_checkpoint && text == "Checkpoint saved")
                            || (self.pause_after_decode && text == "Decoder report saved")
                            || (self.pause_after_analysis && text == "Gameplay report saved")
                        {
                            stop.cancel();
                        }
                        report(format!("{transport} · {text}"));
                    },
                    |state| {
                        stop.check()?;
                        let id = state.ticket.clone().ok_or("No current ticket")?;
                        let dir = project::ticket_dir(root, &id);
                        require(!state.sent && !dir.join("reply.json").try_exists()?, "A dispatch already exists")?;
                        state.sent = true;
                        state.save(root, &format!("Native Craft dispatch reserved for {}", state.agent()))?;
                        let skill_note = if state.routing.is_some() {
                            " Read SKILLS.md separately in the same directory. Include its skill_receipt and skill_use in your reply."
                        } else {
                            ""
                        };
                        let order = format!(
                            "You are a member of a Craft Anything team. Use your read-only file tool to read .craft-team/turns/{id}/ORDER.md, index.json and craft.json in that directory.{skill_note} No combined shell reads. The order defines your role and allowed writes. Keep all previous work. Use only app/ for the implementation. Write a new .craft-team/turns/{id}/reply.json matching the schema, then stop. Report status in one line. No other project, network, UI, secrets, paid tools, Git or installs."
                        );
                        let use_builder_profile = state.phase == Phase::Build || state.takeover.is_some();
                        let outcome = native(use_builder_profile, &order)?;
                        stop.check()?;
                        if let Outcome::Capacity(reason) = outcome {
                            require(self.standby_codex && !use_builder_profile, "No eligible coordinator standby")?;
                            // A completed answer wins the race. Partial JSON belongs to the retired ticket.
                            let reply = dir.join("reply.json");
                            if reply.try_exists()? {
                                let raw = read(&reply, 65536)?;
                                match serde_json::from_str::<serde_json::Value>(&raw) {
                                    Ok(_) => return Ok(()),
                                    Err(e) if e.is_eof() => {}
                                    Err(_) => return Err("Malformed coordinator reply. Inspect before continuing.".into()),
                                }
                            }
                            return state.assume_lead(root, &config.name, reason);
                        }
                        require(dir.join("reply.json").try_exists()?, "Agent ended before writing its reply. Continue to recover the last progress note.")
                    },
                )
            })
        })();
        stop.check()?;
        result.map_err(|err| ToolError::new(ErrorCode::ProgramFailed, format!("{transport}: {err}")))
    }
}

/// The native checker gets one completed answer, however many subtasks the lead assigned.
/// Persist before sending, consume any pending reply before retrying, and bound each run.
fn drive(
    root: &Path,
    state: &mut State,
    builder: Builder,
    prompt: &str,
    stop: &CancelToken,
    report: &mut impl FnMut(String),
    mut dispatch: impl FnMut(&mut State) -> Result<()>,
) -> Result<String> {
    stop.check()?;
    require(prompt.len() <= 2 * 1024 * 1024, "Craft brief too large")?;
    if state.phase == Phase::Done {
        state.phase = Phase::Study;
        state.report = serde_json::Value::Null;
        state.handoff = format!("Follow-up. Preserve accepted work.\n{}", short(&state.handoff, 3800));
    }
    if let Some(id) = &state.ticket {
        let dir = project::ticket_dir(root, id);
        plain(&dir)?;
        if dir.join("reply.json").try_exists()? {
            collect(root, state)?;
            if state.phase == Phase::Done {
                return Ok(state.handoff.clone());
            }
        } else {
            state.handoff(root, builder, "Resume the unfinished order. Verify partial work before continuing.")?;
        }
    }
    if state.builder != builder {
        state.handoff(root, builder, "Builder changed. Keep the plan and all accepted work.")?;
    }
    state.brief = prompt.to_owned();
    state.save(root, "Native Craft build brief received")?;
    // A transfer retires a ticket, without consuming the final valid turn in a batch.
    // assume_lead allows at most one transfer per plan.
    let mut accepted_turns = 0;
    while accepted_turns < 12 {
        stop.check()?;
        let id = state.prepare(root)?;
        report(format!("{} · {:?} · {} accepted · {} pending", state.role(), state.phase, state.completed.len(), state.queue.len()));
        if let Some(route) = &state.routing {
            report(format!("Skills · {} · {}", state.role(), route.active.join(", ")));
        }
        let decoding = state.phase == Phase::Decode;
        let analyzing = state.phase == Phase::Analyze;
        dispatch(state)?;
        if state.ticket.is_none() {
            let transfer = state.takeover.as_ref().ok_or("Missing coordinator handoff")?;
            require(transfer.prior_ticket == id, "Unexpected ticket change")?;
            report(format!("Claude {} · Codex takes over coordination · {} approved · {} pending", transfer.limit, state.completed.len(), state.queue.len()));
            continue;
        }
        let dir = project::ticket_dir(root, &id);
        // Native CLI turns are synchronous. The process has stopped before the reply is read.
        stop.check()?;
        plain(&dir)?;
        require(dir.join("reply.json").try_exists()?, "Missing reply after the agent stopped")?;
        collect(root, state)?;
        accepted_turns += 1;
        if analyzing && state.history == "report" {
            report("Gameplay report saved".to_string());
            stop.check()?;
        }
        if decoding && state.history == "report" {
            report("Decoder report saved".to_string());
            stop.check()?;
        }
        if state.history == "checkpoint" {
            report("Checkpoint saved".to_string());
            stop.check()?;
        }
        if state.history == "submit" || state.history.starts_with("Checks failed") {
            if let Some(ux) = state.report.get("ux") {
                report(format!(
                    "UX · {} observations · p95 {} ms · {} problems",
                    ux["observations"],
                    ux["p95_ms"].as_f64().map_or_else(|| "unknown".to_owned(), |n| n.to_string()),
                    ux["problems"]
                ));
            }
            if let Some(replay) = state.report.get("replay") {
                let result = replay["first_difference"].as_str().unwrap_or("matched");
                report(format!("Replay · {} frames · {result}", replay["frames"]));
            }
        }
        if state.phase == Phase::Done {
            report(format!("{} approved {} task(s)", if state.takeover.is_some() { "Codex" } else { "Claude" }, state.completed.len()));
            return Ok(state.handoff.clone());
        }
    }
    Err("Twelve agent turns saved. Continue to pick up the next task.".into())
}

fn collect(root: &Path, state: &mut State) -> Result<()> {
    if let Err(error) = state.collect(root) {
        // A failed transition may have changed the in-memory queue. Reload the durable version.
        let mut saved = project::load(root)?;
        let note = format!("Previous reply rejected. Correct this issue: {}", short(&error.to_string(), 350));
        saved.handoff(root, saved.builder, &note)?;
        return Err(error);
    }
    Ok(())
}
