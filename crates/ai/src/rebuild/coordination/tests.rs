use super::{
    Result, inspect,
    project::{self, Builder, Phase, State},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn new(ux: bool) -> Result<PathBuf> {
    let base = std::env::var_os("CRAFT_TEAM_TEST_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let folder = base.join(format!("craft-team-{}-{:?}", SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(), std::thread::current().id()));
    let folder = folder.join(".craft-team");
    project::init(&folder, "An original paper glider game", Builder::Codex, ux)?;
    Ok(folder)
}
fn prepare(root: &Path) -> Result<PathBuf> {
    let id = project::edit(root, |s| s.prepare(root))?;
    Ok(project::ticket_dir(root, &id))
}
fn answer(root: &Path, mut msg: Value) -> Result<State> {
    let s = project::load(root)?;
    let id = s.ticket.ok_or("no ticket")?;
    if msg["ticket"].is_null() {
        msg["ticket"] = json!(id);
    }
    if msg["summary"].is_null() {
        msg["summary"] = json!("Follow the existing goal.");
    }
    fs::write(project::ticket_dir(root, &id).join("reply.json"), serde_json::to_vec(&msg)?)?;
    project::edit(root, |s| s.collect(root))?;
    project::load(root)
}
fn plan(p: &Path) -> Result<()> {
    prepare(p)?;
    answer(
        p,
        json!({"status":"plan","decision":"Keep keyboard support","tasks":[{"title":"Glide","acceptance":"Space glides"}],"lesson":"Measure the first frame"}),
    )?;
    Ok(())
}
fn sample() -> Value {
    json!({"inputs":["left","right"],"trace":[{"x":0},{"x":-1},{"x":0}],"tape":[0.5]})
}
#[test]
fn resume_lead_switch_builder_and_keep_learning() -> Result<()> {
    let p = new(false)?;
    let first = prepare(&p)?;
    assert!(project::edit(&p, |s| s.prepare(&p)).is_err());
    project::edit(&p, |s| s.handoff(&p, Builder::Codex, "Context ended after reading controls"))?;
    let next = prepare(&p)?;
    assert_ne!(first, next);
    assert!(fs::read_to_string(next.join("ORDER.md"))?.contains("Context ended"));
    answer(&p, json!({"status":"plan","decision":"Preserve momentum","tasks":[{"title":"Land","acceptance":"Stop safely"}]}))?;
    prepare(&p)?;
    answer(&p, json!({"status":"checkpoint","summary":"Landing test fails at zero speed","lesson":"Avoid division by speed"}))?;
    let prior = prepare(&p)?;
    project::edit(&p, |s| s.handoff(&p, Builder::Claude, "Transfer the unfinished landing test"))?;
    let now = prepare(&p)?;
    let order = fs::read_to_string(now.join("ORDER.md"))?;
    for fact in ["Avoid division by speed", "Landing test fails", "Transfer the unfinished", "Preserve momentum", "build-claude"] {
        assert!(order.contains(fact));
    }
    fs::write(prior.join("reply.json"), r#"{"status":"approve"}"#)?;
    assert!(project::edit(&p, |s| s.collect(&p)).is_err());
    assert_eq!(project::load(&p)?.phase, Phase::Build);
    assert!(answer(&p, json!({"ticket":"old","status":"submit","evidence":"x"})).is_err());
    Ok(())
}
#[test]
fn builder_cannot_self_approve_or_replace_plan() -> Result<()> {
    let p = new(false)?;
    plan(&p)?;
    prepare(&p)?;
    for msg in [
        json!({"status":"approve","evidence":"OK"}),
        json!({"status":"plan","decision":"do over"}),
        json!({"status":"submit"}),
        json!({"status":"submit","evidence":"test","tasks":[{"title":"rogue","acceptance":"none"}]}),
    ] {
        assert!(answer(&p, msg).is_err());
        assert_eq!(project::load(&p)?.queue[0].title, "Glide");
    }
    answer(&p, json!({"status":"request_split"}))?;
    assert_eq!(project::load(&p)?.agent(), "claude");
    prepare(&p)?;
    answer(
        &p,
        json!({"status":"split","decision":"Split controls from physics","tasks":[{"title":"Read Space","acceptance":"input detected"},{"title":"Motion","acceptance":"moves"}]}),
    )?;
    let q = project::load(&p)?.queue;
    assert_eq!(q.len(), 2);
    assert!(q[1].acceptance.contains("Space glides"));
    Ok(())
}
#[test]
fn references_pinned_trace_hidden_and_approval_requires_passing_tests() -> Result<()> {
    let p = new(true)?;
    let case = p.join("reference/case.json");
    fs::write(&case, sample().to_string())?;
    plan(&p)?;
    let t = prepare(&p)?;
    assert!(inspect::json_at(&t.join("replay-input.json"))?.get("trace").is_none());
    let ux = json!({"budget_ms":100,"events":[{"action":"glide","input_ms":5,"feedback_ms":35,"expected":"flying","reached":"flying"}]});
    fs::write(t.join("observed.json"), json!({"trace":[0],"tapeUsed":1}).to_string())?;
    fs::write(t.join("ux.json"), ux.to_string())?;
    let sent = json!({"status":"submit","evidence":"Replay on test map"});
    let s = answer(&p, sent.clone())?;
    assert_eq!(s.phase, Phase::Build);
    assert_eq!(s.report["replay"]["passed"], false);
    let t = prepare(&p)?;
    fs::write(t.join("observed.json"), json!({"trace":sample()["trace"],"tapeUsed":1}).to_string())?;
    fs::write(t.join("ux.json"), ux.to_string())?;
    let s = answer(&p, sent)?;
    assert_eq!(s.phase, Phase::Review);
    assert_eq!(s.agent(), "claude");
    prepare(&p)?;
    let s = answer(&p, json!({"status":"approve","evidence":"Ran landing regression","decision":"Glide accepted"}))?;
    assert_eq!(s.phase, Phase::Done);
    assert!(prepare(&p).is_err());
    assert_eq!(s.completed.len(), 1);
    Ok(())
}
#[test]
fn drift_on_disk_and_concurrent_writers_stop() -> Result<()> {
    let p = new(false)?;
    plan(&p)?;
    project::edit(&p, |_| {
        assert!(project::edit(&p, |s| s.prepare(&p)).is_err());
        Ok(())
    })?;
    fs::write(p.join("reference/GAME.md"), "Changed after plan")?;
    assert!(prepare(&p).is_err());
    assert!(project::init(&p, "replace", Builder::Claude, false).is_err());
    Ok(())
}
#[test]
fn ux_is_not_passed_for_slow_missing_or_wrong_feedback() -> Result<()> {
    let ux = json!({"budget_ms":100,"events":[{"action":"start","input_ms":20,"feedback_ms":200,"expected":"in","reached":"in"},{"action":"resume","input_ms":300,"feedback_ms":null,"expected":"in","reached":"menu"},{"action":"retry","input_ms":700,"feedback_ms":705,"expected":"spawn","reached":"menu"}]});
    let v = inspect::inspect(&ux)?;
    assert_eq!(v["passed"], false);
    assert_eq!(v["problems"], 3);
    assert_eq!(v["p95_ms"], 180);
    assert!(inspect::inspect(&json!({"budget_ms":150,"events":[]})).is_err());
    Ok(())
}
#[test]
fn recorded_case_detects_nested_difference_and_random_consumption() -> Result<()> {
    let mut out = json!({"trace":sample()["trace"],"tapeUsed":0});
    assert_eq!(inspect::compare(&sample(), &out)?["passed"], false);
    out["trace"][1]["x"] = json!(5);
    assert!(inspect::compare(&sample(), &out)?["first_difference"].as_str().is_some_and(|v| v.contains("trace[1].x")));
    Ok(())
}
#[test]
fn contract_checks_references_and_bindings() -> Result<()> {
    let mut doc = json!({"evidence":[{"id":"e1"}],"observable_requirements":[{"id":"r1","evidence_refs":["e1"]}],"reference_checkpoints":[{"id":"c1","requirement_ids":["r1"]}],"input_timeline":{"controls":{"jump":"Space"},"actions":[{"t":1.2,"action":"jump"}]}});
    assert_eq!(inspect::design(&doc)?["requirements"], 1);
    doc["input_timeline"]["actions"][0]["action"] = json!("fly");
    assert!(inspect::design(&doc).is_err());
    doc["input_timeline"] = Value::Null;
    doc["observable_requirements"][0]["evidence_refs"] = json!(["unknown"]);
    assert!(inspect::design(&doc).is_err());
    Ok(())
}

#[test]
fn interrupted_progress_returns_even_when_no_reply_was_written() -> Result<()> {
    let p = new(false)?;
    let old = prepare(&p)?;
    fs::write(old.join("progress.md"), "Verified the launch menu. Next measure restart latency.")?;
    project::edit(&p, |s| s.handoff(&p, Builder::Codex, "Claude context ended"))?;
    let next = prepare(&p)?;
    assert!(fs::read_to_string(next.join("ORDER.md"))?.contains("measure restart latency"));
    Ok(())
}
#[test]
fn review_refuses_implementation_that_changed_after_submit() -> Result<()> {
    let p = new(false)?;
    plan(&p)?;
    prepare(&p)?;
    fs::write(super::workspace(&p).join("app/motion.rs"), "// the submitted version")?;
    answer(&p, json!({"status":"submit","evidence":"motion test"}))?;
    prepare(&p)?;
    fs::write(super::workspace(&p).join("app/changed.rs"), "// extra work")?;
    assert!(answer(&p, json!({"status":"approve","evidence":"old report","decision":"approve"})).is_err());
    let s = answer(&p, json!({"status":"revise","evidence":"different app","decision":"repeat the test"}))?;
    assert_eq!(s.phase, Phase::Build);
    assert!(s.completed.is_empty());
    Ok(())
}
#[test]
fn craft_bundle_sends_only_summary_fields_to_the_workspace() -> Result<()> {
    let p = new(false)?;
    let data = json!({"format":"craft-anything-evidence-bundle","version":1,"records":[{"id":"ev_demo","operation":"headless_observation","result":"private raw body","summary":"private summary","carries_target_content":true}],"unknowns":[]});
    fs::write(p.join("reference/craft-evidence.json"), data.to_string())?;
    let t = prepare(&p)?;
    let index = fs::read_to_string(t.join("craft-index.json"))?;
    assert!(!index.contains("private"));
    assert!(index.contains("ev_demo"));
    assert!(!t.join("craft-evidence.json").exists());
    Ok(())
}
#[test]
fn identical_checkpoint_cannot_loop_and_lead_cannot_write_the_app() -> Result<()> {
    let p = new(false)?;
    prepare(&p)?;
    answer(&p, json!({"status":"checkpoint","summary":"stuck on menu"}))?;
    prepare(&p)?;
    assert!(answer(&p, json!({"status":"checkpoint","summary":"stuck on menu"})).is_err());
    fs::write(super::workspace(&p).join("app/not-permitted.txt"), "no")?;
    assert!(answer(&p, json!({"status":"checkpoint","summary":"changed it"})).is_err());
    Ok(())
}

#[test]
fn detailed_criteria_survive_handoff_and_have_a_distinct_limit_error() -> Result<()> {
    let p = new(false)?;
    prepare(&p)?;
    let plan = |text: String| json!({"status":"plan","decision":"Measure input response","tasks":[{"title":"Control loop","acceptance":text}]});
    let bad = answer(&p, plan("a".repeat(4097))).expect_err("Must bound an individual task").to_string();
    assert!(bad.contains("acceptance") && bad.contains("4097"));
    let criteria = "Confirm every recorded frame. ".repeat(43) + "Check reset.";
    let saved = answer(&p, plan(criteria.clone()))?;
    assert_eq!(saved.queue[0].acceptance, criteria);
    let folder = prepare(&p)?;
    assert!(fs::read_to_string(folder.join("ORDER.md"))?.contains(&criteria));
    Ok(())
}

#[test]
fn native_coordinator_drives_real_project_folder_and_checks_ux() -> Result<()> {
    let p = new(true)?;
    let mut roles = Vec::new();
    let mut events = Vec::new();
    let output = project::edit(&p, |state| {
        super::drive(&p, state, Builder::Codex, "Build a keyboard test", &super::CancelToken::default(), &mut |text| events.push(text), |s| {
            let id = s.ticket.as_deref().ok_or("missing order")?;
            let dir = project::ticket_dir(&p, id);
            let packet = fs::read_to_string(dir.join("ORDER.md"))?;
            let brief: Value = serde_json::from_str(&fs::read_to_string(dir.join("craft.json"))?)?;
            assert_eq!(brief["brief"], "Build a keyboard test");
            assert!(packet.contains(&format!(".craft-team/turns/{id}/reply.json")));
            roles.push((s.phase, s.agent()));
            let mut msg = match s.phase {
                Phase::Study => json!({"status":"plan","tasks":[{"title":"Glide","acceptance":"Space glides"}],"decision":"Keyboard"}),
                Phase::Build => {
                    fs::write(super::workspace(&p).join("app/controls.txt"), "Space = glide")?;
                    let ux = json!({"budget_ms":50,"events":[{"action":"Space","input_ms":2,"feedback_ms":21,"expected":"glide","reached":"glide"}]});
                    fs::write(dir.join("ux.json"), ux.to_string())?;
                    json!({"status":"submit","evidence":"Space triggered glide after 19 ms."})
                }
                Phase::Review => {
                    assert_eq!(s.report["ux"]["passed"], true);
                    json!({"status":"approve","decision":"Input check passed","evidence":"Glide under 50 ms."})
                }
                _ => return Err("unexpected dispatch".into()),
            };
            msg["ticket"] = json!(id);
            msg["summary"] = json!("Checked glide.");
            fs::write(dir.join("reply.json"), msg.to_string())?;
            Ok(())
        })
    })?;
    assert!(output.contains("approve"));
    assert_eq!(roles, [(Phase::Study, "claude"), (Phase::Build, "codex"), (Phase::Review, "claude")]);
    assert_eq!(project::load(&p)?.completed.len(), 1);
    assert_eq!(events.len(), 5);
    assert!(events.iter().any(|e| e.contains("p95 19 ms")));
    assert!(super::workspace(&p).join("app/controls.txt").is_file());
    assert!(!p.join("workspace").exists());
    Ok(())
}

#[test]
fn interrupted_native_order_continues_with_new_builder_without_replanning() -> Result<()> {
    let p = new(false)?;
    plan(&p)?;
    let stop = super::CancelToken::default();
    let first = project::edit(&p, |s| {
        super::drive(&p, s, Builder::Codex, "Glide", &stop, &mut |_| {}, |s| {
            let dir = project::ticket_dir(&p, s.ticket.as_deref().ok_or("ticket")?);
            fs::write(dir.join("progress.md"), "Keyboard verified. Next check gamepad.")?;
            stop.cancel();
            Ok(())
        })
    });
    assert!(first.is_err());
    let previous = project::load(&p)?.ticket;
    let mut seen = Vec::new();
    let second = project::edit(&p, |s| {
        super::drive(&p, s, Builder::Claude, "Glide", &super::CancelToken::default(), &mut |_| {}, |s| {
            let dir = project::ticket_dir(&p, s.ticket.as_deref().ok_or("ticket")?);
            assert_ne!(previous, s.ticket);
            assert_eq!(s.phase, Phase::Build);
            let body = fs::read_to_string(dir.join("ORDER.md"))?;
            assert!(body.contains("Next check gamepad") && body.contains("Space glides"));
            seen.push(s.role());
            Err("stop the test here".into())
        })
    });
    assert!(second.is_err());
    assert_eq!(seen, ["build-claude"]);
    Ok(())
}

#[test]
fn split_retains_original_acceptance_and_stays_under_lead_control() -> Result<()> {
    let p = new(false)?;
    plan(&p)?;
    prepare(&p)?;
    let s = answer(&p, json!({"status":"request_split","summary":"Need smaller steps."}))?;
    assert_eq!(s.role(), "lead-claude");
    prepare(&p)?;
    let s = answer(
        &p,
        json!({"status":"split","decision":"Separate input from output","tasks":[
            {"title":"Press","acceptance":"Recognize key"},{"title":"Move","acceptance":"Update state"}
        ]}),
    )?;
    assert_eq!(s.queue.len(), 2);
    assert!(s.queue[1].acceptance.contains("Space glides"));
    assert_eq!(s.role(), "build-codex");
    Ok(())
}

#[test]
fn team_fails_closed_on_key_billing_or_unknown_status() {
    assert!(super::verify_accounts(Some(crate::Billing::ApiKey)).is_err());
    assert!(super::verify_accounts(None).is_err());
    assert!(super::verify_accounts(Some(crate::Billing::Subscription)).is_ok());
}

#[test]
fn independent_lead_and_builder_profiles_never_silently_switch() {
    let mut cfg = crate::AiConfig::default();
    for (name, model) in [("Claude Studio", "claude-code"), ("Codex Personal", "codex"), ("Claude QA", "claude-code")] {
        cfg.upsert(crate::BackendEntry {
            config: crate::BackendConfig {
                name: name.into(),
                model: model.into(),
                kind: crate::BackendKind::AgentCli,
                base_url: None,
                ssh_host: None,
                enabled: true,
            },
            options: Default::default(),
        });
    }
    assert_eq!(super::lead_for(&cfg, Some("Claude QA")).unwrap().config.name, "Claude QA");
    assert!(super::lead_for(&cfg, Some("Codex Personal")).is_err());
    assert!(super::lead_for(&cfg, Some("removed account")).is_err());
}

#[test]
fn named_game_assets_are_local_and_pinned() -> Result<()> {
    let holder = new(false)?;
    let base = holder.join("sample");
    fs::create_dir_all(base.join("assets"))?;
    fs::write(base.join("game-assets.json"), r#"["cat.glb"]"#)?;
    let doc = br#"{"asset":{"version":"2.0"}} "#;
    let mut glb = b"glTF\x02\0\0\0".to_vec();
    glb.extend(((doc.len() + 20) as u32).to_le_bytes());
    glb.extend((doc.len() as u32).to_le_bytes());
    glb.extend(b"JSON");
    glb.extend(doc);
    fs::write(base.join("assets/cat.glb"), glb)?;
    super::reference::stage(&base, &base)?;
    let root = base.join(".craft-team");
    project::init(&root, "My cat", Builder::Codex, true)?;
    super::reference::attach(&root)?;
    assert!(prepare(&root)?.join("GAME.md").is_file());
    fs::rename(base.join(".game-input/assets/cat.glb"), base.join("moved.glb"))?;
    assert!(super::reference::verify(&root).is_err());
    let other = holder.join("reject");
    fs::create_dir(&other)?;
    fs::write(other.join("game-assets.json"), r#"["../cat.glb"]"#)?;
    assert!(super::reference::stage(&other, &other).is_err());
    Ok(())
}

#[test]
#[ignore = "Optional local video integration with FFmpeg, ffprobe and a trusted Recreate-AAA checkout"]
fn local_video_reference() -> Result<()> {
    use craft_anything_platform::process::Process;
    let base = new(false)?.join("movie");
    fs::create_dir(&base)?;
    let file = base.join("video.mp4");
    Process::new(craft_anything_platform::which("ffmpeg").ok_or("Need ffmpeg")?)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=240x136:rate=12:duration=3",
            "-pix_fmt",
            "yuv420p",
            "-threads",
            "1",
            "-c:v",
            "mpeg4",
        ])
        .arg(&file)
        .timeout(std::time::Duration::from_secs(25))
        .run_checked()?;
    let shots = base.join("timeline");
    fs::create_dir(&shots)?;
    let v = super::motion::study(std::slice::from_ref(&file), &shots)?;
    assert_eq!(v["clips"][0]["source_frames"], 36);
    assert_eq!(v["frames"][0]["indices"][15], 35);
    let burst = v["frames"][1]["seconds_by_cell"].as_array().unwrap();
    assert_eq!(burst.len(), 16);
    assert!((burst[15].as_f64().unwrap() - burst[0].as_f64().unwrap() - 1.25).abs() < 0.0001);
    super::reference::stage(&base, &file)?;
    let root = base.join(".craft-team");
    project::init(&root, "Use my original story", Builder::Codex, true)?;
    super::reference::attach(&root)?;
    project::edit(&root, |s| super::skills::enable(&root, s, "Godot", &root.join("defaults")))?;
    let turn = prepare(&root)?;
    let route = project::load(&root)?.routing.unwrap();
    assert_eq!(route.active, vec!["ffmpeg-skill", "video-to-game-understanding", "graphify", "ponytail"]);
    assert_eq!(route.engine, "engine-godot");
    let v: Value = serde_json::from_str(&fs::read_to_string(base.join(".game-input/manifest.json"))?)?;
    assert_eq!(v["video"]["frames"].as_array().unwrap().len(), 6);
    if std::env::var_os("CRAFT_RECREATE_AAA").is_some() {
        assert_eq!(v["video"]["sampler"], "Recreate-AAA");
    }
    assert!(fs::read_to_string(turn.join("GAME.md"))?.contains("shot-06.png"));
    fs::rename(base.join(".game-input/shot-03.png"), base.join("moved.png"))?;
    assert!(super::reference::verify(&root).is_err());
    Ok(())
}

#[test]
fn ux_accepts_fractional_ms_and_requires_the_observed_state() -> Result<()> {
    let mut ux = json!({"budget_ms":2,"events":[{"action":"tap","input_ms":1.25,"feedback_ms":2.75,"expected":"home","reached":"home"}]});
    assert_eq!(inspect::inspect(&ux)?["p95_ms"], 1.5);
    ux["events"][0]["feedback_ms"] = json!(3.251);
    assert_eq!(inspect::inspect(&ux)?["passed"], false);
    ux["events"][0]["reached"] = json!(true);
    assert!(inspect::inspect(&ux).is_err());
    Ok(())
}

#[test]
fn long_owner_request_is_still_readable_after_an_interrupted_study() -> Result<()> {
    let root = new(false)?.join("original/.craft-team");
    let goal = format!("{}END OF STORY", "coast ".repeat(400));
    let team = super::Team {
        root: root.clone(),
        stack: String::new(),
        goal: goal.clone(),
        game: true,
        deep: false,
        standby_codex: false,
        pause_after_decode: false,
        pause_after_analysis: false,
        pause_at_checkpoint: false,
    };
    let config =
        crate::BackendConfig { name: "Codex".into(), model: "codex".into(), kind: crate::BackendKind::AgentCli, base_url: None, ssh_host: None, enabled: true };
    let mut orders = 0;
    for prompt in ["Original", "Continue"] {
        let stop = super::CancelToken::default();
        let result = team.run(
            &config,
            prompt,
            &stop,
            |_| {},
            |is_builder, _| {
                assert!(!is_builder);
                orders += 1;
                let dir = project::ticket_dir(&root, &project::load(&root).unwrap().ticket.unwrap());
                assert_eq!(fs::read_to_string(dir.join("owner-goal.txt")).unwrap(), goal);
                assert!(fs::read_to_string(dir.join("ORDER.md")).unwrap().contains("owner-goal.txt"));
                stop.cancel();
                stop.check().map(|_| super::Outcome::Completed)
            },
        );
        assert!(result.is_err());
    }
    assert_eq!(orders, 2);
    Ok(())
}

/// Exercise the same four checks as the build worker on a trusted local package.
/// No active project or agent session is opened. Always work in a fresh copy.
#[test]
#[ignore = "Requires an explicitly trusted local game package and permission to run it"]
fn local_packaged_game() -> Result<()> {
    use craft_anything_engine::workspace::{TargetRef, Workspace};
    let dir = PathBuf::from(std::env::var_os("CRAFT_TEST_GAME_PACKAGE").ok_or("Set CRAFT_TEST_GAME_PACKAGE")?);
    let project_dir = PathBuf::from(std::env::var_os("CRAFT_TEAM_TEST_DIR").ok_or("Set CRAFT_TEAM_TEST_DIR")?);
    let mut ws = Workspace::create(&project_dir, "Team game", "Play an original game in plain HTML and CSS", TargetRef::None)?;
    ws.manifest.stack = "Plain HTML and CSS".into();
    fs::create_dir_all(ws.app_dir().join("Build"))?;
    for file in ["index.html", "runtime.cjs", "test.cjs", "rules.js", "mechanics.json", "Build/Pijar.exe"] {
        fs::copy(dir.join(file), ws.app_dir().join(file))?;
    }
    let checks = super::super::tests::check_worker(&ws, false).run_checks(&ws, &super::super::kinds::GameKind, 1)?;
    eprintln!("Checked {}", ws.root.display());
    for c in &checks {
        eprintln!("{} {} {}", c.check, c.passed, c.note);
    }
    assert_eq!(checks.iter().map(|c| c.check.as_str()).collect::<Vec<_>>(), ["build", "app-screenshot", "game-self-test", "mechanics"]);
    assert!(checks.iter().all(|c| c.passed && !c.skipped));
    Ok(())
}

fn with_skills(root: &Path, mut msg: Value) -> Result<Value> {
    let s = project::load(root)?;
    let dir = project::ticket_dir(root, s.ticket.as_deref().ok_or("Missing ticket")?);
    let text = fs::read_to_string(dir.join("SKILLS.md"))?;
    msg["skill_receipt"] = json!(text.split_whitespace().last().unwrap());
    msg["skill_use"] = json!({});
    for id in s.routing.ok_or("Missing assignment")?.active {
        msg["skill_use"][id] = json!("Checked glider position in the replay");
    }
    Ok(msg)
}
fn routed_plan() -> Value {
    json!({"status":"plan","decision":"Keep current controls","tasks":[{"title":"Flight","acceptance":"Show HUD and restart","skills":["threejs-interaction"]}]})
}
#[test]
fn role_assignment_survives_switch_and_rejects_stale_receipts() -> Result<()> {
    let p = new(false)?;
    let config = p.join("approved.json");
    let dir = p.join("approved/threejs-interaction");
    fs::create_dir_all(&dir)?;
    let guide = dir.join("SKILL.md");
    let content = "unapproved text\nSelected pointer method\n";
    fs::write(&guide, content)?;
    fs::write(&config, json!({"threejs-interaction":{"file":guide,"sha256":super::hash(content.as_bytes()),"lines":[[2,2]]}}).to_string())?;
    fs::write(&guide, "Changed")?;
    assert!(project::edit(&p, |s| super::skills::enable(&p, s, "HTML", &config)).is_err());
    fs::write(&guide, content)?;
    project::edit(&p, |s| super::skills::enable(&p, s, "HTML", &config))?;
    fs::rename(&guide, dir.join("unavailable"))?;
    let lead = prepare(&p)?;
    assert!(!fs::read_to_string(lead.join("SKILLS.md"))?.contains("Selected pointer"));
    assert!(answer(&p, routed_plan()).is_err());
    let mut wrong = routed_plan();
    wrong["tasks"][0]["skills"] = json!(["../unsafe"]);
    assert!(answer(&p, with_skills(&p, wrong)?).is_err());
    answer(&p, with_skills(&p, routed_plan())?)?;
    let first = prepare(&p)?;
    let packet = fs::read_to_string(first.join("SKILLS.md"))?;
    assert!(packet.contains("Selected pointer method") && !packet.contains("unapproved text"));
    let cp = with_skills(&p, json!({"status":"checkpoint","summary":"Suar 6412","lesson":"Verify glider on reset"}))?;
    let mut wrong = cp.clone();
    wrong["skill_use"]["builder-progress"] = json!("  ");
    assert!(answer(&p, wrong).is_err());
    let prior = answer(&p, cp.clone())?.routing.unwrap();
    project::edit(&p, |s| s.handoff(&p, Builder::Claude, "Complete landing"))?;
    let next = prepare(&p)?;
    let current = project::load(&p)?;
    assert_eq!(current.role(), "build-claude");
    let route = current.routing.unwrap();
    assert_eq!(route.digest, prior.digest);
    assert_eq!(route.active, prior.active);
    for k in ["engine-web", "ui-inspector", "ux-inspector", "threejs-interaction", "builder-progress", "graphify", "ponytail"] {
        assert!(route.active.iter().any(|v| v == k))
    }
    let outline = fs::read_to_string(next.join("GRAPH.md"))?;
    assert!(outline.contains("n0 checkpoint --pending-->") && outline.contains("index.json"));
    let graph = fs::read_to_string(next.join("graph.json"))?;
    let captured = with_skills(&p, json!({"status":"submit","evidence":"glide test"}))?;
    fs::write(next.join("graph.json"), "{}")?;
    assert!(answer(&p, captured).is_err());
    fs::write(next.join("graph.json"), &graph)?;
    assert!(graph.contains("Suar 6412") && graph.contains("Verify glider") && graph.contains("build-claude"));
    let order = fs::read_to_string(next.join("ORDER.md"))?;
    assert!(order.contains("Suar 6412") && order.contains("Verify glider") && order.contains("Checked glider"));
    assert!(fs::read_to_string(next.join("CHECKPOINT.md"))?.contains("Suar 6412"));
    assert!(fs::read_to_string(next.join("LESSONS.md"))?.contains("Verify glider"));
    assert!(answer(&p, cp).is_err());
    answer(&p, with_skills(&p, json!({"status":"submit","evidence":"glide test"}))?)?;
    let review = prepare(&p)?;
    assert_eq!(project::load(&p)?.role(), "qa-claude");
    let reply = with_skills(&p, json!({"status":"approve","decision":"Keep controls","evidence":"Glide passed"}))?;
    fs::write(review.join("SKILLS.md"), packet)?;
    assert!(answer(&p, reply).is_err());
    assert!(super::status(p.parent().unwrap()).is_ok());
    fs::write(p.join("memory/skill-catalog.json"), "{}")?;
    assert!(super::status(p.parent().unwrap()).is_err());
    Ok(())
}
#[test]
fn separate_evidence_roles_cannot_issue_plans_or_read_expected_states() -> Result<()> {
    let folder = new(true)?;
    let base = folder.join("trial");
    fs::create_dir(&base)?;
    let p = base.join(".craft-team");
    let input = folder.join("demo");
    fs::create_dir(&input)?;
    let data = json!({"format":"craft-anything-evidence-bundle","version":1,"records":[{"id":"e1","operation":"ghidra_headless","result":"raw hidden","summary":"sensitive","carries_target_content":true}],"unknowns":[]});
    fs::write(input.join("craft-evidence.json"), data.to_string())?;
    let mut raw = sample();
    raw["trace"][0] = json!({"x":0,"marker":"expected only"});
    fs::write(input.join("case.json"), raw.to_string())?;
    super::reference::stage(&base, &input)?;
    project::init(&p, "Glide", Builder::Codex, true)?;
    super::reference::attach(&p)?;
    for path in [base.join(".game-input"), p.join("reference")] {
        assert!(!fs::read_to_string(path.join("case.json"))?.contains("expected only"));
        let saved = fs::read_to_string(path.join("craft-evidence.json"))?;
        assert!(!saved.contains("raw hidden") && !saved.contains("sensitive"));
    }
    project::edit(&p, |s| super::skills::enable(&p, s, "HTML", &p.join("defaults")))?;
    let decoder = prepare(&p)?;
    assert!(!decoder.join("replay-input.json").exists());
    assert!(fs::read_to_string(decoder.join("SKILLS.md"))?.contains("leanrea"));
    assert!(answer(&p, with_skills(&p, routed_plan())?).is_err());
    let report = json!({"status":"report","summary":"inspected","evidence":"record e1"});
    answer(&p, with_skills(&p, report.clone())?)?;
    let analyst = prepare(&p)?;
    assert_eq!(project::load(&p)?.role(), "analyst-claude");
    let replay = inspect::json_at(&analyst.join("replay-input.json"))?;
    assert!(replay.get("trace").is_none() && replay.get("frame_hashes").is_none());
    assert!(fs::read_to_string(analyst.join("SKILLS.md"))?.contains("rea-games"));
    answer(&p, with_skills(&p, report)?)?;
    let planner = prepare(&p)?;
    let order = fs::read_to_string(planner.join("ORDER.md"))?;
    assert!(order.contains("decoder-claude") && order.contains("analyst-claude"));
    assert_eq!(project::load(&p)?.role(), "lead-claude");
    Ok(())
}
#[test]
fn hidden_replay_compares_semantics_order_and_tape() -> Result<()> {
    let mut case = sample();
    case["trace"][0] = json!({"y":false,"x":0.0});
    let mut observed = json!({"trace":case["trace"],"tapeUsed":1});
    let hidden = inspect::stage_case(case)?;
    observed["trace"][0] = json!({"x":0,"y":false});
    assert_eq!(inspect::compare(&hidden, &observed)?["passed"], true);
    observed["tapeUsed"] = json!(0);
    assert_eq!(inspect::compare(&hidden, &observed)?["passed"], false);
    observed["tapeUsed"] = json!(1);
    observed["trace"][1]["x"] = json!(2);
    assert_eq!(inspect::compare(&hidden, &observed)?["passed"], false);
    observed["trace"] = json!([]);
    assert_eq!(inspect::compare(&hidden, &observed)?["passed"], false);
    Ok(())
}

#[test]
fn automatic_skills_preserve_split_and_explicit_engine() -> Result<()> {
    let p = new(true)?;
    project::edit(&p, |s| super::skills::enable(&p, s, "Trusted community project in UE5", &p.join("default")))?;
    prepare(&p)?;
    let mut plan = routed_plan();
    plan["tasks"][0]["skills"] = json!(["ux-inspector"]);
    let s = answer(&p, with_skills(&p, plan)?)?;
    assert_eq!(s.routing.unwrap().engine, "engine-unreal");
    prepare(&p)?;
    answer(&p, with_skills(&p, json!({"status":"request_split","summary":"Need to separate controls from the camera"}))?)?;
    prepare(&p)?;
    let s = answer(
        &p,
        with_skills(
            &p,
            json!({"status":"split","decision":"Review both pieces","tasks":[{"title":"Controls","acceptance":"Keys work"},{"title":"Camera","acceptance":"Tracks glider","skills":["ui-inspector"]}]}),
        )?,
    )?;
    assert_eq!(s.queue[0].skills, vec!["ux-inspector"]);
    assert_eq!(s.queue[1].skills, vec!["ui-inspector", "ux-inspector"]);
    prepare(&p)?;
    let active = project::load(&p)?.routing.unwrap().active;
    for id in ["builder-progress", "engine-unreal", "ux-inspector", "game-sinematik-aaa"] {
        assert!(active.iter().any(|k| k == id));
    }
    Ok(())
}

#[test]
fn transfer_requires_typed_capacity_and_opt_in() {
    use crate::{FailureKind as F, TurnFailure};
    let attempt =
        |kind, enabled| super::outcome(Err(super::ToolError::invalid("usage limit or context limit in untrusted text")), Some(TurnFailure::new(kind)), enabled);
    for kind in [F::UsageLimit, F::ContextLimit] {
        assert!(attempt(kind, false).is_err());
        assert!(matches!(attempt(kind, true), Ok(super::Outcome::Capacity(_))));
    }
    for kind in [F::Authentication, F::Billing, F::RateLimited, F::Configuration, F::ToolsUnavailable, F::MissingProgram, F::Transient, F::Unknown] {
        assert!(attempt(kind, true).is_err());
    }
    assert!(matches!(super::outcome(Ok("hit usage limit".into()), Some(TurnFailure::new(F::UsageLimit)), true), Ok(super::Outcome::Completed)));
    assert_eq!(TurnFailure::claude("context_length_exceeded").kind, F::ContextLimit);
}

fn test_codex() -> crate::BackendConfig {
    crate::BackendConfig { name: "Codex".into(), model: "codex".into(), kind: crate::BackendKind::AgentCli, base_url: None, ssh_host: None, enabled: true }
}

#[test]
fn interrupted_lead_does_not_accept_stale_replies_or_changed_apps() -> Result<()> {
    for mode in ["late", "cancel", "edited", "finished", "partial", "changed-packet"] {
        let root = new(false)?;
        fs::write(root.join("mode.txt"), "clean-room")?;
        let team = super::Team {
            root: root.clone(),
            goal: "Keep keyboard".into(),
            stack: "HTML".into(),
            game: false,
            deep: false,
            standby_codex: true,
            pause_at_checkpoint: false,
            pause_after_decode: false,
            pause_after_analysis: false,
        };
        let mut calls = 0;
        let mut previous = PathBuf::new();
        let stop = super::CancelToken::default();
        let result = team.run(
            &test_codex(),
            "Continue",
            &stop,
            |_| {},
            |codex, _| {
                calls += 1;
                let s = project::load(&root).unwrap();
                let dir = project::ticket_dir(&root, s.ticket.as_deref().unwrap());
                if calls == 1 {
                    assert!(!codex);
                    let mut answer = with_skills(&root, routed_plan()).unwrap();
                    answer["ticket"] = json!(s.ticket);
                    answer["summary"] = json!("Preserve input.");
                    match mode {
                        "edited" => fs::write(super::workspace(&root).join("app/stowaway.txt"), "unexpected").unwrap(),
                        "changed-packet" => fs::write(dir.join("SKILLS.md"), "changed").unwrap(),
                        "finished" => fs::write(dir.join("reply.json"), answer.to_string()).unwrap(),
                        "partial" => fs::write(dir.join("reply.json"), "{\"ticket\":").unwrap(),
                        "cancel" => stop.cancel(),
                        _ => {}
                    }
                    previous = dir;
                    return Ok(super::Outcome::Capacity("context limit"));
                }
                assert!(codex);
                if mode == "finished" {
                    assert_eq!(s.phase, Phase::Build);
                    assert!(s.takeover.is_none());
                } else {
                    assert_eq!(s.role(), "lead-codex");
                    assert_ne!(dir, previous);
                    if mode == "late" {
                        fs::write(previous.join("reply.json"), r#"{"status":"approve"}"#).unwrap();
                    }
                }
                Err(super::ToolError::invalid("Simulated standby unavailable"))
            },
        );
        assert!(result.is_err());
        let s = project::load(&root)?;
        assert_eq!(s.takeover.is_some(), matches!(mode, "late" | "partial"));
        assert_eq!(calls, if matches!(mode, "edited" | "cancel" | "changed-packet") { 1 } else { 2 });
        assert!(s.completed.is_empty());
        if s.takeover.is_some() {
            let mut other = test_codex();
            other.name = "Other profile".into();
            assert!(team.run(&other, "Continue", &super::CancelToken::default(), |_| {}, |_, _| panic!("profile changed")).is_err());
        }
    }
    Ok(())
}

#[test]
fn large_game_quota_switch_preserves_review_across_restarts() -> Result<()> {
    use crate::{FailureKind, TurnFailure};
    let root = new(true)?;
    let base = super::workspace(&root);
    let app = base.join("app");
    fs::write(root.join("mode.txt"), "clean-room")?;
    // The real team engine and disk journal run here. Only the provider replies are scripted.
    let team = super::Team {
        root: root.clone(),
        goal: "Original island game".into(),
        stack: "HTML".into(),
        game: true,
        deep: false,
        standby_codex: true,
        pause_at_checkpoint: false,
        pause_after_decode: false,
        pause_after_analysis: false,
    };
    let mut events = Vec::new();
    let mut log = Vec::new();
    let mut jobs = Vec::new();
    let mut hashes = Vec::new();
    let mut fault = None::<State>;
    let mut resumed = false;
    let mut plans = 0;
    let mut calls = 0;
    let mut receipts = std::collections::BTreeSet::new();
    let mut first_catalog = None;
    for batch in 1..=5 {
        let result=team.run(&test_codex(),"Build 24 connected island maps, keep checkpoints across the handoff",&super::CancelToken::default(),|e|events.push(e),|codex,_|{
            calls+=1;
            let s=project::load(&root).unwrap();
            let n=s.completed.len()+1;
            let id=s.ticket.as_deref().unwrap();
            let dir=project::ticket_dir(&root,id);
            let order=fs::read_to_string(dir.join("ORDER.md")).unwrap();
            let route=s.routing.as_ref().unwrap();
            assert_eq!(first_catalog.get_or_insert(route.digest.clone()),&route.digest);
            let role=s.role();
            assert_eq!(codex,s.phase==Phase::Build || s.takeover.is_some());
            let mut row=json!({"batch":batch,"dispatch":calls,"ticket":id,"role":role,"phase":s.phase,"approved":s.completed.len(),"pending":s.queue.len(),"active":route.active,"candidate":s.candidate});
            let mut reply=match s.phase{
                Phase::Study=>{
                    plans+=1;
                    let tasks=(1..=24).map(|i|json!({"title":format!("Island {i:02}"),"acceptance":"Check route from start to exit, HUD and input","skills":["ux-inspector"]})).collect::<Vec<_>>();
                    json!({"status":"plan","tasks":tasks,"decision":"Keep the north exit","lesson":"Preserve one route per island"})
                }
                Phase::Build=>{
                    let title=format!("Island {n:02}");
                    assert_eq!(s.queue[0].title,title);
                    let file=app.join(format!("island-{n:02}.json"));
                    assert!(!file.exists(),"a previous island was rebuilt");
                    let tiles=(0usize..1024).map(|k|if k/32==31 || k%32==0 {0}else{(k*17+n*29+k/32)%5}).collect::<Vec<_>>();
                    let data=json!({"name":title,"next":if n<24{Some(n+1)}else{None},"tiles":tiles});
                    fs::write(&file,data.to_string()).unwrap();
                    jobs.push(n);
                    hashes.push(super::hash(&fs::read(&file).unwrap()));
                    if n==24{
                        // Protocol fixture, not a claim about device latency.
                        fs::write(dir.join("ux.json"),json!({"budget_ms":100,"events":[{"action":"synthetic-exit","input_ms":1,"feedback_ms":2,"expected":"arrived","reached":"arrived"}]}).to_string()).unwrap();
                    }
                    json!({"status":"submit","evidence":format!("Island {n} / 1024 cells"),"lesson":"Never overwrite accepted islands"})
                }
                Phase::Review=>{
                    if n==12 && fault.is_none(){
                        assert_eq!(role,"qa-claude");
                        fs::write(dir.join("progress.md"),"Island 12 ready. Check northern route. Checkpoint 842159.").unwrap();
                        row["status"]=json!("simulated_usage_limit");
                        log.push(row);
                        fault=Some(s);
                        let mut parser=crate::cli_agents::StreamParser::new(crate::cli_agents::adapter_for("claude-code"));
                        let _=parser.line(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","rateLimitType":"seven_day"}}"#);
                        let _=parser.line(r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"test capacity event"}]}}"#);
                        let _=parser.line(r#"{"type":"result","is_error":true,"result":"test capacity event"}"#);
                        assert_eq!(parser.failure,Some(TurnFailure::new(FailureKind::UsageLimit)));
                        return super::outcome(Err(super::ToolError::invalid("simulated limit")),parser.failure,true);
                    }
                    if n==12{
                        let old=fault.as_ref().unwrap();
                        assert_eq!(role,"qa-codex");
                        assert_eq!(old.candidate,s.candidate);
                        assert_eq!(old.completed,s.completed);
                        assert_eq!(serde_json::to_value(&old.queue).unwrap(),serde_json::to_value(&s.queue).unwrap());
                        assert_eq!(old.routing.as_ref().unwrap().active,route.active);
                        assert_eq!(old.routing.as_ref().unwrap().last,route.last);
                        assert_ne!(old.ticket,s.ticket);
                        for fact in ["842159","Keep the north exit","Never overwrite accepted islands","Review route 11"]{assert!(order.contains(fact),"{fact}");}
                        assert_eq!(log.last().unwrap()["batch"],batch);
                        resumed=true;
                    }
                    let data=inspect::json_at(&app.join(format!("island-{n:02}.json"))).unwrap();
                    let grid=data["tiles"].as_array().unwrap();
                    assert_eq!(grid.len(),1024);
                    for x in 0..32{assert_eq!(grid[32*x],0);assert_eq!(grid[992+x],0);}
                    json!({"status":"approve","decision":format!("Keep route {n}"),"evidence":"All 63 path positions checked","lesson":format!("Review route {n}")})
                }
                _=>panic!("unexpected dispatch"),
            };
            reply["ticket"]=json!(id);
            reply["summary"]=json!(format!("Island {n}, {role}"));
            reply=with_skills(&root,reply).unwrap();
            assert!(receipts.insert(reply["skill_receipt"].as_str().unwrap().to_string()));
            row["status"]=reply["status"].clone();
            log.push(row);
            fs::write(dir.join("reply.json"),reply.to_string()).unwrap();
            Ok(super::Outcome::Completed)
        });
        if batch < 5 {
            assert!(result.unwrap_err().message.contains("Twelve agent turns saved"));
        } else {
            result?;
        }
    }
    let s = project::load(&root)?;
    assert!(resumed);
    assert_eq!(s.phase, Phase::Done);
    assert_eq!((plans, jobs.len(), calls, receipts.len(), s.completed.len(), s.queue.len()), (1, 24, 50, 49, 24, 0));
    assert_eq!(jobs, (1..=24).collect::<Vec<_>>());
    for n in jobs {
        assert_eq!(hashes[n - 1], super::hash(&fs::read(app.join(format!("island-{n:02}.json")))?));
    }
    assert_eq!(events.iter().filter(|v| v.contains("takes over coordination")).count(), 1);
    let data = json!({"type":"scripted provider simulation / native Craft team and disk memory","plans":plans,"calls":calls,"batches":5,"cells":24576,"approved":s.completed.len(),"remaining":s.queue.len(),"unchanged_map_hashes":hashes,"transfer":s.takeover,"phase":s.phase,"catalog":first_catalog,"turns":log});
    fs::write(base.join("standby.json"), serde_json::to_vec_pretty(&data)?)?;
    println!("CRAFT_STANDBY_TEST_DIR {}", base.display());
    Ok(())
}

#[test]
fn decoder_must_address_all_three_craft_records() -> Result<()> {
    let p = new(true)?;
    let legend = format!("{} / immediate callers", "column ".repeat(52));
    let inventory = json!({"format":"craft-anything-evidence-bundle","version":1,"records":[{"operation":"ghidra_game_format","id":"SYSTEMS","summary":legend}],"unknowns":[]});
    assert_eq!(inspect::evidence_index(&inventory)?["records"][0]["summary"], legend);
    let records = ["PACKAGE", "LAYOUT", "MEDIA"].map(|k| json!({"id":k,"operation":"ghidra_game_format","summary":"Test inventory"}));
    fs::write(
        p.join("reference/craft-evidence.json"),
        json!({"format":"craft-anything-evidence-bundle","version":1,"records":records,"unknowns":[]}).to_string(),
    )?;
    project::edit(&p, |s| super::skills::enable(&p, s, "HTML", &p.join("default")))?;
    fs::write(p.join("reference/GAME.md"), "Reserved for the analyst")?;
    let order = prepare(&p)?;
    let index: Value = serde_json::from_str(&fs::read_to_string(order.join("index.json"))?)?;
    let files = index["reference_files"].as_array().unwrap();
    assert!(files.contains(&json!("craft-index.json")));
    assert!(files.iter().all(|name| order.join(name.as_str().unwrap()).is_file()));
    assert!(!order.join("GAME.md").exists());
    let incomplete = json!({"status":"report","evidence":"PACKAGE only"});
    assert!(answer(&p, with_skills(&p, incomplete)?).is_err());
    let s = answer(
        &p,
        with_skills(&p, json!({"status":"report","evidence":"PACKAGE Windows, LAYOUT mapped category counts, MEDIA pending runtime verification"}))?,
    )?;
    assert_eq!(s.phase, Phase::Study);
    assert_eq!(s.routing.unwrap().notes.len(), 1);
    Ok(())
}

#[test]
fn chart_approval_is_bound_to_its_time_and_cannot_be_swapped() -> Result<()> {
    let root = new(true)?;
    let base = super::workspace(&root);
    let input = base.join(".game-input");
    fs::create_dir(&input)?;
    let sheet = b"stand-in frame data";
    fs::write(input.join("shot-01.png"), sheet)?;
    let manifest = json!({"video":{"sampler":"Craft timeline","frames":[{"file":"shot-01.png","sha256":super::hash(sheet),"clip":"V1","kind":"overview","seconds_by_cell":[0.1,0.5],"indices":[1,5]}]}});
    fs::write(input.join("manifest.json"), manifest.to_string())?;
    super::reference::attach(&root)?;
    project::edit(&root, |s| super::skills::enable(&root, s, "HTML", &root.join("unused")))?;
    let dir = prepare(&root)?;
    assert_eq!(project::load(&root)?.phase, Phase::Analyze);
    assert!(super::game_report(base).is_err());
    let reply = with_skills(&root, json!({"status":"report","summary":"Arc","evidence":"visible pose sequence"}))?;
    assert!(answer(&root, reply.clone()).is_err());
    let observed = json!([{"sheet":"shot-01.png","cell":1,"observation":"Standing"},{"sheet":"shot-01.png","cell":2,"observation":"Landing"}]);
    fs::write(dir.join("observations.json"), observed.to_string())?;
    answer(&root, reply)?;
    let report = super::game_report(base)?;
    assert_eq!(report["timeline"]["observations"][1]["seconds"], 0.5);
    assert_eq!(report["phase"], "Study");
    fs::write(dir.join("motion-report.json"), "{}")?;
    assert!(super::game_report(base).is_err());
    Ok(())
}
