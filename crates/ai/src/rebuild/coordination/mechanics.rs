//! Fixed, validated counts from the optional game mechanics probe. No untrusted strings.
use super::{Result, require};
use std::collections::BTreeMap;
const FOCUS: &[&str] = &[
    "combat",
    "animation",
    "hitbox",
    "shape",
    "damage",
    "factor",
    "health",
    "parry",
    "perfect",
    "window",
    "event",
    "weapon",
    "strike",
    "physics",
    "clock",
    "quest",
    "dialogue",
    "scene",
    "progress",
    "chapter",
    "cast",
    "subtitle",
];
const PAIRS: &[&str] = &[
    "combat_animation",
    "strike_animation",
    "weapon_animation",
    "event_combat",
    "hitbox_animation",
    "hitbox_shape",
    "hitbox_damage",
    "physics_combat",
    "damage_health",
    "damage_factor",
    "damage_combat",
    "parry_animation",
    "parry_clock",
    "parry_window",
    "parry_combat",
    "parry_damage",
    "quest_progress",
    "quest_dialogue",
    "quest_scene",
    "dialogue_scene",
    "dialogue_cast",
    "scene_subtitle",
];
const FLOW: &[&str] = &["scope", "damage", "parry", "hitbox", "shape", "animation", "combat", "window", "factor"];
const TRACE: &[&str] = &["combat", "animation", "parry", "window", "perfect", "hitbox", "shape", "damage", "factor", "health"];
const CLUSTER: &[&str] = &["combat", "animation", "damage", "shape", "factor", "health", "parry"];
const VIA: &[&str] = &[
    "combat_animation",
    "hitbox_animation",
    "hitbox_shape",
    "hitbox_damage",
    "damage_health",
    "damage_factor",
    "damage_combat",
    "parry_animation",
    "parry_window",
    "parry_combat",
    "parry_damage",
];
const PARAMS: &[&str] = &[
    "parrywindowms",
    "perfectparrywindowms",
    "parrywindowframes",
    "perfectparrywindowframes",
    "hitboxradiuscm",
    "hitboxheightcm",
    "hitboxwidthcm",
    "basedamage",
    "damagemultiplier",
];
pub(super) fn validate(key: &str, v: &str) -> Result<()> {
    let fields = v
        .split(',')
        .map(|s| {
            require(!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()), "Invalid game measurements")?;
            Ok(s.parse::<u32>()?)
        })
        .collect::<Result<Vec<_>>>()?;
    let n = fields.len();
    let valid = match key.split_once('_') {
        Some(("focus", id)) => {
            FOCUS.contains(&id)
                && n == 6
                && fields[2] <= fields[1]
                && fields[3] <= fields[1]
                && fields[3] <= 4096
                && fields[4] <= fields[3]
                && fields[5] <= fields[4]
        }
        Some(("pair", id)) => PAIRS.contains(&id) && n == 9,
        Some(("local", id)) => TRACE.contains(&id) && n == 9 && fields[0] <= 512 && fields[1..5].iter().all(|v| *v <= fields[0]) && fields[5] <= 2048,
        Some(("cluster", id)) => CLUSTER.contains(&id) && n == 2,
        Some(("via", id)) => VIA.contains(&id) && n == 4,
        Some(("table", "bytes")) => n == 1 && fields[0] <= 16 * 1024 * 1024,
        None if key == "registry" => n == 9 && fields[1] <= 150000 && fields[4] <= fields[2] && fields[5] <= fields[2],
        Some(("flow", "scope")) => n == 4 && fields[1] <= fields[0] && fields[2] <= fields[0] - fields[1] && fields[2] <= 24 && fields[3] <= fields[2],
        Some(("flow", id)) => FLOW.contains(&id) && n == 4 && fields[0] <= 24 && fields[1..].iter().all(|f| *f <= fields[0]),
        Some(("setting", id)) => {
            PARAMS.contains(&id) && (1..=16).contains(&n) && fields.iter().all(|f| *f <= 99_999_999) && fields.windows(2).all(|a| a[0] < a[1])
        }
        _ => key == "formula" && n == 1,
    };
    require(valid, "Unknown or inconsistent mechanics evidence")
}
pub(super) fn check_report(records: &[serde_json::Value], report: &str) -> Result<()> {
    let mut inventory = records.iter().filter(|r| r["operation"] == "ghidra_game_format").peekable();
    if inventory.peek().is_none() {
        return Ok(());
    }
    let words: std::collections::HashSet<_> = report.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').collect();
    let ids = inventory.filter_map(|r| r["id"].as_str()).filter(|id| id.bytes().all(|b| b.is_ascii_uppercase() || b == b'_'));
    for id in ["PACKAGE", "LAYOUT", "MEDIA"].into_iter().chain(ids) {
        require(words.contains(id), &format!("Missing Craft evidence ID {id}"))?;
    }
    Ok(())
}
pub(super) fn facts(data: &BTreeMap<String, String>) -> Result<Vec<(&'static str, String)>> {
    for (kind, names) in [("focus", FOCUS), ("pair", PAIRS), ("flow", FLOW), ("local", TRACE), ("cluster", CLUSTER), ("via", VIA)] {
        for name in names {
            let key = format!("{kind}_{name}");
            validate(&key, data.get(&key).ok_or("Missing mechanics measurement")?)?;
        }
    }
    let formula = data.get("formula").ok_or("Missing formula pattern count")?;
    let mut rows=vec![
        ("MECHANICS","Focus columns per topic: matched labels, code sites, referring functions, sites checked, sites with a direct call in the next 8 instructions before a branch, highest site count for one such destination. Repeated calls can indicate registration, not gameplay.".into()),
        ("COLOCATION","Pair A_B: functions with both tags, same sites, shared nearby call targets, direct A>B and B>A sources, two-hop A>B and B>A intermediates, common callers, common callees. Last six use exclusive endpoints. Middle nodes are outside both groups. Overlap need not mean interaction.".into()),
    ];
    for (id, groups, relations) in [
        ("MOTION_LINKS", &["combat", "animation", "strike", "weapon", "event"][..], &PAIRS[..4]),
        ("HITBOX", &["hitbox", "shape", "physics"][..], &PAIRS[4..8]),
        ("DAMAGE", &["damage", "factor", "health"][..], &PAIRS[8..11]),
        ("PARRY", &["parry", "perfect", "window", "clock"][..], &PAIRS[11..16]),
        ("NARRATIVE", &["quest", "progress", "chapter"][..], &PAIRS[16..19]),
        ("DIALOGUE", &["dialogue", "scene", "cast", "subtitle"][..], &PAIRS[19..]),
    ] {
        let mut line = Vec::new();
        for (kind, names) in [("focus", groups), ("pair", relations)] {
            for name in names {
                line.push(format!("{name} {}", data[&format!("{kind}_{name}")]));
            }
        }
        rows.push((id, line.join("; ")));
    }
    rows.push(("DATAFLOW",format!("Candidates / over 32 KiB / attempted / high P-code available: {}. Per group: studied functions, multiply feeding add/sub, subtraction feeding comparison, two float multiplies feeding add. Motifs only, not bound to a gameplay value. Limit 24 functions and 45s.",data["flow_scope"])));
    rows.push(("MOTIFS", FLOW[1..].iter().map(|name| format!("{name} {}", data[&format!("flow_{name}")])).collect::<Vec<_>>().join("; ")));
    rows.push(("PARAMETERS",format!("Strict text probes only: parry and perfect parry windows in ms or frames, hitbox radius/height/width in cm, base damage and damage multiplier. {} keys matched. Exact damage=baseDamage*damageMultiplier text count {}. Neither proves use.",PARAMS.iter().filter(|p|data.contains_key(&format!("setting_{p}"))).count(),formula)));
    for name in PARAMS {
        let key = format!("setting_{name}");
        if let Some(values) = data.get(&key) {
            validate(&key, values)?;
            let numbers =
                values.split(',').map(|s| s.parse::<u32>().map(|v| format!("{:.3}", v as f64 / 1000.))).collect::<std::result::Result<Vec<_>, _>>()?;
            rows.push((*name, format!("Static literal candidates for {name} (up to 16): {}", numbers.join(", "))));
        }
    }
    let reg = data.get("registry").ok_or("Missing large-function statistics")?;
    let bytes = data.get("table_bytes").ok_or("Missing table measurement")?;
    validate("registry", reg)?;
    validate("table_bytes", bytes)?;
    let join = |prefix: &str, names: &[&str]| names.iter().map(|id| format!("{id} {}", data[&format!("{prefix}_{id}")])).collect::<Vec<_>>().join("; ");
    rows.push(("REGISTRY",format!("Parry functions over 32 KiB: functions, instructions (cap 150000), direct calls, other calls, distinct direct targets, calls to most common target, conditional transfers, common x86 float arithmetic/compare mnemonics, focus groups present: {reg}. Not a classification.")));
    rows.push((
        "CLUSTER",
        format!("Functions shared with large parry group, sites followed by any same direct target as parry (all sizes): {}.", join("cluster", CLUSTER)),
    ));
    rows.push(("LOCALITY",format!("Per group: sites checked (cap 512), in large functions, near float math, ordered compare, conditional branch (12 instructions up to control flow), aligned 64-bit pointer slots (cap 2048, {bytes} bytes scanned), slot readers, nearby global write targets, readers outside group.")));
    rows.push(("NEAR_A", join("local", &TRACE[..5])));
    rows.push(("NEAR_B", join("local", &TRACE[5..])));
    rows.push(("INDIRECTION","Via A_B: shared pointer-slot reader functions, shared external readers of nearby writes, readers of writes near A also tagged B and vice versa. Up to 512 references per slot. Only resolved reads. Proximity to a write, including after one call, does not prove data flow.".into()));
    rows.push(("VIA_A", join("via", &VIA[..6])));
    rows.push(("VIA_B", join("via", &VIA[6..])));
    Ok(rows)
}

#[test]
fn bounded_measurements_require_complete_unambiguous_reports() -> Result<()> {
    for (k, v) in [
        ("focus_combat", "3,3,4,3,2,2"),
        ("flow_scope", "8,6,5,5"),
        ("pair_foo_bar", "0,0,0,0,0,0,0,0,0"),
        ("flow_parry", "1,2,0,0"),
        ("setting_parrywindowms", "bad"),
        ("setting_hitboxwidthcm", "2,2"),
        ("formula", "1,2"),
    ] {
        assert!(validate(k, v).is_err());
    }
    let mut data = BTreeMap::new();
    for (key, ids, values) in [("focus", FOCUS, "2,4,2,4,3,2"), ("pair", PAIRS, "1,0,1,0,0,0,0,0,0"), ("flow", FLOW, "2,0,1,1")] {
        for name in ids {
            data.insert(format!("{key}_{name}"), values.to_owned());
        }
    }
    for (prefix, keys, counts) in [("local", TRACE, "2,0,0,1,0,0,0,0,0"), ("cluster", CLUSTER, "1,1"), ("via", VIA, "0,0,0,0")] {
        for id in keys {
            data.insert(format!("{prefix}_{id}"), counts.into());
        }
    }
    data.insert("registry".into(), "0,0,0,0,0,0,0,0,0".into());
    data.insert("table_bytes".into(), "8192".into());
    assert!(facts(&data).is_err());
    data.insert("formula".into(), "0".into());
    let report = facts(&data)?;
    let s = report.iter().map(|e| e.0).collect::<Vec<_>>().join(" ");
    let records = report.iter().map(|(id, _)| serde_json::json!({"operation":"ghidra_game_format","id":id})).collect::<Vec<_>>();
    let s = format!("PACKAGE LAYOUT MEDIA {s}");
    check_report(&records, &s)?;
    for id in ["HITBOX", "NARRATIVE", "DIALOGUE", "VIA_B"] {
        assert!(check_report(&records, &s.replace(id, &format!("NO{id}"))).is_err());
    }
    data.remove("pair_quest_dialogue");
    assert!(facts(&data).is_err());
    data.insert("pair_quest_dialogue".into(), "0,0,0,0,0,0,0,0,0".into());
    data.insert("setting_perfectparrywindowms".into(), "125000".into());
    assert!(facts(&data)?.iter().any(|(_, v)| v.contains("125.000")));
    data.remove("pair_combat_animation");
    assert!(facts(&data).is_err());
    Ok(())
}
