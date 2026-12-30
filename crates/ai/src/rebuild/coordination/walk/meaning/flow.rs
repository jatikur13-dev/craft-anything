use super::{Inventory, Result, Settings, Value, checkpoint, collect, hash, json, plain, published, read, require, targets, write};
use std::{fs, path::Path};

pub(super) fn load(root: &Path, dir: &Path, index: &Inventory, settings: &Settings, source: &str, requested: bool) -> Result<Option<(String, bool)>> {
    let path = dir.join("flow");
    if !path.try_exists()? {
        if !requested {
            return Ok(None);
        }
        fs::create_dir(&path)?;
    }
    plain(&path)?;
    let name = hash(source.as_bytes());
    let files = published(&path, 1)?;
    if let Some(file) = files.first() {
        let data = read(file, super::MAX_HINTS)?;
        require(*file == checkpoint(&path, &name, &data), "Changed data flow evidence")?;
        return Ok(Some((data, false)));
    }
    if !requested {
        return Ok(None);
    }
    let data = collect(root, index, settings, true)?;
    let mut count = 0;
    for line in data.lines() {
        count += 1;
        parse(line, count, index)?;
    }
    require(count == index.total, "Incomplete data flow evidence")?;
    write(&checkpoint(&path, &name, &data), &data)?;
    Ok(Some((data, true)))
}

fn parse(line: &str, id: u32, index: &Inventory) -> Result<Value> {
    let fields: [&str; 11] = line.split(',').collect::<Vec<_>>().try_into().map_err(|_| "Invalid data flow record")?;
    let [ordinal, ins, back, indirect, cmp, moves, packed, reads, writes, writers, readers] = fields;
    require(ordinal.parse::<u32>()? == id, "Wrong data flow ordinal")?;
    let from = targets(writers, index.internal)?;
    let to = targets(readers, index.internal)?;
    let count = ins.parse::<u32>()?;
    let mut counts = [0u32; 7];
    for (dst, text) in counts.iter_mut().zip([back, indirect, cmp, moves, packed, reads, writes]) {
        *dst = text.parse()?;
    }
    let [back, indirect, cmp, moves, packed, reads, writes] = counts;
    require([indirect, cmp, moves, packed].iter().all(|n| *n <= count) && (id <= index.internal || count == 0), "Invalid instruction family count")?;
    Ok(json!({"instructions":count,"back_edges":back,"computed_jumps":indirect,"compares":cmp,"moves":moves,"packed":packed,
        "static_reads":reads,"static_writes":writes,"candidate_writers":super::describe::ids(&from),"candidate_readers":super::describe::ids(&to)}))
}

pub(super) fn attach(v: &mut Value, data: &str, index: &Inventory, id: u32, indo: bool) -> Result<()> {
    let line = data.lines().nth(id as usize - 1).ok_or("Missing flow evidence")?;
    let flow = parse(line, id, index)?;
    require(flow["instructions"] == v["instructions"], "Instruction count changed")?;
    let mut summary = v["summary"].as_str().unwrap_or_default().to_owned();
    let mut facts = Vec::new();
    for (field, en, local) in [
        ("moves", "move instructions", "instruksi pemindahan"),
        ("compares", "comparisons or tests", "instruksi pembanding atau pengujian"),
        ("packed", "packed vector instructions", "instruksi vektor"),
        ("back_edges", "backward branches (possible loops)", "lompatan mundur (kemungkinan perulangan)"),
        ("computed_jumps", "computed jumps", "lompatan tak langsung"),
        ("static_reads", "static reads of writable storage", "rujukan baca ke data yang bisa diubah"),
        ("static_writes", "static writes to writable storage", "rujukan tulis ke data yang bisa diubah"),
    ] {
        if let Some(n) = flow[field].as_u64().filter(|&n| n > 0) {
            facts.push(format!("{n} {}", if indo { local } else { en }));
        }
    }
    if !facts.is_empty() {
        summary.push_str(&format!(" {}.", facts.join(", ")));
    }
    for (field, en, local) in [
        ("candidate_writers", "Reads a location also written by", "Membaca lokasi yang juga ditulisi"),
        ("candidate_readers", "Writes a location also read by", "Menulis ke lokasi yang juga dibaca"),
    ] {
        if let Some(n) = flow[field][0].as_u64() {
            summary.push_str(&format!(" {} G{n:05}.", if indo { local } else { en }));
        }
    }
    v["summary"] = Value::String(summary);
    v["flow"] = flow;
    Ok(())
}
