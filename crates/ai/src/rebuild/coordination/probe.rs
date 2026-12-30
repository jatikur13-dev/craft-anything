use super::{Result, require};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Rows = BTreeMap<String, Vec<Vec<u32>>>;
fn group<'a>(rows: &'a Rows, key: &str) -> &'a [Vec<u32>] {
    rows.get(key).map(Vec::as_slice).unwrap_or_default()
}

// Only measurements may pass this boundary. Do not forward loader messages or addresses.
pub(super) fn parse(log: &str, count: usize) -> Result<Rows> {
    let mut rows = Rows::new();
    for line in log.lines() {
        let Some((_, raw)) = line.split_once("Study.java> PROBE ") else { continue };
        let (key, values) = raw.split_once('=').ok_or("Malformed probe row")?;
        let data = values.split(" (GhidraScript)").next().unwrap_or_default().trim();
        require(data.len() <= 320 && !rows.contains_key("done"), "Extra or oversized probe row")?;
        let v = data.split(',').map(str::parse::<u32>).collect::<std::result::Result<Vec<_>, _>>()?;
        let valid = match key {
            "term" => v.len() == 6 && v[0] as usize == group(&rows, key).len() && v[5] <= v[4] && v[4] <= v[3],
            "span" => v.len() == 5 && v[0] as usize == group(&rows, key).len() && v[4] % 2 == 0,
            "bind" => v.len() == 3 && (v[0] as usize) < count && v[1] > 0 && (1..=96).contains(&v[2]),
            "recovery" => v.len() == 2 && v[0] > 0 && (1..=4).contains(&v[1]),
            "fn" | "child" | "leaf" => v[0] > 0 && ((v.len() == 2 && v[1] == 0) || (11..=35).contains(&v.len())),
            "miss" => v.len() == 3 && v[0] <= 2 && (1..=6).contains(&v[2]),
            "size" => v.len() == 9 && v[0] <= 2 && (1..=16384).contains(&v[2]) && v[3] <= v[4] && v[4] <= v[2] && v[8] <= v[7],
            "detail" => v.len() == 25 && v[0] <= 2 && v[21] <= v[8] && v[24] <= v[9],
            "levels" => v.len() == 2 && v[0] <= 128 && !rows.contains_key(key),
            "done" => v.len() == 4 && v[0] as usize == count && v[1] <= 16 * 1024 * 1024 && v[3] <= 192,
            _ => false,
        };
        require(valid, "Invalid game probe result")?;
        rows.entry(key.to_owned()).or_default().push(v);
    }
    let done = group(&rows, "done").first().ok_or("Missing probe completion")?;
    let levels = group(&rows, "levels").first().ok_or("Missing call frontier")?;
    for (name, n) in [("term", count), ("span", count), ("fn", done[2] as usize), ("child", done[3] as usize), ("leaf", levels[0] as usize)] {
        require(group(&rows, name).len() == n, "Incomplete probe group")?;
    }
    let mut bindings = vec![0usize; count];
    let mut bound = BTreeSet::new();
    for v in group(&rows, "bind") {
        require(v[1] <= done[2], "Invalid binding")?;
        bindings[v[0] as usize] += 1;
        bound.insert(v[1]);
    }
    let mut recovery = BTreeSet::new();
    for v in group(&rows, "recovery") {
        require(bound.contains(&v[0]) && recovery.insert(v[0]), "Invalid recovery ID")?;
    }
    for ((t, s), n) in group(&rows, "term").iter().zip(group(&rows, "span")).zip(bindings) {
        require(t[5] as usize == n && s[1].checked_add(s[3]) == Some(t[1]), "Inconsistent term counts")?;
        for (hits, bytes) in [(s[1], s[2]), (s[3], s[4] / 2)] {
            require((3 * u64::from(hits)..=120 * u64::from(hits)).contains(&u64::from(bytes)), "Inconsistent label bytes")?;
        }
    }
    let mut expected = Vec::new();
    let mut misses = Vec::new();
    let mut seen = BTreeSet::new();
    for (depth, key) in [(0, "fn"), (1, "child"), (2, "leaf")] {
        for v in group(&rows, key) {
            require(if depth == 0 { bound.remove(&v[0]) } else { v[0] <= levels[1] && seen.insert(v[0]) }, "Unmatched function ID")?;
            if v.len() > 2 {
                require(v[11..].iter().all(|id| *id > 0 && *id <= levels[1]), "Invalid call ID")?;
                expected.push([depth, v[0]]);
            } else {
                misses.push([depth, v[0]]);
            }
        }
    }
    require(group(&rows, "miss").iter().map(|v| [v[0], v[1]]).eq(misses), "Missing or unexpected profile diagnostic")?;
    require(bound.is_empty() && expected.len() <= 256, "Invalid profile total")?;
    for key in ["size", "detail"] {
        require(group(&rows, key).iter().map(|v| [v[0], v[1]]).eq(expected.iter().copied()), "Missing or reordered byte or flow measurement")?;
    }
    for (profile, bytes) in ["fn", "child", "leaf"].iter().flat_map(|k| group(&rows, k)).filter(|v| v.len() > 2).zip(group(&rows, "size")) {
        let targets = &profile[11..];
        require(
            targets.len() == bytes[8].min(24) as usize && targets.iter().collect::<BTreeSet<_>>().len() == targets.len(),
            "Inconsistent number of call targets",
        )?;
    }
    Ok(rows)
}

pub(super) fn describe(rows: &Rows, terms: &[String]) -> (String, String) {
    let sizes = group(rows, "size");
    let recovered = group(rows, "recovery").iter().filter(|v| v[1] == 1).count();
    let covered = sizes.iter().filter(|v| v[0] == 0).count();
    let lead = format!(
        "{covered}/{} candidate roots profiled, {recovered} boundaries created in the temporary project. {} profiles including calls up to depth two. EVIDENCE.md lists static body, instruction and P-code operand bytes. Missing rows are unknown.",
        group(rows, "fn").len(),
        sizes.len()
    );
    let mut note = String::from(
        "\n## Identifier measurements\n\nLabels exclude terminators. Pointer slots are eight bytes. T IDs start at 1. F means candidate registration, H means direct call target. Registration does not imply execution.\n\n| T | Query | ASCII bytes | UTF16LE bytes | Pointer bytes | References | Candidate F |\n|---|---|---:|---:|---:|---:|---|\n",
    );

    let mut by_term = vec![Vec::new(); terms.len()];
    for v in group(rows, "bind") {
        by_term[v[0] as usize].push(format!("F{}", v[1]));
    }
    for (i, ((term, t), s)) in terms.iter().zip(group(rows, "term")).zip(group(rows, "span")).enumerate() {
        note.push_str(&format!("| T{:03} | {} | {} | {} | {} | {} | {} |\n", i + 1, term, s[2], s[4], u64::from(t[2]) * 8, t[3], by_term[i].join(", ")));
    }
    note.push_str("\n## Static profiles\n\nBody and instruction columns count mapped bytes. LOAD and STORE sum high P-code operand widths once per operation, not traffic. A missing ID has no profile. Calls show at most 24 distinct targets. Count sites separately. Never add body sizes across overlapping functions.\n\n| ID | Depth | Body B | Instructions | Code B | LOAD B | STORE B | Branches | CALL sites | Targets | Calls |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
    let id = |v: &[u32]| format!("{}{}", if v[0] == 0 { "F" } else { "H" }, v[1]);
    let profiles = ["fn", "child", "leaf"].into_iter().flat_map(|k| group(rows, k)).filter(|v| v.len() > 2);
    for (v, p) in sizes.iter().zip(profiles) {
        let calls = p[11..].iter().map(|x| format!("H{x}")).collect::<Vec<_>>().join(", ");
        note.push_str(&format!("| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {calls} |\n", id(v), v[0], v[2], v[3], v[4], v[5], v[6], p[4], v[7], v[8]));
    }
    note.push_str("\n## Arithmetic and branch inputs\n\nBranch inputs can overlap. A squared difference alone does not imply a distance test. Source tracing stops at memory or calls, up to five steps. Pure sums of squares use depth nine.\n\n| ID | Float + / - / * / div | Squares | Squared differences | Sum of 2 / 3 squares | Compared sums | Branch from call / read / float comparison / mask |\n|---|---|---:|---:|---|---:|---|\n");
    for v in group(rows, "detail") {
        note.push_str(&format!(
            "| {} | {} / {} / {} / {} | {} | {} | {} / {} | {} | {} / {} / {} / {} |\n",
            id(v),
            v[2],
            v[3],
            v[4],
            v[5],
            v[8],
            v[21],
            v[22],
            v[23],
            v[24],
            v[11],
            v[12],
            v[13],
            v[14]
        ));
    }
    let reasons = ["", "no function boundary", "over 16 KiB", "attempt limit", "profile deadline", "decompiler timeout", "no high P-code"];
    if !group(rows, "miss").is_empty() {
        note.push_str("\n## Unavailable profiles\n\n");
        for row in group(rows, "miss") {
            note.push_str(&format!("- {} — {}\n", id(row), reasons[row[2] as usize]));
        }
    }
    (lead, note)
}

#[test]
fn byte_tables_require_linked_rows_and_preserve_missing_profiles() -> Result<()> {
    let data = [
        "term=0,2,1,1,1,1",
        "span=0,1,4,1,8",
        "bind=0,1,16",
        "recovery=1,1",
        "fn=1,8,1,1,0,0,0,0,0,0,0,1",
        "size=0,1,9,2,9,8,4,1,1",
        "detail=0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0",
        "miss=1,1,5",
        "child=1,0",
        "levels=0,1",
        "done=1,2000,1,1",
    ];
    let log = data.map(|v| format!("Study.java> PROBE {v}")).join("\n");
    let rows = parse(&log, 1)?;
    let (summary, note) = describe(&rows, &["Jump".into()]);
    assert!(summary.contains("1/1") && note.contains("Jump | 4 | 8 | 8") && note.contains("F1 | 0 | 9 | 2 | 9 | 8 | 4"));
    assert!(note.contains("H1 — decompiler timeout"));
    assert!(parse(&log.replace("miss=1,1,5", "miss=1,2,5"), 1).is_err());
    assert!(parse(&log.replace("miss=1,1,5", "miss=1,1,7"), 1).is_err());
    for bad in [log.replace("9,2,9", "9,2,10"), log.replace("detail=0,1", "detail=1,1"), log.replace("8,4,1,1", "8,4,1,0"), log.replace("child=1", "child=2")] {
        assert!(parse(&bad, 1).is_err());
    }
    Ok(())
}
