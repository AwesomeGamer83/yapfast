//! ZipPreview, as Gravecord ports Equicord's (`zipPreview`, GPL-3.0-or-later):
//! what a `.zip` attachment holds. Leaner than theirs, which downloads the
//! whole archive and inflates every file: only the archive's central
//! directory is read, from its end, by HTTP ranges, so a listing costs a
//! request or two of a few kilobytes and nothing is unpacked.

/// How much of the end is asked for first: the end record and its comment
/// (at most 64 KiB), and most directories.
pub const TAIL: u64 = 66 * 1024;
/// The most directory read.
pub const MOST_DIRECTORY: u64 = 4 * 1024 * 1024;
/// The most entries listed, as Equicord's.
pub const MOST_ENTRIES: usize = 1000;

/// A file or folder in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// Its path inside the archive, with `/` between folders.
    pub path: String,
    /// Its size unpacked, in bytes.
    pub size: u64,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// Where the central directory is and how long it is, from the archive's
/// last bytes, `tail`, which start at `tail_at` in the file.
pub fn directory(tail: &[u8], tail_at: u64) -> Option<(u64, u64)> {
    // The end record: its signature, the last one in the tail.
    let end = tail.windows(4).rposition(|four| four == b"PK\x05\x06")?;
    let (mut size, mut offset) = (u32_at(tail, end + 12)?, u32_at(tail, end + 16)?);
    if size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF {
        // ZIP64: the locator just before the end record names the record.
        let locator = end.checked_sub(20)?;
        if tail.get(locator..locator + 4)? != b"PK\x06\x07" {
            return None;
        }
        let record = usize::try_from(u64_at(tail, locator + 8)?.checked_sub(tail_at)?).ok()?;
        if tail.get(record..record + 4)? != b"PK\x06\x06" {
            return None;
        }
        size = u64_at(tail, record + 40)?;
        offset = u64_at(tail, record + 48)?;
    }
    Some((offset, size))
}

/// The entries a central directory lists, sorted by path, folders' own
/// entries left out, at most [`MOST_ENTRIES`].
pub fn entries(directory: &[u8]) -> Vec<ZipEntry> {
    let mut found = Vec::new();
    let mut at = 0;
    while found.len() < MOST_ENTRIES && directory.get(at..at + 4) == Some(b"PK\x01\x02") {
        let (Some(mut size), Some(name), Some(extra), Some(comment)) = (
            u32_at(directory, at + 24),
            u16_at(directory, at + 28),
            u16_at(directory, at + 30),
            u16_at(directory, at + 32),
        ) else {
            break;
        };
        let (name, extra, comment) = (name as usize, extra as usize, comment as usize);
        let Some(path) = directory.get(at + 46..at + 46 + name) else {
            break;
        };
        if size == 0xFFFF_FFFF {
            // ZIP64's extra field (id 1) carries the real size first.
            let fields = directory.get(at + 46 + name..at + 46 + name + extra).unwrap_or_default();
            let mut field = 0;
            while let (Some(id), Some(length)) = (u16_at(fields, field), u16_at(fields, field + 2)) {
                if id == 1 {
                    size = u64_at(fields, field + 4).unwrap_or(size);
                    break;
                }
                field += 4 + length as usize;
            }
        }
        let path = String::from_utf8_lossy(path).replace('\\', "/");
        if !path.ends_with('/') {
            found.push(ZipEntry { path, size });
        }
        at += 46 + name + extra + comment;
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// A size as the listing shows it: "512 B", "1.5 KB", "3.2 MB".
pub fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stored archive of `files`, as any zip tool writes one.
    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let offset = out.len() as u32;
            let local = |out: &mut Vec<u8>, signature: &[u8]| {
                out.extend_from_slice(signature);
            };
            local(&mut out, b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn the_listing_comes_from_the_directory_at_the_end() {
        let zip = archive(&[("b.txt", b"hello"), ("docs/", b""), ("a/c.png", &[0; 2000])]);
        // Only the last part, as a range asks for it.
        let tail_at = zip.len() as u64 - 60;
        let tail = &zip[tail_at as usize..];
        let (offset, size) = directory(tail, tail_at).expect("the end record");
        let listed = entries(&zip[offset as usize..(offset + size) as usize]);
        assert_eq!(
            listed,
            [
                ZipEntry { path: "a/c.png".into(), size: 2000 },
                ZipEntry { path: "b.txt".into(), size: 5 },
            ],
            "sorted, folders' own entries left out"
        );
    }

    #[test]
    fn anything_else_lists_nothing() {
        assert_eq!(directory(b"not a zip", 0), None);
        assert!(entries(b"PK\x01\x02short").is_empty());
        assert_eq!(size_words(512), "512 B");
        assert_eq!(size_words(1536), "1.5 KB");
        assert_eq!(size_words(3 * 1024 * 1024 + 200_000), "3.2 MB");
    }
}
