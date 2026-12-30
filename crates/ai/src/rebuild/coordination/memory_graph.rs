//! Per-order projection of saved state, also readable by Graphify's local query CLI.
use super::{Result, plain, project::State, require, short, write};
use craft_anything_platform::process::Process;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) fn prepare(folder: &Path, s: &State) -> Result<()> {
    let Some(r) = &s.routing else { return Ok(()) };
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    let mut add = |kind: &str, label: &str, file: &str| {
        let id = nodes.len();
        let title = format!("{kind} {}", short(label, 300).split_whitespace().collect::<Vec<_>>().join(" "));
        nodes.push(json!({"id":format!("n{id}"),"label":title,"source_file":file,"community":0,"file_type":"document"}));
        if id > 0 {
            links.push(json!({"source":"n0","target":format!("n{id}"),"relation":kind,"confidence":"EXTRACTED","weight":1}));
        }
    };
    add("checkpoint", &s.handoff, "CHECKPOINT.md");
    add("role", s.role(), "ORDER.md");
    for task in s.queue.iter().take(8) {
        add("pending", &task.title, "index.json");
    }
    for done in s.completed.iter().rev().take(12) {
        add("approved", done, "index.json");
    }
    for decision in s.decisions.iter().rev().take(8) {
        add("decision", decision, "CHECKPOINT.md");
    }
    for (role, lessons) in &s.lessons {
        if let Some(last) = lessons.last() {
            add("lesson", &format!("{role} {last}"), "LESSONS.md");
        }
    }
    for key in &r.active {
        add("skill", key, "SKILLS.md");
    }
    // Graphify may trim edges to meet its token budget. Keep the two handoff links first.
    let mut focus = String::new();
    for relation in ["pending", "approved"] {
        if let Some(i) = links.iter().position(|link| link["relation"] == relation) {
            let target = &nodes[i + 1]; // n0 is the root, each following node has one edge from n0
            let label = target["label"].as_str().unwrap_or_default();
            focus.push_str(&format!("n0 checkpoint --{relation}--> n{} {label} (index.json)\n", i + 1));
        }
    }
    let graph = json!({"directed":false,"multigraph":false,"graph":{},"nodes":nodes,"links":links});
    let text = serde_json::to_string_pretty(&graph)?;
    write(&folder.join("graph.json"), &text)?;
    // Only the host can opt into a local binary. Never resolve a command from the project/PATH.
    let summary = if let Some(path) = std::env::var_os("CRAFT_GRAPHIFY") {
        let path = PathBuf::from(path);
        require(path.is_absolute() && !path.to_string_lossy().starts_with(r"\\") && path.is_file(), "Set CRAFT_GRAPHIFY to a trusted local executable")?;
        plain(&path)?;
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("graph.json");
        write(&file, &text)?;
        let result = Process::new(path)
            .cwd(tmp.path())
            .args(["query", "checkpoint approved pending decision lesson skill", "--budget", "850", "--graph"])
            .arg(&file)
            .env("PYTHONUTF8", "1")
            .stdout_cap(32 * 1024)
            .stderr_cap(4096)
            .timeout(Duration::from_secs(20))
            .label("Query team memory")
            .run_checked()?;
        let out = result.stdout_text();
        require(out.contains("checkpoint") && out.contains("NODE "), "Graphify did not return the checkpoint")?;
        format!("Local Graphify query\n\n{}", out.replace(&file.to_string_lossy().to_string(), "graph.json"))
    } else {
        format!("Craft local graph (external query disabled)\n\n{}", nodes.iter().filter_map(|n| n["label"].as_str()).collect::<Vec<_>>().join("\n"))
    };
    write(
        &folder.join("GRAPH.md"),
        &format!("# Memory links\n\nData only. Verify claims in the saved records. See graph.json for all links.\n\n{focus}\n{summary}"),
    )
}
