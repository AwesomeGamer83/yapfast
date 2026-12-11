//! ClipUpload, as Gravecord ports Equicord's (`clipUpload.desktop`,
//! GPL-3.0-or-later): a local MP4 goes out as a Discord clip, the upload
//! and the message carrying the clip's fields. Discord wants its metadata
//! box last in the file; Gravecord rewrites the user's file to add it, and
//! here it's added to the bytes sent instead, so the file stays as it was.

use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use serde_json::{Map, Value, json};

/// The ClipUpload plugin's switch.
pub static AS_CLIPS: AtomicBool = AtomicBool::new(false);

/// The title every clip goes up with, empty for the file's name.
static TITLE: RwLock<String> = RwLock::new(String::new());

/// Sets the title clips go up with (ClipUpload's option).
pub fn set_title(title: &str) {
    let mut kept = TITLE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *kept != title {
        title.clone_into(&mut kept);
    }
}

/// The largest clip, as Equicord's `MAX_CLIP_SIZE`: 500 MB.
pub const MOST_CLIP: u64 = 500 * 1024 * 1024;

/// The metadata box's type and user type, as Discord's client writes it.
const FOOTER: [u8; 20] = [
    b'u', b'u', b'i', b'd', 0xA1, 0xC8, 0x52, 0x99, 0x33, 0x46, 0x4D, 0xB8, 0x88, 0xF0, 0x83, 0xF5,
    0x7A, 0x75, 0xA5, 0xEF,
];

/// Whether a file of this name and size goes out as a clip.
pub fn sends_as_clip(name: &str, size: u64) -> bool {
    let lower = name.to_ascii_lowercase();
    AS_CLIPS.load(Ordering::Relaxed)
        && (lower.ends_with(".mp4") || lower.ends_with(".m4v"))
        && (1..=MOST_CLIP).contains(&size)
}

/// The metadata box Discord's client writes for a clip with nothing to say
/// (`updateClipMetadata(path, "{}")`).
pub fn metadata_box() -> Vec<u8> {
    let payload = b"{}";
    let mut out = Vec::with_capacity(4 + FOOTER.len() + payload.len());
    out.extend_from_slice(&((4 + FOOTER.len() + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(&FOOTER);
    out.extend_from_slice(payload);
    out
}

/// Whether the MP4 at `path`, `size` bytes, has a clip metadata box
/// already, as one Discord's client recorded does: its top-level boxes'
/// headers are read, nothing else.
pub fn has_metadata(path: &Path, size: u64) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut at = 0u64;
    while at + 8 <= size {
        file.seek(SeekFrom::Start(at))?;
        let mut header = [0u8; 24];
        let read = file.read(&mut header)?;
        if read < 8 {
            break;
        }
        let mut length = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        if length == 1 {
            let mut large = [0u8; 8];
            file.seek(SeekFrom::Start(at + 8))?;
            file.read_exact(&mut large)?;
            length = u64::from_be_bytes(large);
        } else if length == 0 {
            length = size - at;
        }
        if length < 8 {
            break;
        }
        if read >= 24 && header[4..24] == FOOTER {
            return Ok(true);
        }
        at += length;
    }
    Ok(false)
}

/// The clip's fields, as the reservation and the message both carry them:
/// its title, the file's name without its extension, and when it was made.
pub fn fields(name: &str, created_ms: i64) -> Map<String, Value> {
    let set = TITLE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let title = match name.rfind('.') {
        _ if !set.trim().is_empty() => set.trim(),
        Some(at) if at > 0 => &name[..at],
        _ => name,
    };
    let created = chrono::DateTime::from_timestamp_millis(created_ms)
        .map(|time| time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_default();
    let mut fields = Map::new();
    fields.insert("is_clip".into(), json!(true));
    fields.insert("is_spoiler".into(), json!(false));
    fields.insert("is_remix".into(), json!(false));
    fields.insert("is_thumbnail".into(), json!(false));
    fields.insert("title".into(), json!(title));
    fields.insert("clip_created_at".into(), json!(created));
    fields.insert("clip_participant_ids".into(), json!([]));
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_and_fields_are_discords() {
        let made = metadata_box();
        assert_eq!(made.len(), 26);
        assert_eq!(&made[..4], &26u32.to_be_bytes());
        assert_eq!(&made[4..8], b"uuid");
        let fields = fields("Ace round.mp4", 0);
        assert_eq!(fields["title"], "Ace round");
        assert_eq!(fields["clip_created_at"], "1970-01-01T00:00:00.000Z");
        assert_eq!(fields["is_clip"], true);
    }

    #[test]
    fn a_recorded_clips_box_is_found() {
        let folder = std::env::temp_dir().join(format!("yapfast-clip-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.mp4");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&16u32.to_be_bytes());
        bytes.extend_from_slice(b"ftypisom\0\0\0\0");
        std::fs::write(&path, &bytes).unwrap();
        assert!(!has_metadata(&path, bytes.len() as u64).unwrap());
        bytes.extend_from_slice(&metadata_box());
        std::fs::write(&path, &bytes).unwrap();
        assert!(has_metadata(&path, bytes.len() as u64).unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
        AS_CLIPS.store(true, Ordering::Relaxed);
        assert!(sends_as_clip("a.MP4", 10) && !sends_as_clip("a.mkv", 10) && !sends_as_clip("a.mp4", 0));
        AS_CLIPS.store(false, Ordering::Relaxed);
    }
}
