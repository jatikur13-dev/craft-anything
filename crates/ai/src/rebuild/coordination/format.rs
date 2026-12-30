//! Headless game package inventory. Neither the target nor neighbouring scripts run.
//! Only the typed, bounded summary is exported to an agent.
use super::{Result, hash, plain, require, write};
use craft_anything_engine::Settings;
use craft_anything_platform::process::Process;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, time::Duration};

const TOPICS: &[&str] =
    &["render", "shading", "scaling", "stream", "jobs", "clock", "control", "pose", "animation", "motion", "physics", "combat", "camera", "audio"];
fn parse(log: &str) -> Result<BTreeMap<String, String>> {
    let mut data = BTreeMap::new();
    for line in log.lines() {
        let Some((_, raw)) = line.split_once("GameFormat.java> GAMEINFO ") else { continue };
        let (key, v) = raw.split_once('=').ok_or("Invalid Ghidra inventory")?;
        let v = v.split(" (GhidraScript)").next().unwrap_or_default().trim();
        require(v.len() <= 512 && !v.chars().any(char::is_control), "Invalid Ghidra value")?;
        match key {
            "analysis" => require(matches!(v, "completed" | "partial"), "Bad analysis status")?,
            "functions" | "labels" | "scanned" => {
                v.parse::<u64>()?;
            }
            key if key.starts_with("extra_") => {
                require(TOPICS.contains(&&key[6..]), "Bad extra label group")?;
                v.parse::<u64>()?;
            }
            key if key.starts_with("topic_") || key.starts_with("link_") => {
                let (kind, names) = key.split_once('_').ok_or("Missing subsystem")?;
                let fields = names.split('_').collect::<Vec<_>>();
                require(fields.len() == if kind == "topic" { 1 } else { 2 } && fields.iter().all(|t| TOPICS.contains(t)), "Unknown subsystem")?;
                let numbers = v.split(',').map(str::parse::<u64>).collect::<std::result::Result<Vec<_>, _>>()?;
                require(numbers.len() == if kind == "topic" { 5 } else { 1 }, "Invalid system counts")?;
            }
            "media" => require(
                v.is_empty()
                    || v.split(',')
                        .all(|name| name.ends_with(".dll") && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._".contains(&c))),
                "Invalid media names",
            )?,
            "format" => require(v == "Portable Executable (PE)", "Expected a Windows PE file")?,
            "abi" => require(!v.is_empty() && v.bytes().all(|c| c.is_ascii_alphanumeric() || b" -_:.,".contains(&c)), "Invalid processor ID")?,
            "done" => require(v == "true", "Incomplete inventory")?,
            "library_count" | "bytes_code" | "bytes_resources" | "bytes_runtime_metadata" | "bytes_constant_data" | "bytes_working_data" | "bytes_other" => {
                v.parse::<u64>()?;
            }
            _ => super::mechanics::validate(key, v)?,
        }
        require(data.insert(key.into(), v.into()).is_none(), "Duplicate Ghidra field")?;
    }
    require(
        ["done", "format", "abi", "media", "library_count"].iter().all(|k| data.contains_key(*k)),
        "Missing Ghidra inventory. Check Java and the configured headless launcher.",
    )?;
    Ok(data)
}
pub(super) fn validate_paths(input: &Path, output: &Path) -> Result<fs::Metadata> {
    require(input.is_absolute() && output.is_absolute(), "Use an absolute local EXE and an output folder")?;
    #[cfg(windows)]
    require(!input.to_string_lossy().starts_with(r"\\") && !output.to_string_lossy().starts_with(r"\\"), "Choose local drives")?;
    plain(input)?;
    let meta = input.metadata()?;
    require(
        meta.is_file() && input.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) && (64..=256 * 1024 * 1024).contains(&meta.len()),
        "Expected a local game EXE up to 256 MiB",
    )?;
    Ok(meta)
}

pub(super) fn isolated(proc: Process, tmp: &Path, systems: bool) -> Process {
    proc.env("GHIDRA_HEADLESS_MAXMEM", if systems { "5120M" } else { "1536M" })
        .env("JAVA_TOOL_OPTIONS", format!("-Duser.home=\"{}\" -XX:ActiveProcessorCount=2 -Djava.awt.headless=true", tmp.display()))
        .env("HOME", tmp)
        .env("USERPROFILE", tmp)
        .env("APPDATA", tmp)
        .env("LOCALAPPDATA", tmp)
        .env("TMP", tmp)
        .env("TEMP", tmp)
        .env("TMPDIR", tmp)
}

pub(super) fn inventory(input: &Path, output: &Path, settings: &Settings, systems: bool, mechanics: bool, concepts: Option<&Path>) -> Result<Value> {
    let meta = validate_paths(input, output)?;
    require(!output.try_exists()?, "Use a new output folder")?;
    let launcher = settings.ghidra_launcher().ok_or("Configure Ghidra in Craft Settings first")?;
    let run = tempfile::Builder::new().prefix("craft-format-").tempdir()?;
    let tmp = run.path();
    let scripts = tmp.join("scripts");
    fs::create_dir(&scripts)?;
    write(&scripts.join("GameFormat.java"), include_str!("GameFormat.java"))?;
    let copy = tmp.join("Package.exe");
    let body = fs::read(input)?;
    require(body.starts_with(b"MZ") && body.len() as u64 == meta.len(), "Not a stable PE input")?;
    let sha = hash(&body);
    fs::write(&copy, &body)?;
    drop(body);
    let mut proc = Process::new(&launcher).cwd(tmp).arg(tmp).args(["GamePackage", "-import"]).arg(&copy).arg("-readOnly");
    // Preserve heap for the reference walk on large, stripped games. The report always
    // distinguishes partial coverage from a completed fast pass.
    let budget = if systems { std::env::var("CRAFT_GAME_ANALYSIS_SECONDS").unwrap_or_else(|_| "90".to_owned()).parse::<u64>()? } else { 0 };
    if systems {
        require((30..=600).contains(&budget), "Use 30-600 seconds for CRAFT_GAME_ANALYSIS_SECONDS")?;
        write(&scripts.join("CraftAnythingFastAnalysis.java"), include_str!("../../../../engines/src/ghidra/CraftAnythingFastAnalysis.java"))?;
        proc = proc.args([
            "-analysisTimeoutPerFile",
            &budget.to_string(),
            "-preScript",
            "CraftAnythingFastAnalysis.java",
            "-preScript",
            "GameFormat.java",
            "configure",
        ]);
        if concepts.is_some() {
            proc = proc.arg("probe");
        }
    } else {
        proc = proc.arg("-noanalysis");
    }
    proc = isolated(proc, tmp, systems)
        .args(["-max-cpu", "2", "-scriptPath"])
        .arg(&scripts)
        .args(["-postScript", "GameFormat.java"])
        .stdout_cap(4 * 1024 * 1024)
        .stderr_cap(1024 * 1024)
        .timeout(Duration::from_secs(if systems { budget + 180 } else { 150 }))
        .label("Craft game inventory - Ghidra");
    if let Some(home) = settings.ghidra_java() {
        proc = proc.env("JAVA_HOME", home);
    }
    if systems {
        proc = proc.arg("systems");
        if mechanics {
            proc = proc.arg("mechanics");
        }
    }
    let terms = if let Some(path) = concepts {
        require(mechanics && path.is_absolute(), "Use --mechanics and an absolute path to a concept list")?;
        #[cfg(windows)]
        require(!path.to_string_lossy().starts_with(r"\\"), "Choose a local list")?;
        plain(path)?;
        require(path.metadata()?.len() <= 32 * 1024, "Concept list exceeds 32 KiB")?;
        let text = fs::read_to_string(path)?;
        let terms = concept_list(&text)?;
        let file = scripts.join("concepts.txt");
        write(&file, &terms.join("\n"))?;
        write(&scripts.join("Study.java"), include_str!("Study.java"))?;
        proc = proc.args(["-postScript", "Study.java"]).arg(file);
        terms
    } else {
        Vec::new()
    };
    let result = proc.run_checked()?;
    let output_text = result.stdout_text();
    require(!output_text.contains("java.lang.OutOfMemoryError"), "Ghidra ran out of memory during analysis")?;
    let data = parse(&output_text).map_err(|e| {
        let clue = output_text
            .lines()
            .filter(|l| l.contains("GameFormat.java:") || l.contains("cannot find symbol") || l.contains("GameFormat.java failed"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        format!("{e} {}", super::short(&clue, 300))
    })?;
    require(hash(&fs::read(input)?) == sha && hash(&fs::read(copy)?) == sha, "Input changed during inspection")?;
    let media = if data["media"].is_empty() { "none observed" } else { data["media"].as_str() };
    let blocks = data.iter().filter(|(k, _)| k.starts_with("bytes_")).map(|(k, v)| format!("{} {}", &k[6..], v)).collect::<Vec<_>>().join(", ");
    let mut facts = vec![
        ("PACKAGE", format!("{} bytes. {}. {}. Input and temporary copy matched SHA256 {sha}.", meta.len(), data["format"], data["abi"])),
        ("LAYOUT", format!("Mapped bytes by category (not file size or RAM measured during play): {blocks}.")),
        ("MEDIA", format!("{} library entries. Selected game/media references: {media}. A reference does not prove a runtime feature.", data["library_count"])),
    ];
    let limits = if systems {
        require(
            ["analysis", "functions", "labels", "scanned"].iter().all(|k| data.contains_key(*k))
                && TOPICS.iter().all(|t| data.contains_key(&format!("topic_{t}")) && data.contains_key(&format!("extra_{t}"))),
            "Incomplete game analysis",
        )?;
        facts.push(("SYSTEMS",format!("Ghidra fast analysis {} (budget {budget}s, global constant reference analyzer disabled). Functions in database {}. Defined short strings examined {}. Also scanned {} initialized data bytes. Topic order: matching labels / imports / distinct referring instruction sites (includes one import indirection) / functions containing those sites / distinct immediate callers. Extra labels from data are included in column 1.",data["analysis"],data["functions"],data["labels"],data["scanned"])));
        for (id, list) in [("GRAPHICS", &TOPICS[..4]), ("SCHEDULING", &TOPICS[4..7]), ("ANIMATION", &TOPICS[7..10]), ("GAMEPLAY", &TOPICS[10..])] {
            facts.push((
                id,
                list.iter().map(|t| format!("{t} {} (extra {})", data[&format!("topic_{t}")], data[&format!("extra_{t}")])).collect::<Vec<_>>().join("; "),
            ));
        }
        let mut links =
            data.iter().filter(|(k, _)| k.starts_with("link_")).map(|(k, v)| (v.parse::<u64>().unwrap_or(0), k[5..].replace('_', " to "))).collect::<Vec<_>>();
        links.sort_by(|a, b| b.cmp(a));
        let top = links.iter().take(8).map(|(n, k)| format!("{k} {n}")).collect::<Vec<_>>().join(", ");
        facts.push((
            "LINKS",
            format!(
                "Source functions calling a tagged function in another group. {} directed group pairs. Top counts {top}. Multi-labels can overlap.",
                links.len()
            ),
        ));
        [
            "Static references to labels are leads only. Diagnostic strings and middleware can distort counts. No execution.",
            "An empty group is inconclusive. No measured game timings, ownership, mod or implementation conclusions.",
        ]
    } else {
        ["Loader metadata only. No disassembly, content recovery or execution.", "Gameplay, rights, authenticity, patches and mod status are unknown."]
    };
    if mechanics {
        facts.extend(super::mechanics::facts(&data)?);
    }
    let mut details = String::new();
    let measurements = if terms.is_empty() {
        None
    } else {
        let rows = super::probe::parse(&output_text, terms.len())?;
        let (summary, note) = super::probe::describe(&rows, &terms);
        facts.push(("BYTE_PROFILE", summary));
        details = note;
        facts.push((
            "CONCEPTS",
            format!(
                "{} exact queries. Global stack analysis disabled. See concepts.json for counts and candidate registrations, not runtime events.",
                terms.len()
            ),
        ));
        Some(json!({"version":2,"sha256":sha,"terms":terms,"rows":rows}))
    };
    let records = facts
        .iter()
        .map(|(id, summary)| json!({"operation":"ghidra_game_format","id":id,"confidence":"observed","summary":summary,"limitations":limits}))
        .collect::<Vec<_>>();
    let bundle = json!({"format":"craft-anything-evidence-bundle","version":1,"records":records,"unknowns":limits});
    let mut note = String::from("# Craft game package / Ghidra headless\n\n");
    for (id, msg) in facts {
        note.push_str(&format!("## {id}\n\n{msg}\n\n"));
    }
    fs::create_dir(output)?;
    write(&output.join("craft-evidence.json"), &serde_json::to_string_pretty(&bundle)?)?;
    if let Some(probe) = measurements {
        write(&output.join("concepts.json"), &serde_json::to_string_pretty(&probe)?)?;
    }
    if systems {
        write(&output.join("system-counts.json"), &serde_json::to_string_pretty(&data)?)?;
    }
    note.push_str(&details);
    note.push_str("\n## Limits\n\n");
    note.push_str(&limits.join("\n\n"));
    write(&output.join("EVIDENCE.md"), &note)?;
    Ok(bundle)
}

fn concept_list(text: &str) -> Result<Vec<String>> {
    let terms: Vec<_> = text.lines().map(str::to_owned).collect();
    require((1..=320).contains(&terms.len()), "Use 1 to 320 concept identifiers")?;
    let mut known = std::collections::BTreeSet::new();
    for s in &terms {
        let key = s.replace('_', "").to_ascii_lowercase();
        require(
            (3..=96).contains(&s.len()) && !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric()) && known.insert(key),
            "Expected distinct ASCII identifiers, one per line",
        )?;
    }
    Ok(terms)
}

#[test]
fn exact_probe_rejects_duplicate_input_and_partial_or_injected_results() {
    assert!(concept_list("move_to\nMoveTo").is_err());
    assert!(concept_list("../data").is_err());
    assert!(concept_list("move_to\njump").is_ok());
    use super::probe::parse;
    let row = "Study.java> PROBE term=0,1,0,1,1,1 (GhidraScript)\n";
    let ok = format!(
        "{row}Study.java> PROBE span=0,1,4,0,0\nStudy.java> PROBE bind=0,1,8\nStudy.java> PROBE miss=0,1,1\nStudy.java> PROBE fn=1,0\nStudy.java> PROBE levels=0,0\nStudy.java> PROBE done=1,42,1,0"
    );
    assert!(parse(row, 1).is_err());
    assert!(parse(&ok, 1).is_ok());
    assert!(parse(&ok.replace("bind=0", "bind=x"), 1).is_err());
    assert!(parse(&format!("{row}{ok}"), 1).is_err());
    assert!(parse(&ok.replace("1,4,0,0", "1,4,1,3"), 1).is_err());
    assert!(parse(&ok.replace("fn=1,0", "fn=1,1,0,0,0,0,0,0,0,0,0"), 1).is_err());
}

#[test]
fn incomplete_or_injected_metadata_is_rejected() {
    assert!(parse("GameFormat.java> GAMEINFO done=true").is_err());
    assert!(parse("GameFormat.java> GAMEINFO media=../untrusted.dll").is_err());
    assert!(parse("GAMEINFO done=true").is_err());
}

#[test]
fn reject_unknown_groups_and_bad_edges() {
    let prefix = "GameFormat.java> GAMEINFO format=Portable Executable (PE)\nGameFormat.java> GAMEINFO done=true\nGameFormat.java> GAMEINFO media=\nGameFormat.java> GAMEINFO abi=Windows\nGameFormat.java> GAMEINFO library_count=1\nGameFormat.java> GAMEINFO ";
    assert!(parse(&format!("{prefix}topic_pose=13,0,2,1,1")).is_ok());
    assert!(parse(&format!("{prefix}topic_pose=1,2")).is_err());
    assert!(parse(&format!("{prefix}extra_pose=1")).is_ok());
    assert!(parse(&format!("{prefix}extra_other=1")).is_err());
    assert!(parse(&format!("{prefix}link_control_motion=8")).is_ok());
    assert!(parse(&format!("{prefix}link_control_missing=8")).is_err());
}
