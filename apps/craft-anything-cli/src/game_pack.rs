//! Authenticated local snapshots. Passphrases arrive only on a private stdin pipe.
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    num::NonZeroU32,
    path::Path,
};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAGIC: &[u8; 8] = b"CRAFTPK1";
const LIMIT: usize = 128 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const HEADER: usize = 8 + 1 + 16 + 12;

#[derive(Clone, Copy, clap::ValueEnum, Debug, PartialEq)]
#[repr(u8)]
pub enum Kind {
    Memory = 1,
    Assets = 2,
}

fn ensure(ok: bool, msg: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(msg.into()) }
}
fn check_file(name: &str, kind: Kind) -> Result<()> {
    ensure(name.len() <= 768 && name.split('/').count() <= 24, "Path too deep or long")?;
    for part in name.split('/') {
        let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
        let reserved = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
            || (stem.starts_with("com") || stem.starts_with("lpt")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit();
        ensure(
            !reserved
                && !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.contains([':', '\\', '<', '>', '|', '?', '*', '"'])
                && !part.chars().any(char::is_control),
            "Unsafe package path",
        )?;
    }
    let ext = name.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
    // Review agents can leave Node test sources next to their reply. Never run them on restore.
    let turn_source = matches!(name.split('/').collect::<Vec<_>>().as_slice(),
        ["turns", id, _] if id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(ext.as_str(), "js" | "mjs" | "cjs"));
    let valid = match kind {
        Kind::Memory => matches!(ext.as_str(), "txt" | "md" | "json") || name == "memory/writer.lock" || turn_source,
        Kind::Assets => matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "bmp"
                | "tga"
                | "hdr"
                | "exr"
                | "ktx2"
                | "dds"
                | "wav"
                | "flac"
                | "ogg"
                | "mp3"
                | "m4a"
                | "mp4"
                | "webm"
                | "glb"
                | "gltf"
                | "bin"
                | "obj"
                | "mtl"
                | "fbx"
                | "blend"
                | "usd"
                | "usdz"
                | "json"
                | "atlas"
        ),
    };
    ensure(valid, "Unexpected file type. Select only an evidence, team memory or asset folder.")
}
fn plain(p: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(p)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure(m.file_attributes() & 0x400 == 0, "Reparse points are not allowed")?;
    }
    ensure(m.is_file() || m.is_dir(), "Expected a plain local file or folder")?;
    Ok(m)
}
fn collect(root: &Path, dir: &Path, kind: Kind, names: &mut Vec<String>, budget: &mut usize) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let meta = plain(&path)?;
        let relative = path.strip_prefix(root)?;
        ensure(relative.components().count() <= 24 && *budget > 0, "Too many entries or levels")?;
        *budget -= 1;
        if meta.is_dir() {
            collect(root, &path, kind, names, budget)?;
        } else {
            let name = relative.to_str().ok_or("Non-UTF8 path")?.replace(std::path::MAIN_SEPARATOR, "/");
            check_file(&name, kind)?;
            ensure(names.len() < MAX_FILES, "Too many files")?;
            names.push(name);
        }
    }
    Ok(())
}
fn derive(password: &[u8], header: &[u8]) -> Result<(aead::LessSafeKey, aead::Nonce)> {
    let mut key = Zeroizing::new([0u8; 32]);
    let rounds = NonZeroU32::new(600_000).ok_or("Invalid work factor")?;
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, rounds, &header[9..25], password, &mut *key);
    let cipher = aead::UnboundKey::new(&aead::AES_256_GCM, key.as_ref()).map_err(|_| "Cipher initialization failed")?;
    let nonce = aead::Nonce::try_assume_unique_for_key(&header[25..]).map_err(|_| "Invalid header")?;
    Ok((aead::LessSafeKey::new(cipher), nonce))
}
pub(super) fn pack(root: &Path, out: &Path, kind: Kind, password: &[u8]) -> Result<Value> {
    ensure(plain(root)?.is_dir(), "Select an input folder")?;
    let lock = root.join("memory/writer.lock");
    let _guard = if kind == Kind::Memory && lock.try_exists()? {
        ensure(plain(&lock)?.is_file(), "Invalid team lock")?;
        let file = File::options().read(true).write(true).open(lock)?;
        file.try_lock().map_err(|_| "Pause the running team first")?;
        Some(file)
    } else {
        ensure(kind == Kind::Assets || root.join("craft-evidence.json").is_file(), "Select the .craft-team folder or an evidence export")?;
        None
    };
    let mut names = Vec::new();
    let mut budget = MAX_FILES * 2;
    collect(root, root, kind, &mut names, &mut budget)?;
    ensure(!names.is_empty(), "No files selected")?;
    names.sort();
    let mut header = [0u8; HEADER];
    header[..8].copy_from_slice(MAGIC);
    header[8] = kind as u8;
    SystemRandom::new().fill(&mut header[9..]).map_err(|_| "OS randomness unavailable")?;
    let mut body = Zeroizing::new(Vec::new());
    let mut unique = BTreeSet::new();
    for name in &names {
        ensure(unique.insert(name.to_lowercase()), "Duplicate file name")?;
        let path = root.join(name);
        let meta = plain(&path)?;
        ensure(meta.is_file() && meta.len() <= LIMIT as u64, "Invalid file or file too large")?;
        let n = meta.len() as usize;
        ensure(body.len() + 6 + name.len() + n <= LIMIT, "Package exceeds 128 MiB")?;
        body.extend_from_slice(&(name.len() as u16).to_le_bytes());
        body.extend_from_slice(&(n as u32).to_le_bytes());
        body.extend_from_slice(name.as_bytes());
        let base = body.len();
        if name == "memory/writer.lock" && kind == Kind::Memory {
            ensure(n == 0, "Invalid team lock length")?;
        } else {
            File::open(path)?.take(n as u64 + 1).read_to_end(&mut body)?;
        }
        ensure(body.len() == base + n, "Source length changed while exporting")?;
    }
    let (key, nonce) = derive(password, &header)?;
    key.seal_in_place_append_tag(nonce, aead::Aad::from(header), &mut *body).map_err(|_| "Sealing failed")?;
    let mut temp = tempfile::NamedTempFile::new_in(out.parent().ok_or("Missing parent")?)?;
    temp.write_all(&header)?;
    temp.write_all(&body)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(out)?;
    Ok(json!({"encrypted":true,"files":names.len(),"bytes":HEADER+body.len()}))
}

fn entries(mut data: &[u8], kind: Kind) -> Result<Vec<(&str, &[u8])>> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    while !data.is_empty() {
        ensure(data.len() >= 6 && result.len() < MAX_FILES, "Invalid entry count or framing")?;
        let n = u16::from_le_bytes(data[..2].try_into()?) as usize;
        let size = u32::from_le_bytes(data[2..6].try_into()?) as usize;
        data = &data[6..];
        ensure(n <= data.len() && size <= data.len() - n, "Truncated package")?;
        let name = std::str::from_utf8(&data[..n])?;
        check_file(name, kind)?;
        ensure(seen.insert(name.to_lowercase()), "Duplicate file name")?;
        result.push((name, &data[n..n + size]));
        data = &data[n + size..];
    }
    ensure(!result.is_empty(), "Empty package")?;
    Ok(result)
}
fn unpack(input: &Path, out: &Path, kind: Kind, password: &[u8]) -> Result<Value> {
    let meta = plain(input)?;
    let cap = (LIMIT + HEADER + 16) as u64;
    ensure(meta.is_file() && meta.len() <= cap, "Invalid package size")?;
    let mut data = Zeroizing::new(Vec::new());
    File::open(input)?.take(cap + 1).read_to_end(&mut data)?;
    ensure(data.len() as u64 <= cap && data.len() > HEADER + 16 && data.starts_with(MAGIC) && data[8] == kind as u8, "Invalid package or category")?;
    let (header, body) = data.split_at_mut(HEADER);
    let (key, nonce) = derive(password, header)?;
    let opened = key.open_in_place(nonce, aead::Aad::from(&*header), body).map_err(|_| "Authentication failed. Check the password and the package.")?;
    let files = entries(opened, kind)?;
    // No path is created before the entire payload has been authenticated and checked.
    fs::create_dir(out)?;
    // Team validation needs both directories even before the first turn or reference.
    if kind == Kind::Memory && files.iter().any(|(name, _)| *name == "memory/writer.lock") {
        for dir in ["reference", "turns"] {
            fs::create_dir(out.join(dir))?;
        }
    }
    for (name, bytes) in &files {
        let path = out.join(name);
        fs::create_dir_all(path.parent().ok_or("Invalid entry")?)?;
        File::create_new(path)?.write_all(bytes)?;
    }
    Ok(json!({"authenticated":true,"files":files.len(),"bytes":meta.len()}))
}
pub(super) fn validate_paths(input: &Path, out: &Path, open: bool) -> Result<()> {
    for p in [input, out] {
        ensure(
            p.is_absolute() && !p.to_string_lossy().starts_with(r"\\") && !p.components().any(|c| matches!(c, std::path::Component::ParentDir)),
            "Use absolute local paths",
        )?;
    }
    ensure(!out.try_exists()?, "Output must be new")?;
    let parent = out.parent().ok_or("Output parent required")?;
    ensure(
        plain(parent)?.is_dir() && (open || !input.try_exists()? || !parent.canonicalize()?.starts_with(input.canonicalize()?)),
        "Output must be outside the source folder",
    )?;
    Ok(())
}
pub(super) fn passphrase() -> Result<Zeroizing<Vec<u8>>> {
    let stdin = io::stdin();
    ensure(!stdin.is_terminal(), "Pipe a passphrase over private stdin. Do not use a command line argument.")?;
    let mut password = Zeroizing::new(Vec::new());
    stdin.lock().take(1027).read_to_end(&mut password)?;
    if password.ends_with(b"\n") {
        password.pop();
        if password.ends_with(b"\r") {
            password.pop();
        }
    }
    ensure(
        (16..=1024).contains(&password.len()) && !password.contains(&b'\n') && password.iter().any(|v| !v.is_ascii_whitespace()),
        "Use a single passphrase of 16 to 1024 bytes",
    )?;
    Ok(password)
}

pub(super) fn run(input: &Path, out: &Path, kind: Kind, open: bool) -> Result<Value> {
    validate_paths(input, out, open)?;
    let password = passphrase()?;
    if open { unpack(input, out, kind, &password) } else { pack(input, out, kind, &password) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_entries_before_extraction() {
        for name in ["../x.png", "\\path.png", "data/.env.json", "C:/foo.png", "a:b.png", "con.png", "../assets/ok.glb", "a.exe", "assets//a.png"] {
            assert!(check_file(name, Kind::Assets).is_err());
        }
        assert!(entries(&[255, 255, 1, 0, 0, 0], Kind::Assets).is_err());
        assert!(check_file("a/log.txt", Kind::Assets).is_err());
        assert!(check_file("a/map.glb", Kind::Memory).is_err());
        assert!(check_file("review.cjs", Kind::Memory).is_err());
        assert!(check_file("turns/other/review.cjs", Kind::Memory).is_err());
        assert!(check_file("turns/0123456789abcdef01234567/review.cjs", Kind::Memory).is_ok());
        assert!(check_file("turns/0123456789abcdef01234567/review.cjs", Kind::Assets).is_err());
    }
    #[test]
    fn restore_keeps_required_empty_team_folders() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let team = tmp.path().join("team");
        for dir in ["memory", "reference", "turns"] {
            fs::create_dir_all(team.join(dir))?;
        }
        File::create_new(team.join("memory/writer.lock"))?;
        let package = tmp.path().join("archive");
        let restored = tmp.path().join("restored");
        let mut password = Zeroizing::new([0u8; 32]);
        SystemRandom::new().fill(&mut *password).map_err(|_| "Random unavailable")?;
        pack(&team, &package, Kind::Memory, password.as_ref())?;
        unpack(&package, &restored, Kind::Memory, password.as_ref())?;
        assert!(restored.join("reference").is_dir() && restored.join("turns").is_dir());
        assert!(restored.join("memory/writer.lock").is_file());
        Ok(())
    }
    #[test]
    fn authenticated_restore_never_overwrites_a_folder() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let src = tmp.path().join("stage");
        let file = tmp.path().join("export");
        let dest = tmp.path().join("restore");
        let mut password = Zeroizing::new([0u8; 32]);
        SystemRandom::new().fill(&mut *password).map_err(|_| "Random unavailable")?;
        fs::create_dir(&src)?;
        fs::write(src.join("a.bin"), [0, 255, 5])?;
        pack(&src, &file, Kind::Assets, password.as_ref())?;
        assert!(unpack(&file, &dest, Kind::Memory, password.as_ref()).is_err());
        let mut data = fs::read(&file)?;
        data[HEADER] ^= 1;
        let damaged = tmp.path().join("damaged");
        fs::write(&damaged, data)?;
        assert!(unpack(&damaged, &dest, Kind::Assets, password.as_ref()).is_err());
        assert!(!dest.exists());
        unpack(&file, &dest, Kind::Assets, password.as_ref())?;
        assert_eq!(fs::read(dest.join("a.bin"))?, [0, 255, 5]);
        assert!(unpack(&file, &dest, Kind::Assets, password.as_ref()).is_err());
        Ok(())
    }
}
