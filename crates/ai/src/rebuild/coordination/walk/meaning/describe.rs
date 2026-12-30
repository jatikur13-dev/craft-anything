use super::{Node, Value, json};
pub(super) fn action(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "" => ("", ""),
        "timer" => ("accesses a system clock", "mengakses penghitung waktu sistem"),
        "file_open" => ("opens a file or device", "membuka berkas atau perangkat"),
        "file_read" => ("reads data from a file or device", "membaca data dari berkas atau perangkat"),
        "file_write" => ("writes data to a file or device", "menulis data ke berkas atau perangkat"),
        "allocate" => ("allocates or resizes memory", "menyediakan atau mengubah ukuran memori"),
        "release" => ("releases memory", "membebaskan memori"),
        "copy" => ("copies a memory range", "menyalin rentang memori"),
        "fill" => ("fills a memory range", "mengisi rentang memori"),
        "compare" => ("compares strings or buffers", "membandingkan teks atau blok data"),
        "start_work" => ("starts or queues work", "memulai atau mengantrekan pekerjaan"),
        "wait" => ("waits for a delay or event", "menunggu jeda atau kejadian"),
        "lock" => ("acquires a synchronization lock", "mengambil kunci sinkronisasi"),
        "unlock" => ("releases a synchronization lock", "melepas kunci sinkronisasi"),
        "input_read" => ("reads input device state", "membaca keadaan perangkat kendali"),
        "vibration" => ("sets controller vibration", "mengatur getaran kontroler"),
        "graphics_init" => ("creates a graphics device or factory", "menyiapkan perangkat atau pabrik objek grafis"),
        "audio_init" => ("creates an audio engine", "menyiapkan mesin audio"),
        "window_create" => ("creates a window", "membuat jendela"),
        "convert_text" => ("converts a text encoding", "mengonversi pengodean teks"),
        "return_only" => ("returns immediately", "langsung kembali ke pemanggil"),
        "zero_result" => ("clears the result register and returns", "menolkan register hasil lalu kembali"),
        "address_math" => ("computes an address expression and returns", "menghitung ekspresi alamat lalu kembali"),
        "constant_result" => ("places a constant in the result register and returns", "mengisi register hasil dengan konstanta lalu kembali"),
        "register_copy" => ("copies a register to the result register and returns", "menyalin register ke register hasil lalu kembali"),
        "short_load" => ("loads a memory operand and returns", "membaca operand dari memori lalu kembali"),
        "short_store" => ("writes a memory operand and returns", "menulis operand ke memori lalu kembali"),
        _ => return None,
    })
}

pub(super) fn topic(key: &str) -> Option<&'static str> {
    Some(match key {
        "render" => "rendering",
        "shading" => "shader",
        "scaling" => "penskalaan",
        "stream" => "pemuatan aset",
        "jobs" => "antrean kerja",
        "clock" => "waktu simulasi",
        "control" => "kendali",
        "pose" => "kerangka",
        "animation" => "animasi",
        "motion" => "gerakan",
        "physics" => "fisika",
        "combat" => "pertarungan",
        "camera" => "kamera",
        "audio" => "audio",
        "hitbox" => "area benturan",
        "shape" => "bentuk tabrakan",
        "damage" => "kerusakan",
        "factor" => "pengali kerusakan",
        "health" => "kesehatan",
        "parry" => "tangkisan",
        "perfect" => "tangkisan sempurna",
        "window" => "waktu tangkisan",
        "event" => "kejadian animasi",
        "weapon" => "senjata",
        "strike" => "serangan",
        "quest" => "misi",
        "dialogue" => "dialog",
        "scene" => "adegan",
        "progress" => "progres",
        "chapter" => "bab",
        "cast" => "tokoh",
        "subtitle" => "takarir",
        "stealth" => "aksi senyap",
        "crouch" => "jongkok",
        "npc" => "perilaku NPC",
        _ => return None,
    })
}

pub(super) fn ids(v: &[usize]) -> Vec<usize> {
    v.iter().map(|x| x + 1).collect()
}

fn role(n: &Node) -> (&'static str, &'static str, &'static str) {
    let a = &n.values;
    if a[1] == 2 {
        return ("external", "External reference. Implementation is outside the inventory", "Rujukan eksternal. Implementasinya berada di luar inventaris");
    }
    if a[3] == 0 {
        return ("unknown", "No instruction was identified", "Tidak ada instruksi yang dikenali");
    }
    if n.thunk.is_some() {
        return ("forward", "Forwards control", "Meneruskan kendali");
    }
    if !n.action.is_empty() {
        let (en, id) = action(&n.action).unwrap_or_default();
        return ("short_sequence", en, id);
    }
    if a[6] == 0 && a[7] == 0 && !n.jumps.is_empty() {
        return ("jump", "Transfers control across function boundaries", "Melompat ke fungsi lain");
    }
    if n.calls.len() >= 3 && a[5] > 0 {
        return ("branch_calls", "Branches and calls multiple functions", "Bercabang dan memanggil beberapa fungsi");
    }
    if a[7] > 0 {
        return ("indirect", "Uses an indirect call whose target can vary", "Memakai panggilan tak langsung yang tujuannya bisa berubah");
    }
    if a[6] > 0 {
        return ("calls", "Calls another routine", "Memanggil rutin lain");
    }
    if a[19..=23].iter().any(|&v| v > 0) {
        return ("float", "Calculates with floating-point values", "Menghitung dengan bilangan pecahan");
    }
    if a[13] > 0 && a[11] > 0 {
        return ("read_write", "Reads and writes memory", "Membaca dan menulis memori");
    }
    if a[13] > 0 {
        return ("write", "Writes to memory", "Menulis ke memori");
    }
    if a[5] > 0 && (a[26] > 0 || a[24] > 0) {
        return ("condition", "Compares values and branches", "Membandingkan nilai dan bercabang");
    }
    if a[11] > 0 {
        return ("read", "Reads from memory", "Membaca memori");
    }
    if a[27] > 0 {
        return ("bits", "Manipulates bits", "Mengolah bit");
    }
    if a[25] > 0 {
        return ("integer", "Performs integer arithmetic", "Melakukan aritmetika bilangan bulat");
    }
    ("unknown", "Purpose unresolved from this profile", "Tujuannya belum dapat ditentukan dari profil ini")
}

fn summary(g: &[Node], n: &Node, id: bool) -> String {
    let (_, en, indo) = role(n);
    let mut text = String::from(if id { indo } else { en });
    let a = &n.values;
    if let Some(t) = n.thunk {
        text.push_str(&format!(" → G{:05}", t + 1));
    }
    text.push('.');
    if a[1] == 2 && !n.action.is_empty() {
        let (en, indo) = action(&n.action).unwrap_or_default();
        text.push_str(&if id { format!(" Kategori impor ini {indo}.") } else { format!(" This import {en}.") });
    }
    if a[1] != 2 && a[3] > 0 {
        let mut facts = Vec::new();
        for (j, en, indo) in [
            (5, "conditional jumps", "lompatan bersyarat"),
            (6, "direct calls", "panggilan langsung"),
            (7, "indirect calls", "panggilan tak langsung"),
            (11, "loads", "pembacaan memori"),
            (13, "stores", "penulisan memori"),
            (19, "float additions", "penjumlahan pecahan"),
            (20, "float subtractions", "pengurangan pecahan"),
            (21, "float products", "perkalian pecahan"),
            (22, "float divisions", "pembagian pecahan"),
            (23, "square roots", "akar kuadrat"),
            (24, "float comparisons", "perbandingan pecahan"),
            (25, "integer calculations", "operasi bilangan bulat"),
            (26, "integer comparisons", "perbandingan bilangan bulat"),
            (27, "bit operations", "operasi bit"),
        ] {
            if a[j] > 0 {
                facts.push(format!("{} {}", a[j], if id { indo } else { en }));
            }
        }
        if !facts.is_empty() {
            text.push_str(&format!(" {} {}.", if id { "Teramati" } else { "Observed" }, facts.join(", ")));
        }
    }
    if !n.tags.is_empty() {
        let tags = n.tags.iter().map(|s| if id { topic(s).unwrap_or(s) } else { s.as_str() }).collect::<Vec<_>>().join(", ");
        text.push_str(&if id { format!(" Petunjuk dari teks atau simbol terkait {tags}.") } else { format!(" Text or symbol hints include {tags}.") });
    }
    // One edge only. Never propagate a neighbour's category into this function's role.
    for (list, en, indo) in [
        (&n.calls, "Calls", "Memanggil"),
        (&n.callers, "Called by", "Dipanggil oleh"),
        (&n.imports, "Refers to", "Merujuk ke"),
        (&n.jumps, "Jumps to", "Melompat ke"),
    ] {
        if let Some(&to) = list.iter().find(|&&t| !g[t].action.is_empty() || !g[t].tags.is_empty()).or_else(|| list.first()) {
            let other = &g[to];
            let relation = if id { indo } else { en };
            text.push_str(&format!(" {relation} G{:05}", to + 1));
            if !other.action.is_empty() {
                let (en, indo) = action(&other.action).unwrap_or_default();
                text.push_str(&format!(" ({})", if id { indo } else { en }));
            } else if let Some(t) = other.tags.first() {
                text.push_str(&if id { format!(" (petunjuk {})", topic(t).unwrap_or(t)) } else { format!(" ({t} hint)") });
            }
            text.push('.');
        }
    }
    text
}

pub(super) fn record(g: &[Node], i: usize) -> Value {
    let n = &g[i];
    let a = &n.values;
    let level = if n.raw {
        "instruction"
    } else if a[1] == 2 || a[3] == 0 {
        "none"
    } else {
        "high"
    };
    json!({"id":i+1,"db_id":n.db,"role":role(n).0,"action":n.action,"tags":n.tags,
        "id_summary":summary(g,n,true),"en_summary":summary(g,n,false),
        "bytes":a[2],"instructions":a[3],"pcode":level,"direct_sites":a[6],"indirect_sites":a[7],
        "calls":ids(&n.calls),"callers":ids(&n.callers),"jumps":ids(&n.jumps),"jumped_from":ids(&n.jumped_from),
        "imports":ids(&n.imports),"used_by":ids(&n.used_by),"thunk":n.thunk.map(|i|i+1),"forwarded_by":ids(&n.forwarded_by)})
}
