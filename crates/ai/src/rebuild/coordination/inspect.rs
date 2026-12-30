//! Read data, never run a submitted game or a command found in the data.
use super::{Result, read, require};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{collections::BTreeSet, path::Path};

fn rows<'a>(v: &'a V, key: &str) -> Result<&'a Vec<V>> {
    v[key].as_array().ok_or_else(|| format!("Expected array: {key}").into())
}
fn str_at<'a>(v: &'a V, key: &str) -> Result<&'a str> {
    v[key].as_str().filter(|x| !x.trim().is_empty()).ok_or_else(|| format!("Missing text: {key}").into())
}
fn unique_ids(v: &V, key: &str) -> Result<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    for r in rows(v, key)? {
        let id = str_at(r, "id")?;
        require(id.len() <= 100 && ids.insert(id.to_string()), "Duplicate or invalid contract ID")?;
    }
    Ok(ids)
}
/// Subset of the Recreate-AAA analysis/game_design.json handoff.
pub fn design(v: &V) -> Result<V> {
    let evidence = unique_ids(v, "evidence")?;
    let reqs = unique_ids(v, "observable_requirements")?;
    require(!reqs.is_empty(), "Empty observable_requirements")?;
    let mut gaps = vec![];
    for r in rows(v, "observable_requirements")? {
        let id = str_at(r, "id")?;
        let refs = rows(r, "evidence_refs")?;
        for e in refs {
            require(e.as_str().is_some_and(|s| evidence.contains(s)), "Unknown evidence ID")?;
        }
        if refs.is_empty() || r["evidence_status"] == "uncertain" {
            gaps.push(id);
        }
    }
    if !v["reference_checkpoints"].is_null() {
        unique_ids(v, "reference_checkpoints")?;
        for point in rows(v, "reference_checkpoints")? {
            for r in rows(point, "requirement_ids")? {
                require(r.as_str().is_some_and(|s| reqs.contains(s)), "Unknown checkpoint requirement")?;
            }
        }
    }
    let timeline = &v["input_timeline"];
    if !timeline.is_null() {
        let mut last = 0.;
        for key in rows(timeline, "actions")? {
            let at = key["t"].as_f64().ok_or("Action needs numeric t")?;
            require(at >= last && timeline["controls"][str_at(key, "action")?].is_string(), "Unbound or out-of-order control")?;
            last = at;
        }
    }
    Ok(
        json!({"requirements":reqs.len(),"evidence":evidence.len(),"unresolved":gaps,"controls":timeline["controls"],"lifecycle":v["lifecycle"],"source_mode":v["source_mode"]}),
    )
}

fn difference(a: &V, b: &V, at: &str) -> Option<String> {
    match (a, b) {
        (V::Array(a), V::Array(b)) => {
            for (i, (l, r)) in a.iter().zip(b).enumerate() {
                if let Some(d) = difference(l, r, &format!("{at}[{i}]")) {
                    return Some(d);
                }
            }
            if a.len() != b.len() {
                return Some(format!("{at}.length: {} vs {}", a.len(), b.len()));
            }
            None
        }
        (V::Object(a), V::Object(b)) => {
            for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                let p = format!("{at}.{k}");
                match (a.get(k), b.get(k)) {
                    (Some(l), Some(r)) => {
                        if let Some(d) = difference(l, r, &p) {
                            return Some(d);
                        }
                    }
                    _ => return Some(format!("{p}: missing field")),
                }
            }
            None
        }
        (V::Number(x), V::Number(y)) if x.as_f64() == y.as_f64() && !(x.is_i64() && y.is_i64()) => None,
        _ if a == b => None,
        _ => Some(format!("{at}: {} vs {}", super::short(&a.to_string(), 60), super::short(&b.to_string(), 60))),
    }
}
/// Keep expected states out of imported project folders, even when an agent looks
/// beyond its turn directory. Only compare actual replay outputs to the digests.
fn frame_digest(v: &V) -> Result<String> {
    fn canonical(v: &mut V) {
        match v {
            V::Object(map) => {
                map.sort_keys();
                for x in map.values_mut() {
                    canonical(x)
                }
            }
            V::Array(seq) => {
                for x in seq {
                    canonical(x)
                }
            }
            V::Number(n) if n.is_f64() => {
                if let Some(x) = n.as_f64()
                    && x.fract() == 0.0
                    && x.abs() <= 9_007_199_254_740_991.0
                {
                    *v = json!(x as i64);
                }
            }
            _ => {}
        }
    }
    let mut frame = v.clone();
    canonical(&mut frame);
    Ok(super::hash(&serde_json::to_vec(&frame)?))
}
pub(super) fn stage_case(mut v: V) -> Result<V> {
    require(v.get("frame_hashes").is_none(), "Supply a recording with raw states")?;
    validate_case(&v)?;
    let digests = rows(&v, "trace")?.iter().map(frame_digest).collect::<Result<Vec<_>>>()?;
    v.as_object_mut().ok_or("Expected case object")?.remove("trace");
    v["frame_hashes"] = json!(digests);
    Ok(v)
}
pub fn validate_case(v: &V) -> Result<()> {
    if v.get("frame_hashes").is_some() {
        let hashes = rows(v, "frame_hashes")?;
        rows(v, "tape")?;
        return require(
            v.get("trace").is_none()
                && !rows(v, "inputs")?.is_empty()
                && !hashes.is_empty()
                && hashes.iter().all(|x| x.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))),
            "Invalid recorded frame hashes",
        );
    }
    rows(v, "tape")?;
    require(!rows(v, "inputs")?.is_empty() && !rows(v, "trace")?.is_empty(), "Replay needs inputs and recorded states")
}
/// rea-games port response: {trace, tapeUsed}. Check every frame, including the starting state.
pub fn compare(case: &V, output: &V) -> Result<V> {
    validate_case(case)?;
    let n = rows(case, "tape")?.len();
    let used = output["tapeUsed"].as_u64().ok_or("Missing integer tapeUsed")?;
    let actual = rows(output, "trace")?;
    if let Some(expected) = case["frame_hashes"].as_array() {
        let mut diff = None;
        for (i, (frame, expected)) in actual.iter().zip(expected).enumerate() {
            if frame_digest(frame)? != *expected {
                diff = Some(format!("trace[{i}]: recorded state differs"));
                break;
            }
        }
        let diff = diff
            .or_else(|| (actual.len() != expected.len()).then(|| format!("trace: expected {} states, got {}", expected.len(), actual.len())))
            .or_else(|| (used != n as u64).then(|| format!("tapeUsed: expected {n}, got {used}")));
        return Ok(json!({"passed":diff.is_none(),"first_difference":diff,"inputs":rows(case,"inputs")?.len(),"frames":expected.len(),"random_used":used}));
    }
    let diff = difference(&case["trace"], &output["trace"], "trace").or_else(|| (used != n as u64).then(|| format!("tapeUsed: expected {n}, got {used}")));
    Ok(json!({"passed":diff.is_none(),"first_difference":diff,"inputs":rows(case,"inputs")?.len(),"frames":rows(case,"trace")?.len(),"random_used":used}))
}

#[derive(Deserialize, Serialize, Debug)]
struct Interaction {
    action: String,
    input_ms: f64,
    feedback_ms: Option<f64>,
    expected: String,
    reached: String,
}
/// This measures observed transitions, not how the player felt. Budget is supplied by the project.
pub fn inspect(v: &V) -> Result<V> {
    let budget = v["budget_ms"].as_u64().filter(|n| *n > 0).ok_or("Missing budget_ms")?;
    let events: Vec<Interaction> = serde_json::from_value(v["events"].clone())?;
    require(!events.is_empty(), "No UX observations")?;
    let mut times = Vec::new();
    let mut findings = vec![];
    let mut last = 0.0;
    for (i, e) in events.iter().enumerate() {
        require(!e.action.trim().is_empty() && !e.expected.trim().is_empty() && e.input_ms >= last, "Invalid or unordered UX event")?;
        last = e.input_ms;
        let delay = if let Some(ms) = e.feedback_ms {
            require(ms >= e.input_ms, "Feedback precedes input")?;
            let x = ms - e.input_ms;
            times.push(x);
            Some(x)
        } else {
            None
        };
        if delay.is_none_or(|t| t > budget as f64) || e.expected != e.reached {
            findings.push(json!({"index":i,"action":e.action,"feedback_ms":delay,"expected":e.expected,"reached":e.reached}));
        }
    }
    times.sort_by(f64::total_cmp);
    let p95 = times
        .get((times.len() * 95).div_ceil(100).saturating_sub(1))
        .map(|t| if t.fract() == 0.0 && *t < u64::MAX as f64 { json!(*t as u64) } else { json!(t) });
    Ok(
        json!({"passed":findings.is_empty(),"observations":events.len(),"budget_ms":budget,"p95_ms":p95,"problems":findings.len(),"findings":findings.into_iter().take(20).collect::<Vec<_>>()}),
    )
}

pub fn json_at(p: &Path) -> Result<V> {
    Ok(serde_json::from_str(&read(p, 64 * 1024 * 1024)?)?)
}

/// Compact index for an owner's Craft evidence export, including records produced with Ghidra.
/// Raw results, file paths, parameters and target strings never enter the order.
pub fn evidence_index(bundle: &V) -> Result<V> {
    require(bundle["format"] == "craft-anything-evidence-bundle" && bundle["version"] == 1, "Unsupported Craft evidence export")?;
    let records = rows(bundle, "records")?;
    let mut index = vec![];
    for item in records {
        let id = str_at(item, "id")?;
        let operation = str_at(item, "operation")?;
        require(id.len() <= 90 && operation.len() <= 120, "Invalid evidence fields")?;
        let summary = if item["carries_target_content"] == true {
            "[target text omitted]".into()
        } else {
            // SYSTEMS contains the column definitions used to read all four group records.
            let limit = if operation == "ghidra_game_format" && id == "SYSTEMS" { 512 } else { 320 };
            super::short(item["summary"].as_str().unwrap_or_default(), limit)
        };
        index.push(json!({"id":id,"operation":operation,"summary":summary,"confidence":item["confidence"].as_str(),"limitations":item["limitations"].as_array().map(Vec::len)}));
    }
    Ok(json!({"records":index,"unknown_count":rows(bundle,"unknowns")?.len(),"verified":false}))
}
