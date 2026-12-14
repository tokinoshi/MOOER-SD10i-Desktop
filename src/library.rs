// The tones kept on the computer, in tones.json: in the repository's root while developing, next to the program
// otherwise (in the user's app data folder when that folder cannot be written to). A tone can also be saved to and
// opened from a file of its own.
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::protocol::codec::{read_tone, tone_json, Tone};

const FILE: &str = "tones.json";

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTone {
    pub id: String,
    pub tone: Tone,
}

fn path() -> PathBuf {
    if cfg!(debug_assertions) {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let folder = match beside {
        Some(folder) if writable(&folder) => folder,
        _ => std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), |data| PathBuf::from(data).join("io.github.tokinoshi.sd10icontrol")),
    };
    folder.join(FILE)
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(".SD10iControl-write-test");
    let ok = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// The saved tones; none when there is no list or it cannot be read.
pub fn load() -> Vec<SavedTone> {
    let Some(raw) = fs::read_to_string(path()).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) else {
        return Vec::new();
    };
    let tones = raw.get("tones").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    tones
        .iter()
        .filter_map(|entry| Some(SavedTone { id: entry.get("id")?.as_str()?.to_string(), tone: read_tone(entry.get("tone")?)? }))
        .collect()
}

fn text(tones: &[SavedTone]) -> String {
    let list: Vec<Value> = tones.iter().map(|saved| json!({ "id": saved.id, "tone": tone_json(&saved.tone) })).collect();
    pretty(&json!({ "version": 1, "tones": list }))
}

pub fn save(tones: &[SavedTone]) -> io::Result<()> {
    let file = path();
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    // Written beside it first, so a crash never leaves half a file.
    let temporary = file.with_extension("json.tmp");
    fs::write(&temporary, text(tones))?;
    fs::rename(&temporary, file)
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// A new id: the time in base 36, and four random digits.
pub fn new_id() -> String {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64);
    let random = RandomState::new().hash_one(millis);
    format!("{}-{}", base36(millis, 0), base36(random % 36u64.pow(4), 4))
}

fn base36(mut number: u64, width: usize) -> String {
    let mut digits = Vec::new();
    while number > 0 || digits.is_empty() {
        digits.push(char::from_digit((number % 36) as u32, 36).unwrap_or('0'));
        number /= 36;
    }
    while digits.len() < width {
        digits.push('0');
    }
    digits.iter().rev().collect()
}

/// Asks where to save a tone as a file, and saves it there.
pub async fn export(tone: Tone) -> io::Result<()> {
    let cleaned: String = tone.name.chars().map(|char| if r#"\/:*?"<>|"#.contains(char) { '_' } else { char }).collect();
    let name = if cleaned.is_empty() { "tone".to_string() } else { cleaned };
    let Some(file) = rfd::AsyncFileDialog::new().set_file_name(format!("{name}.sd10i.json")).add_filter("音色", &["json"]).save_file().await else {
        return Ok(());
    };
    let mut value = json!({ "sd10iTone": 1 });
    if let (Some(out), Value::Object(fields)) = (value.as_object_mut(), tone_json(&tone)) {
        out.extend(fields);
    }
    fs::write(file.path(), pretty(&value))
}

/// Asks for a file and reads a tone from it: None when nothing is picked or the file is not a tone.
pub async fn import() -> Option<Tone> {
    let file = rfd::AsyncFileDialog::new().add_filter("音色", &["json"]).pick_file().await?;
    let text = fs::read_to_string(file.path()).ok()?;
    read_tone(&serde_json::from_str(&text).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_list_back_as_it_was_read() {
        let Ok(saved) = fs::read_to_string(path()) else { return };
        assert_eq!(text(&load()), saved);
    }

    #[test]
    fn makes_ids_like_the_old_ones() {
        let id = new_id();
        let (time, random) = id.split_once('-').unwrap();
        assert!(time.len() >= 8 && random.len() == 4);
        assert!(id.chars().all(|char| char == '-' || char.is_ascii_digit() || char.is_ascii_lowercase()));
        assert_eq!(base36(35, 0), "z");
        assert_eq!(base36(36, 4), "0010");
    }
}
