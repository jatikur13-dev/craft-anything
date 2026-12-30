//! Explain a finished walk. Source measurements, names and edges have distinct provenance.
//! Reopen verifies the cached shards, with no game input, model session or decompilation.
use super::{Inventory, Pass, Result, Settings, Value, hash, inventory, json, launch, marker, plain, read, require, scan_into, supplements_into, write};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
};
mod describe;
mod flow;

const VERSION: &str = "meaning-v1";
const MAX_HINTS: usize = 64 * 1024 * 1024;
const MAX_SHARD: usize = 32 * 1024 * 1024;
const GROUP: usize = 128;

#[derive(Default)]
struct Node {
    values: [u64; 30],
    raw: bool,
    calls: Vec<usize>,
    callers: Vec<usize>,
    jumps: Vec<usize>,
    jumped_from: Vec<usize>,
    imports: Vec<usize>,
    used_by: Vec<usize>,
    thunk: Option<usize>,
    forwarded_by: Vec<usize>,
    db: i64,
    tags: Vec<String>,
    action: String,
}

fn targets(text: &str, total: u32) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    for word in text.split_ascii_whitespace() {
        let n = word.parse::<u32>()?;
        require(n > 0 && n <= total && out.last().is_none_or(|&prev| prev < n as usize - 1), "Invalid function link")?;
        out.push(n as usize - 1);
    }
    Ok(out)
}

fn nodes(root: &Path, index: &Inventory) -> Result<Vec<Node>> {
    let mut graph = Vec::new();
    let mut links = 0;
    let p = scan_into(&root.join("batches"), index, |values, text| {
        let calls = targets(text, index.total)?;
        links += calls.len();
        require(links <= 8_000_000, "The local call graph exceeds the memory budget")?;
        graph.push(Node { values, calls, ..Node::default() });
        Ok(())
    })?;
    require(p.count == index.total, "Complete game-walk --all first")?;
    let (pending, _) = supplements_into(&root.join("supplements"), index, &p, |id, extra| {
        let n = &mut graph[id as usize - 1];
        n.raw = extra[0] == 1;
        n.values[10..].copy_from_slice(&extra[1..]);
    })?;
    require(pending.is_empty(), "Finish the instruction pass with game-walk --all first")?;
    Ok(graph)
}

fn connect(graph: &mut [Node], index: &Inventory, text: &str) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut lines = text.lines();
    for i in 0..graph.len() {
        let row = lines.next().ok_or("Missing hint row")?;
        let fields: [&str; 7] = row.split(',').collect::<Vec<_>>().try_into().map_err(|_| "Invalid hint fields")?;
        let [ordinal, db, action, labels, thunk, imports, jumps] = fields;
        let db = db.parse::<i64>()?;
        require(ordinal.parse::<usize>()? == i + 1 && seen.insert(db), "Unordered or duplicated hint ID")?;
        let tags: Vec<String> = labels.split_ascii_whitespace().map(String::from).collect();
        require(tags.len() <= 64 && tags.iter().all(|s| describe::topic(s).is_some()) && describe::action(action).is_some(), "Unknown semantic tag")?;
        let thunk = if thunk == "0" {
            None
        } else {
            let t = thunk.parse::<usize>()?;
            require(t > 0 && t <= graph.len() && graph[i].values[1] == 1, "Invalid thunk")?;
            graph[t - 1].forwarded_by.push(i);
            Some(t - 1)
        };
        let imports = targets(imports, index.total)?;
        let jumps = targets(jumps, index.internal)?;
        for &to in &imports {
            require(to >= index.internal as usize, "Expected external reference")?;
            graph[to].used_by.push(i);
        }
        for &to in &jumps {
            graph[to].jumped_from.push(i);
        }
        for j in 0..graph[i].calls.len() {
            let dest = graph[i].calls[j];
            graph[dest].callers.push(i);
        }
        let n = &mut graph[i];
        n.action = action.into();
        n.db = db;
        n.tags = tags;
        n.thunk = thunk;
        n.imports = imports;
        n.jumps = jumps;
    }
    require(lines.next().is_none(), "Extra semantic records")
}

// A namespace is tied to the verified walk, including supplementary measurements.
fn source(root: &Path, index: &Inventory) -> Result<String> {
    let mut parts = vec![index.key.clone()];
    for part in ["batches", "supplements"] {
        let dir = root.join(part);
        if part == "supplements" && !dir.try_exists()? {
            continue;
        }
        plain(&dir)?;
        for entry in fs::read_dir(dir)? {
            let file = entry?.path();
            let name = file.file_name().and_then(|s| s.to_str()).ok_or("Bad record name")?;
            if name.starts_with(".pending-") && name.ends_with(".tmp") {
                continue;
            }
            let bytes = read(&file, super::MAX_PART)?;
            require(name.ends_with(&format!("-{}.csv", hash(bytes.as_bytes()))) && parts.len() <= 2 * index.total as usize, "Game memory changed")?;
            parts.push(format!("{part}/{name}"));
        }
    }
    parts.sort_unstable();
    Ok(hash(parts.join("\n").as_bytes()))
}

fn collect(root: &Path, index: &Inventory, settings: &Settings, flow: bool) -> Result<String> {
    let db = root.join("private");
    plain(&db)?;
    plain(&db.join("GameWalk.gpr"))?;
    plain(&db.join("GameWalk.rep"))?;
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("hints.csv");
    let pass = if flow { Pass::Flow(index, &file) } else { Pass::Hints(&file) };
    let result = launch(&db, settings, pass)?;
    let tag = if flow { "WalkGame.java> WALK_FLOW=" } else { "GameFormat.java> WALK_HINTS=" };
    require(
        marker(&result, "WalkGame.java> WALK_INDEX=")? == index.key && marker(&result, tag)?.parse::<u32>()? == index.total,
        "Ghidra evidence does not match this inventory",
    )?;
    read(&file, MAX_HINTS)
}

fn published(dir: &Path, max: usize) -> Result<Vec<PathBuf>> {
    plain(dir)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(".pending-") {
            continue;
        }
        require(files.len() < max, "Too many semantic checkpoints")?;
        files.push(entry.path());
    }
    files.sort_unstable();
    Ok(files)
}

fn checkpoint(folder: &Path, name: &str, data: &str) -> PathBuf {
    folder.join(format!("{name}-{}.txt", hash(data.as_bytes())))
}

fn cached(dir: &Path, index: &Inventory, key: &str, lookup: Option<u32>) -> Result<(usize, Option<Value>)> {
    let mut done = 0;
    let mut hit = None;
    for path in published(dir, index.total as usize)? {
        let body = read(&path, MAX_SHARD)?;
        require(path == checkpoint(dir, &format!("{:08}", done + 1), &body) && body.ends_with('\n'), "Missing or changed meaning checkpoint")?;
        let mut lines = body.lines();
        require(lines.next() == Some(key), "Meaning checkpoint belongs to another source")?;
        let start = done;
        for line in lines {
            done += 1;
            require(done <= index.total as usize && line.starts_with(&format!("{done}\t")), "Invalid meaning ordinal")?;
            if lookup == Some(done as u32) {
                let (_, record) = line.split_once('\t').ok_or("Missing explanation")?;
                let v: Value = serde_json::from_str(record)?;
                require(v["id"] == done, "Lookup ID mismatch")?;
                hit = Some(v);
            }
        }
        require((1..=GROUP).contains(&(done - start)), "Invalid meaning group length")?;
    }
    Ok((done, hit))
}

pub(in crate::rebuild) fn run(root: &Path, settings: &Settings, limit: u32, lookup: Option<u32>, language: Option<&str>, data_flow: bool) -> Result<Value> {
    require(!data_flow || (limit == u32::MAX && lookup.is_none()), "Data flow requires --all")?;
    plain(root)?;
    let lock = root.join("writer.lock");
    plain(&lock)?;
    let guard = File::options().read(true).write(limit > 0).open(lock)?;
    if limit > 0 {
        guard.try_lock().map_err(|_| "Game memory is busy")?;
    } else {
        guard.try_lock_shared().map_err(|_| "Game memory is busy")?;
    }
    let body = read(&root.join("inventory.txt"), 512)?;
    let header = body.strip_prefix("walk1,").ok_or("Unsupported game inventory")?;
    let sha = header.split(',').nth(2).filter(|s| super::digest(s)).ok_or("Invalid inventory fingerprint")?;
    let index = inventory(header, sha)?;
    require(index.total <= 250_000, "Semantic graph exceeds the local budget of 250000 functions")?;
    let dir = root.join(VERSION);
    let shards = dir.join("entries");
    let hints = dir.join("hints");
    let src = source(root, &index)?;
    if !dir.try_exists()? && limit == 0 && lookup.is_none() {
        return Ok(json!({"schema":VERSION,"functions":index.total,"covered":0,"added":0,"finished":false,"remaining":index.total,"ghidra":false}));
    }
    for folder in [&dir, &hints, &shards] {
        if !folder.try_exists()? && limit > 0 {
            fs::create_dir(folder)?;
        }
        plain(folder)?;
    }
    let saved = published(&hints, 1)?;
    let fresh = saved.is_empty();
    let mut graph = None;
    let evidence = if let Some(path) = saved.first() {
        let raw = read(path, MAX_HINTS)?;
        require(*path == checkpoint(&hints, &src, &raw), "Changed evidence or game measurements")?;
        raw
    } else {
        require(limit > 0 && published(&shards, 1)?.is_empty(), "No verified meaning evidence")?;
        let mut g = nodes(root, &index)?;
        let raw = collect(root, &index, settings, false)?;
        connect(&mut g, &index, &raw)?;
        write(&checkpoint(&hints, &src, &raw), &raw)?;
        graph = Some(g);
        raw
    };
    let key = format!("{VERSION},{src},{}", hash(evidence.as_bytes()));
    let (before, hit) = cached(&shards, &index, &key, lookup)?;
    let extra = flow::load(root, &dir, &index, settings, &key, data_flow)?;
    if let Some(ordinal) = lookup {
        let mut v = hit.ok_or("ID not covered by saved explanations")?;
        let lang = language.unwrap_or(&settings.language);
        let id = crate::is_indonesian(lang);
        v["summary"] = v[if id { "id_summary" } else { "en_summary" }].take();
        v["language"] = json!(if id { "id" } else { "en" });
        if let Some(obj) = v.as_object_mut() {
            obj.remove("id_summary");
            obj.remove("en_summary");
        }
        if let Some((data, _)) = &extra {
            flow::attach(&mut v, data, &index, ordinal, id)?;
        }
        let mixed = v["tags"].as_array().is_some_and(|t| t.len() > 3);
        v["mixed_topics"] = json!(mixed);
        if mixed && let Some(s) = v["summary"].as_str() {
            let caution = if id {
                "Banyak topik bercampur. Rujukan ini tidak menetapkan peran gameplay."
            } else {
                "Mixed topics. References do not establish a gameplay role."
            };
            v["summary"] = json!(format!("{s} {caution}"));
        }
        return Ok(v);
    }
    let end = before.saturating_add(limit as usize).min(index.total as usize);
    if end > before {
        let g = if let Some(g) = graph {
            g
        } else {
            let mut g = nodes(root, &index)?;
            connect(&mut g, &index, &evidence)?;
            g
        };
        for start in (before..end).step_by(GROUP) {
            let mut batch = format!("{key}\n");
            for i in start..(start + GROUP).min(end) {
                let v = describe::record(&g, i);
                batch.push_str(&format!("{}\t{v}\n", i + 1));
                require(batch.len() <= MAX_SHARD, "Meaning group exceeds the local size limit")?;
            }
            write(&checkpoint(&shards, &format!("{:08}", start + 1), &batch), &batch)?;
        }
    }
    Ok(
        json!({"schema":VERSION,"sha256":sha,"source":src,"data_flow":extra.is_some(),"ghidra":fresh || extra.is_some_and(|(_,first)|first),"functions":index.total,"previous":before,
        "covered":end,"added":end-before,"remaining":index.total as usize-end,"finished":end==index.total as usize}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Result<Inventory> {
        let sha = "a".repeat(64);
        inventory(&format!("4,3,{sha},{}", "b".repeat(64)), &sha)
    }

    #[test]
    fn neighbours_keep_edge_type_and_do_not_inherit_a_topic() -> Result<()> {
        let index = sample()?;
        let mut nodes: Vec<Node> = (0..4).map(|_| Node::default()).collect();
        nodes[0].calls = vec![1];
        nodes[0].values[3] = 2;
        nodes[0].values[6] = 1;
        nodes[1].values[1] = 1;
        nodes[3].values[1] = 2;
        connect(&mut nodes, &index, "1,41,,,0,4,\n2,53,,animation,4,,\n3,54,,,0,,1\n4,97,timer,,0,,\n")?;
        let caller = describe::record(&nodes, 0);
        let target = describe::record(&nodes, 1);
        assert_eq!(target["callers"], json!([1]));
        assert_eq!(caller["tags"], json!([]));
        assert_eq!(caller["jumped_from"], json!([3]));
        assert_eq!(caller["calls"], json!([2]));
        assert!(caller["id_summary"].as_str().unwrap().contains("G00002"));
        assert!(caller["en_summary"].as_str().unwrap().contains("animation hint"));
        let service = describe::record(&nodes, 3);
        assert_eq!(service["forwarded_by"], json!([2]));
        assert_eq!(service["used_by"], json!([1]));
        assert_eq!(service["callers"], json!([]));
        Ok(())
    }

    #[test]
    fn malformed_hints_do_not_create_links() -> Result<()> {
        let index = sample()?;
        for row in ["1,1,,invented,0,,", "1,1,,,0,2,", "1,1,,,0,,9", "1,1,,,5,,", "1,1,,,0,,2 2"] {
            let mut nodes: Vec<Node> = (0..4).map(|_| Node::default()).collect();
            assert!(connect(&mut nodes, &index, &format!("{row}\n2,2,,,0,,\n3,3,,,0,,\n4,4,,,0,,\n")).is_err());
        }
        Ok(())
    }

    #[test]
    fn only_committed_groups_of_the_same_source_can_resume() -> Result<()> {
        let d = tempfile::tempdir()?;
        let index = sample()?;
        let first = "one\n1\t{\"id\":1}\n2\t{\"id\":2}\n";
        let p = checkpoint(d.path(), "00000001", first);
        write(&p, first)?;
        fs::write(d.path().join(".pending-part"), "3\t")?;
        assert_eq!(cached(d.path(), &index, "one", Some(2))?, (2, Some(json!({"id":2}))));
        assert!(cached(d.path(), &index, "two", None).is_err());
        fs::write(&p, first.replace("id", "new"))?;
        assert!(cached(d.path(), &index, "one", None).is_err());
        Ok(())
    }

    #[test]
    fn shared_storage_is_not_a_call_and_requires_matching_measurements() -> Result<()> {
        let mut record = json!({"instructions":5,"summary":"Reads memory.","calls":[]});
        let rows = "1,5,1,0,1,2,0,1,0,2,\n";
        flow::attach(&mut record, rows, &sample()?, 1, false)?;
        assert_eq!(record["calls"], json!([]));
        assert_eq!(record["flow"]["candidate_writers"], json!([2]));
        assert!(record["summary"].as_str().unwrap().contains("G00002"));
        assert!(flow::attach(&mut record, &rows.replace("1,5,", "1,6,"), &sample()?, 1, false).is_err());
        Ok(())
    }
}
