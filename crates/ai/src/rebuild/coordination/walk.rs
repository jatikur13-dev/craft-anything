//! Restartable game inventory. Ghidra owns the private DB. Only numeric, append-only
//! measurements leave that DB. A cursor is derived from verified records, never trusted.
use super::{Result, format, hash, plain, read, require, write};
use craft_anything_engine::Settings;
use craft_anything_platform::process::Process;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::Path,
    time::Duration,
};

pub(in crate::rebuild) mod meaning;

const SCRIPT: &str = include_str!("WalkGame.java");
const MAX_PART: usize = 16 * 1024 * 1024;
const MAX_FUNCTIONS: u32 = 2_000_000;

struct Inventory {
    key: String,
    total: u32,
    internal: u32,
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn inventory(key: &str, sha: &str) -> Result<Inventory> {
    let fields = key.split(',').collect::<Vec<_>>();
    require(fields.len() == 4 && fields[2] == sha && digest(fields[2]) && digest(fields[3]), "Input or inventory changed. Use a new output folder.")?;
    let total = fields[0].parse::<u32>()?;
    let internal = fields[1].parse::<u32>()?;
    require(internal <= total && (1..=MAX_FUNCTIONS).contains(&total), "Invalid function inventory")?;
    Ok(Inventory { key: key.to_owned(), total, internal })
}

#[derive(Default)]
struct Progress {
    count: u32,
    batches: u32,
    outcomes: [u32; 5],
    instructions: u64,
    edges: u64,
    gaps: BTreeMap<u32, u8>,
}

fn measure_row<'a>(row: &'a str, index: &Inventory, progress: &mut Progress) -> Result<([u64; 30], &'a str)> {
    let mut fields = row.split(',');
    let mut a = [0u64; 30];
    for value in &mut a {
        *value = fields.next().ok_or("Truncated function record")?.parse()?;
    }
    let targets = fields.next().ok_or("Missing call column")?;
    let ordinal = progress.count + 1;
    require(fields.next().is_none() && ordinal <= index.total && a[0] == u64::from(ordinal), "Duplicate, missing or reordered function")?;
    let external = ordinal > index.internal;
    require(a[1] <= 2 && (a[1] == 2) == external && (a[9] == 1) == external && a[9] < 5, "Invalid profile type")?;
    // The listing counts full instructions whose start is inside the body, including a
    // final instruction that can straddle a body boundary. Keep both measurements.
    require(a[3] <= a[4] && a[3] <= a[2] && a[2].max(a[4]) <= u64::from(u32::MAX) && (a[3] == 0) == matches!(a[9], 1 | 2), "Invalid instruction measurements")?;
    require(a[9] == 0 || a[10..].iter().all(|v| *v == 0), "Unavailable high P-code must not contain measurements")?;
    let mut prior = 0;
    for edge in targets.split_ascii_whitespace() {
        let id = edge.parse::<u32>()?;
        require(id > prior && id <= index.total, "Invalid call target")?;
        prior = id;
        progress.edges += 1;
    }
    if matches!(a[9], 3 | 4) {
        progress.gaps.insert(ordinal, a[9] as u8);
    }
    progress.outcomes[a[9] as usize] += 1;
    progress.instructions += a[3];
    progress.count = ordinal;
    Ok((a, targets))
}

fn scan(dir: &Path, index: &Inventory) -> Result<Progress> {
    scan_into(dir, index, |_, _| Ok(()))
}

fn scan_into(dir: &Path, index: &Inventory, mut accept: impl FnMut([u64; 30], &str) -> Result<()>) -> Result<Progress> {
    plain(dir)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let file = entry?.file_name().into_string().map_err(|_| "Invalid checkpoint name")?;
        if file.starts_with(".pending-") && file.ends_with(".tmp") {
            continue;
        }
        require(file.ends_with(".csv") && files.len() < index.total as usize, "Unexpected checkpoint file")?;
        files.push(file);
    }
    files.sort_unstable();
    let mut p = Progress::default();
    for name in files {
        let body = read(&dir.join(&name), MAX_PART)?;
        require(name == format!("{:08}-{}.csv", p.count + 1, hash(body.as_bytes())) && body.ends_with('\n'), "Missing or changed game checkpoint")?;
        let mut lines = body.lines();
        require(lines.next().and_then(|h| h.strip_prefix("walk1,")) == Some(&index.key), "Wrong game or schema for checkpoint")?;
        let before = p.count;
        for row in lines {
            let (values, targets) = measure_row(row, index, &mut p)?;
            accept(values, targets)?;
        }
        require((1..=128).contains(&(p.count - before)), "Invalid checkpoint length")?;
        p.batches += 1;
    }
    Ok(p)
}

// Keep the original diagnostic even after a successful retry or an instruction-level pass.
fn supplements(dir: &Path, index: &Inventory, p: &Progress) -> Result<(BTreeMap<u32, u8>, usize)> {
    supplements_into(dir, index, p, |_, _| {})
}

fn supplements_into(dir: &Path, index: &Inventory, p: &Progress, mut accept: impl FnMut(u32, &[u64])) -> Result<(BTreeMap<u32, u8>, usize)> {
    let mut pending = p.gaps.clone();
    let mut recovered = 0;
    if !dir.try_exists()? {
        return Ok((pending, recovered));
    }
    plain(dir)?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|s| s.to_str()).ok_or("Invalid supplementary profile name")?;
        if name.starts_with(".pending-") && name.ends_with(".tmp") {
            continue;
        }
        let body = read(&path, 1024)?;
        let mut lines = body.lines();
        require(lines.next().and_then(|h| h.strip_prefix("extra1,")) == Some(&index.key), "Incorrect instruction profile inventory")?;
        let fields = lines.next().ok_or("Missing supplementary profile")?.split(',').map(str::parse::<u64>).collect::<std::result::Result<Vec<_>, _>>()?;
        require(fields.len() == 22 && fields[1] <= 1 && lines.next().is_none() && body.ends_with('\n'), "Invalid supplementary profile")?;
        let id = u32::try_from(fields[0])?;
        let reason = pending.remove(&id).ok_or("Duplicate or unrequested supplementary profile")?;
        if fields[1] == 0 {
            require(reason == 3, "Only a timeout can receive an extended retry")?;
            recovered += 1;
        }
        require(name == format!("{id:08}-{}.csv", hash(body.as_bytes())), "Changed, duplicate or unrequested instruction profile")?;
        accept(id, &fields[1..]);
    }
    Ok((pending, recovered))
}

enum Pass<'a> {
    Import(&'a [u8]),
    Hints(&'a Path),
    Flow(&'a Inventory, &'a Path),
    Profile(&'a Inventory, &'a Path, u32, u32),
    Supplement(&'a Inventory, &'a Path, &'a BTreeMap<u32, u8>),
}

fn launch(db: &Path, settings: &Settings, pass: Pass<'_>) -> Result<String> {
    let executable = settings.ghidra_launcher().ok_or("Configure Ghidra in Craft Settings first")?;
    let scratch = tempfile::Builder::new().prefix("craft-walk-").tempdir()?;
    let tmp = scratch.path();
    let scripts = tmp.join("scripts");
    fs::create_dir(&scripts)?;
    write(&scripts.join("WalkGame.java"), SCRIPT)?;
    let mut proc = Process::new(&executable).cwd(tmp).arg(db).arg("GameWalk");
    if let Pass::Import(bytes) = pass {
        let file = tmp.join("Package.exe");
        fs::write(&file, bytes)?;
        write(&scripts.join("GameFormat.java"), include_str!("GameFormat.java"))?;
        write(&scripts.join("CraftAnythingFastAnalysis.java"), include_str!("../../../../engines/src/ghidra/CraftAnythingFastAnalysis.java"))?;
        proc = proc.arg("-import").arg(file).args([
            "-analysisTimeoutPerFile",
            "600",
            "-preScript",
            "CraftAnythingFastAnalysis.java",
            "-preScript",
            "GameFormat.java",
            "configure",
            "probe",
        ]);
    } else {
        proc = proc.args(["-process", "Package.exe", "-readOnly", "-noanalysis"]);
    }
    proc = format::isolated(proc, tmp, true)
        .args(["-max-cpu", "2", "-scriptPath"])
        .arg(&scripts)
        .stdout_cap(4 * 1024 * 1024)
        .stderr_cap(1024 * 1024)
        .timeout(Duration::from_secs(if matches!(pass, Pass::Import(_)) { 840 } else { 3840 }))
        .label("Craft game walk");
    if let Pass::Hints(file) = pass {
        write(&scripts.join("GameFormat.java"), include_str!("GameFormat.java"))?;
        proc = proc.args(["-postScript", "GameFormat.java", "hints"]).arg(file);
    }
    proc = proc.args(["-postScript", "WalkGame.java"]);
    proc = match pass {
        Pass::Import(_) | Pass::Hints(_) => proc,
        Pass::Flow(index, file) => proc.arg(&index.key).arg(file).arg("flow"),
        Pass::Profile(index, parts, start, end) => proc.arg(&index.key).arg(parts).arg(start.to_string()).arg(end.to_string()),
        Pass::Supplement(index, dir, ids) => {
            let file = tmp.join("requested.txt");
            write(&file, &ids.iter().map(|(id, reason)| format!("{id},{reason}")).collect::<Vec<_>>().join("\n"))?;
            proc.arg(&index.key).arg(dir).arg(file)
        }
    };
    if let Some(home) = settings.ghidra_java() {
        proc = proc.env("JAVA_HOME", home);
    }
    let output = proc.run()?;
    if !output.success {
        let diagnostic = output
            .stdout_end_text()
            .lines()
            .rev()
            .filter(|s| s.contains("ERROR") || s.contains("Exception") || s.contains("WalkGame.java:"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        return Err(format!("Ghidra error {:?} {}", output.code, super::short(&diagnostic, 600)).into());
    }
    let text = output.stdout_end_text();
    require(!text.contains("java.lang.OutOfMemoryError"), "Ghidra exhausted its memory budget")?;
    Ok(text)
}

fn marker<'a>(text: &'a str, name: &str) -> Result<&'a str> {
    let mut lines = text.lines().filter_map(|s| s.split_once(name)?.1.split_whitespace().next());
    let value = lines.next().ok_or_else(|| {
        let clue = text
            .lines()
            .filter(|s| s.contains("WalkGame.java:") || s.contains("IllegalStateException") || s.contains("cannot find symbol"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        format!("Missing Ghidra completion marker {name} {}", super::short(&clue, 420))
    })?;
    require(lines.next().is_none(), "Duplicate inventory marker")?;
    Ok(value)
}

pub(in crate::rebuild) fn run(input: &Path, out: &Path, settings: &Settings, limit: u32, status: bool) -> Result<Value> {
    let meta = format::validate_paths(input, out)?;
    let data = fs::read(input)?;
    require(data.starts_with(b"MZ") && data.len() as u64 == meta.len(), "Invalid game input")?;
    let sha = hash(&data);
    let parts = out.join("batches");
    let db = out.join("private");
    let manifest = out.join("inventory.txt");
    let lock = out.join("writer.lock");
    if !out.try_exists()? && !status {
        fs::create_dir(out)?;
        File::create_new(&lock)?;
    }
    plain(out)?;
    plain(&lock)?;
    let _guard = if status {
        None
    } else {
        let file = File::options().read(true).write(true).open(lock)?;
        file.try_lock().map_err(|_| "Another game walk is active")?;
        Some(file)
    };
    let imported = !manifest.try_exists()?;
    let index = if imported {
        require(!status, "No saved inventory")?;
        require(!db.try_exists()? && !parts.try_exists()?, "Incomplete import. Preserve this folder and start in a new folder.")?;
        let staging = tempfile::Builder::new().prefix("craft-import-").tempdir_in(out)?;
        let result = launch(staging.path(), settings, Pass::Import(&data))?;
        let index = inventory(marker(&result, "WalkGame.java> WALK_INDEX=")?, &sha)?;
        require(staging.path().join("GameWalk.gpr").is_file(), "Ghidra did not save its project")?;
        fs::rename(staging.path(), &db)?;
        fs::create_dir(&parts)?;
        write(&manifest, &format!("walk1,{}", index.key))?;
        index
    } else {
        let body = read(&manifest, 512)?;
        inventory(body.strip_prefix("walk1,").ok_or("Unsupported game walk version")?, &sha)?
    };
    drop(data);
    let mut p = scan(&parts, &index)?;
    let start = p.count;
    let end = start.saturating_add(limit).min(index.total);
    let extra = out.join("supplements");
    let (mut pending, mut recovered) = supplements(&extra, &index, &p)?;
    let complete = !status && limit == u32::MAX;
    if !status && (start < end || (complete && !pending.is_empty())) {
        plain(&db)?;
        plain(&db.join("GameWalk.gpr"))?;
        plain(&db.join("GameWalk.rep"))?;
    }
    if !status && start < end {
        let result = launch(&db, settings, Pass::Profile(&index, &parts, start, end))?;
        let next = marker(&result, "WalkGame.java> WALK_NEXT=")?.parse::<u32>()?;
        p = scan(&parts, &index)?;
        require(
            p.count == next && next > start && next <= end && marker(&result, "WalkGame.java> WALK_INDEX=")? == index.key,
            "Checkpoint verification failed",
        )?;
        (pending, recovered) = supplements(&extra, &index, &p)?;
    }
    let before = pending.len();
    if complete && p.count == index.total && !pending.is_empty() {
        if !extra.try_exists()? {
            fs::create_dir(&extra)?;
        }
        let result = launch(&db, settings, Pass::Supplement(&index, &extra, &pending))?;
        require(
            marker(&result, "WalkGame.java> WALK_INDEX=")? == index.key && marker(&result, "WalkGame.java> WALK_EXTRA=")?.parse::<usize>()? == before,
            "Incomplete instruction pass",
        )?;
        (pending, recovered) = supplements(&extra, &index, &p)?;
        require(pending.is_empty(), "Missing instruction measurements")?;
    }
    let [high, external, empty, timeouts, missing] = p.outcomes;
    Ok(json!({"schema":"walk1","sha256":sha,"imported":imported,"functions":index.total,"internal":index.internal,
        "previous":start,"added":p.count-start,"covered":p.count,"remaining":index.total-p.count,"finished":p.count==index.total,
        "batches":p.batches,"high_pcode":high as usize+recovered,"first_high_pcode":high,"recovered_high":recovered,"external":external,"no_instructions":empty,"timeouts":timeouts,
        "instruction_profiles":p.gaps.len()-pending.len()-recovered,"supplement_pending":pending.len(),"supplement_added":before-pending.len(),
        "no_high_pcode":missing,"instructions":p.instructions,"call_edges":p.edges}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        inventory(&format!("3,2,{},{}", "a".repeat(64), "b".repeat(64)), &"a".repeat(64)).unwrap()
    }

    fn row(id: u32, status: u32, targets: &str) -> String {
        let mut a = [0u32; 30];
        a[0] = id;
        if status == 1 {
            a[1] = 2;
        } else if status != 2 {
            a[2] = 9;
            a[3] = 2;
            a[4] = 9;
        }
        a[9] = status;
        format!("{},{targets}\n", a.map(|n| n.to_string()).join(","))
    }

    fn save(dir: &Path, index: &Inventory, start: u32, records: &str) -> Result<std::path::PathBuf> {
        let body = format!("walk1,{}\n{records}", index.key);
        let path = dir.join(format!("{start:08}-{}.csv", hash(body.as_bytes())));
        write(&path, &body)?;
        Ok(path)
    }

    #[test]
    fn checkpoints_resume_without_trusting_an_incomplete_write() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let index = sample();
        save(dir, &index, 1, &row(1, 0, "2 3"))?;
        fs::write(dir.join(".pending-test.tmp"), "incomplete")?;
        assert_eq!(scan(dir, &index)?.count, 1);
        let last = save(dir, &index, 2, &(row(2, 3, "") + &row(3, 1, "")))?;
        let p = scan(dir, &index)?;
        assert_eq!((p.count, p.batches, p.instructions, p.edges), (3, 2, 4, 2));
        assert_eq!(p.outcomes, [1, 1, 0, 1, 0]);
        fs::write(last, "truncated")?;
        assert!(scan(dir, &index).is_err());
        Ok(())
    }

    #[test]
    fn supplement_only_accepts_unavailable_functions() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let index = sample();
        let mut p = Progress::default();
        measure_row(row(1, 0, "").trim_end(), &index, &mut p)?;
        measure_row(row(2, 4, "").trim_end(), &index, &mut p)?;
        assert_eq!(supplements(dir, &index, &p)?, (BTreeMap::from([(2, 4)]), 0));
        for n in [2, 1] {
            let body = format!("extra1,{}\n{n},1{}\n", index.key, ",0".repeat(20));
            write(&dir.join(format!("{n:08}-{}.csv", hash(body.as_bytes()))), &body)?;
            if n == 2 {
                assert!(supplements(dir, &index, &p)?.0.is_empty());
            }
        }
        assert!(supplements(dir, &index, &p).is_err());
        Ok(())
    }

    #[test]
    fn instruction_bytes_can_cross_a_body_boundary() -> Result<()> {
        let mut p = Progress::default();
        let line = row(1, 4, "").replace("9,2,9,", "521,94,522,");
        measure_row(line.trim_end(), &sample(), &mut p)?;
        assert_eq!(p.instructions, 94);
        Ok(())
    }
    #[test]
    fn reject_missing_duplicate_and_foreign_profiles() -> Result<()> {
        let index = sample();
        assert!(inventory(&index.key, &"f".repeat(64)).is_err());
        for record in [row(2, 0, ""), row(1, 0, "4"), row(1, 0, "2 2"), row(1, 1, ""), row(1, 8, ""), row(1, 0, "") + &row(1, 0, "")] {
            let temp = tempfile::tempdir()?;
            save(temp.path(), &index, 1, &record)?;
            assert!(scan(temp.path(), &index).is_err());
        }
        let temp = tempfile::tempdir()?;
        save(temp.path(), &index, 2, &row(2, 0, ""))?;
        assert!(scan(temp.path(), &index).is_err());
        let other = inventory(&format!("3,2,{},{}", "a".repeat(64), "e".repeat(64)), &"a".repeat(64))?;
        save(temp.path(), &index, 1, &row(1, 0, ""))?;
        assert!(scan(temp.path(), &other).is_err());
        Ok(())
    }
}
