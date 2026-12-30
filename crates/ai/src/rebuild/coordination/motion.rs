//! Read-only, timestamped study of explicitly supplied gameplay tutorials.
//! Contact sheets stay in the analysis project and are never installed as game content.
use super::{Result, hash, plain, reference::program, require};
use craft_anything_platform::process::Process;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const PIXELS: usize = 96 * 54;
const CELLS: usize = 16;
const MAX_FRAMES: usize = 1800;
const INPUT: &[&str] = &["-v", "error", "-protocol_whitelist", "file,pipe", "-format_whitelist", "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm"];

fn choose(times: &[f64], gray: &[u8]) -> Result<(Vec<usize>, Vec<usize>, usize, f64)> {
    let n = times.len();
    require(
        (CELLS..=MAX_FRAMES).contains(&n) && gray.len() == n * PIXELS && times.iter().all(|t| t.is_finite()) && times.windows(2).all(|ts| ts[0] < ts[1]),
        "Inconsistent frame count or timestamps",
    )?;
    let overview = (0..CELLS).map(|i| i * (n - 1) / (CELLS - 1)).collect();
    // Choose a short cluster of sustained change and avoid isolated hard cuts.
    let mut differences = vec![0.0f64; n];
    for (k, difference) in differences.iter_mut().enumerate().skip(1) {
        let (a, b) = gray.split_at(k * PIXELS);
        let delta = a[a.len() - PIXELS..].iter().zip(&b[..PIXELS]).map(|(&x, &y)| x.abs_diff(y) as usize).sum::<usize>();
        *difference = delta as f64 / (PIXELS * 255) as f64;
    }
    let mut peak = 2;
    let mut best = -1.;
    for i in 2..n - 2 {
        let mut window = [0.0f64; 5];
        window.copy_from_slice(&differences[i - 2..=i + 2]);
        window.sort_by(f64::total_cmp);
        if window[2] > best {
            peak = i;
            best = window[2];
        }
    }
    let start = peak.saturating_sub(CELLS / 2).min(n - CELLS);
    Ok((overview, (start..start + CELLS).collect(), peak, best))
}
pub(super) fn study(clips: &[PathBuf], out: &Path) -> Result<Value> {
    require((1..=6).contains(&clips.len()), "Choose one to six short tutorial clips")?;
    let mut frames = vec![];
    let mut metadata = vec![];
    for (idx, file) in clips.iter().enumerate() {
        require(file.is_absolute() && !file.to_string_lossy().starts_with(r"\\") && !clips[..idx].contains(file), "Use distinct local clips")?;
        plain(file)?;
        let ext = file.extension().and_then(|v| v.to_str()).unwrap_or("").to_ascii_lowercase();
        require(
            matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm") && file.is_file() && file.metadata()?.len() <= 128 * 1024 * 1024,
            "Use short local videos up to 128 MiB",
        )?;
        let probe = Process::new(program("ffprobe")?)
            .args(INPUT)
            .args([
                "-threads",
                "1",
                "-select_streams",
                "v:0",
                "-read_intervals",
                "%+31",
                "-show_entries",
                "frame=best_effort_timestamp_time:stream=width,height,avg_frame_rate:format=duration",
                "-of",
                "json",
            ])
            .arg(file)
            .timeout(Duration::from_secs(40))
            .stdout_cap(2 * 1024 * 1024)
            .run_checked()?;
        let info: Value = serde_json::from_slice(&probe.stdout)?;
        let seconds = info["format"]["duration"].as_str().ok_or("Missing duration")?.parse::<f64>()?;
        require(seconds > 0. && seconds <= 30.0, "Use tutorial clips up to 30 seconds")?;
        let times: Vec<f64> = info["frames"]
            .as_array()
            .ok_or("Missing frame data")?
            .iter()
            .map(|f| f["best_effort_timestamp_time"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(f64::NAN))
            .collect();
        require((CELLS..=MAX_FRAMES).contains(&times.len()), "Use clips with 16 to 1800 frames")?;
        let ff = program("ffmpeg")?;
        let input = || {
            Process::new(&ff)
                .args(["-nostdin", "-n"])
                .args(INPUT)
                .args(["-threads", "1", "-i"])
                .arg(file)
                .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-map_metadata", "-1", "-fps_mode", "passthrough", "-threads", "1"])
                .timeout(Duration::from_secs(45))
        };
        let pixels = input()
            .args(["-vf", "scale=96:54:flags=area,format=gray", "-frames:v", "1801", "-f", "rawvideo", "pipe:1"])
            .stdout_cap(PIXELS * (MAX_FRAMES + 1))
            .run_checked()?;
        let (overview, burst, peak, score) = choose(&times, &pixels.stdout)?;
        let id = format!("V{}", idx + 1);
        metadata.push(json!({"id":id,"seconds":seconds,"source_frames":times.len(),"stream":info["streams"][0],
            "change_peak_s":times[peak],"change_median_5":score,"sha256":hash(&fs::read(file)?)}));
        for (kind, selection) in [("overview", overview), ("burst", burst)] {
            let name = format!("shot-{:02}.png", frames.len() + 1);
            let dest = out.join(&name);
            let expr = selection.iter().map(|n| format!("eq(n\\,{n})")).collect::<Vec<_>>().join("+");
            let filter = format!(
                "select={expr},scale=352:198:force_original_aspect_ratio=decrease,pad=352:198:(ow-iw)/2:(oh-ih)/2,setsar=1,tile=4x4:padding=2:margin=2"
            );
            input().args(["-vf", &filter, "-frames:v", "1"]).arg(&dest).run_checked()?;
            let bytes = fs::read(&dest)?;
            require(bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() < 8 * 1024 * 1024, "Bad frame grid")?;
            frames.push(json!({"clip":id,"file":name,"kind":kind,"indices":selection,"seconds_by_cell":selection.iter().map(|i|times[*i]).collect::<Vec<_>>(),"sha256":hash(&bytes)}));
        }
    }
    Ok(
        json!({"sampler":"Craft timeline","decoder":"FFmpeg","grid":"Each PNG is 4 columns by 4 rows. Read cells 1-16 left to right, then top to bottom. seconds_by_cell contains actual presentation timestamps. Each clip has its own clock. The burst covers sustained image change, not a detected input or hit. Cuts, camera and effects affect this signal.","clips":metadata,"frames":frames}),
    )
}
#[test]
fn motion_selection_rejects_bad_timing_and_ignores_one_cut() -> Result<()> {
    let times = (0..40).map(|i| i as f64 / 30.).collect::<Vec<_>>();
    let mut gray = vec![0; 40 * PIXELS];
    gray[5 * PIXELS..].fill(255);
    for i in (23..31).step_by(2) {
        gray[i * PIXELS..(i + 1) * PIXELS].fill(50);
    }
    let (grid, burst, peak, _) = choose(&times, &gray)?;
    assert_eq!((grid.len(), grid[0], grid[15]), (16, 0, 39));
    assert!(peak >= 23 && burst.contains(&peak) && burst[15] - burst[0] == 15);
    assert!(choose(&times[..39], &gray).is_err());
    assert!(choose(&[0.; 40], &gray).is_err());
    Ok(())
}

pub(super) fn timeline(root: &Path) -> Result<Option<Value>> {
    let path = super::workspace(root).join(".game-input/manifest.json");
    if !path.try_exists()? {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(&super::read(&path, 64 * 1024)?)?;
    Ok((v["video"]["sampler"] == "Craft timeline").then(|| v["video"].clone()))
}
pub(super) fn annotate(video: &Value, input: &Value) -> Result<Value> {
    let sheets = video["frames"].as_array().ok_or("No sheets")?;
    let rows = input.as_array().ok_or("Expected array of observations")?;
    require(!sheets.is_empty() && sheets.len() <= 12 && rows.len() <= 5 * sheets.len(), "Invalid number of observations")?;
    let mut sorted = vec![];
    for sheet in sheets {
        let mut cells = std::collections::BTreeMap::new();
        for row in rows.iter().filter(|r| r["sheet"] == sheet["file"]) {
            let cell = row["cell"].as_u64().filter(|k| (1..=16).contains(k)).ok_or("Expected cell 1-16")? as usize;
            let text =
                row["observation"].as_str().map(str::trim).filter(|t| !t.is_empty() && t.len() <= 400).ok_or("Expected observation text within 400 bytes")?;
            let t = sheet["seconds_by_cell"][cell - 1].as_f64().ok_or("Missing frame time")?;
            let item = json!({"clip":sheet["clip"],"sheet":sheet["file"],"kind":sheet["kind"],"index":sheet["indices"][cell-1],"cell":cell,"seconds":t,"observation":text});
            require(cells.insert(cell, item).is_none(), "Duplicate cell on sheet")?;
        }
        require((2..=5).contains(&cells.len()), "Need two to five distinct cells for every sheet")?;
        sorted.extend(cells.into_values());
    }
    require(sorted.len() == rows.len(), "Unknown sheet in report")?;
    Ok(json!({"timestamp_source":"ffprobe presentation timestamp","observations":sorted,"scope":"Visual interpretation. No live input was captured."}))
}
#[test]
fn motion_annotations_use_source_timestamps_and_reject_unknowns() -> Result<()> {
    let v = json!({"frames":[{"file":"shot-01.png","seconds_by_cell":[0.2,0.4],"indices":[2,4]}]});
    let mut rows = json!([{"sheet":"shot-01.png","cell":2,"seconds":99,"observation":"landing"},{"sheet":"shot-01.png","cell":1,"observation":"lift"}]);
    assert_eq!(annotate(&v, &rows)?["observations"][1]["seconds"], 0.4);
    for bad in [0, 1, 17] {
        rows[0]["cell"] = json!(bad);
        assert!(annotate(&v, &rows).is_err());
    }
    rows[0]["cell"] = json!(2);
    rows[0]["sheet"] = json!("other.png");
    assert!(annotate(&v, &rows).is_err());
    Ok(())
}
