//! The sound of media Yapfast plays (voice messages, and videos in their
//! worker) handed to a Go Live sharing every application's sound. That
//! stream's capture leaves out Yapfast's whole process tree, so a call is never
//! echoed back to it, and with it what Yapfast plays that viewers should
//! hear; this brings that back, and the call's voices stay out.
//!
//! One memory-mapped file holds a ring for each process that plays media: the
//! UI's voice messages and the video worker. Each has one writer, which writes
//! what it just gave the speakers and moves its count on; the sharing worker
//! reads what's new each time it mixes a frame. Writers do nothing but check
//! one flag while no stream listens, and nothing waits on anything: a reader
//! that falls a ring's length behind skips ahead.
//!
//! The UI creates the file on starting its first worker and gives each worker
//! its path in [`VARIABLE`]. It goes with the UI: on Windows it is a temporary
//! file deleted once the last process closes it, and on Linux its name is
//! removed at once and workers open it through the UI's descriptor.

use std::{
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result, ensure};
use memmap2::MmapMut;

/// The variable a worker finds the file's path in.
pub(crate) const VARIABLE: &str = "YAPFAST_MEDIA_RING";

const MAGIC: u32 = u32::from_le_bytes(*b"TKM1");
const HEADER: usize = 64;
/// Samples each ring holds: half a second of stereo at [`crate::audio_io::RATE`],
/// many times what a mixer takes between two looks.
const CAPACITY: usize = crate::audio_io::RATE as usize;

/// Which process's media a ring carries.
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    /// Voice messages, played by the UI.
    Ui = 0,
    /// Videos and sound files, played by their worker.
    Video = 1,
}

const SLOTS: usize = 2;

#[repr(C)]
struct Header {
    magic: u32,
    /// Whether a stream mixes the media in now.
    listening: AtomicU32,
    /// How many samples each ring's writer has written in all.
    written: [AtomicU64; SLOTS],
}

const _: () = assert!(size_of::<Header>() <= HEADER);
const SIZE: usize = HEADER + SLOTS * CAPACITY * size_of::<i16>();

struct Mapping(MmapMut);

impl Mapping {
    fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .context("could not open the media sound file")?;
        // SAFETY: only Yapfast's own processes open the file; each ring has one
        // writer, and its count is published after its samples.
        let map = unsafe { MmapMut::map_mut(&file) }.context("could not map the media sound")?;
        ensure!(map.len() >= SIZE, "the media sound file is too short");
        let mapping = Self(map);
        ensure!(mapping.header().magic == MAGIC, "not a media sound file");
        Ok(mapping)
    }

    fn header(&self) -> &Header {
        // SAFETY: the map is at least HEADER bytes, page aligned, and Header is
        // plain integers.
        unsafe { &*self.0.as_ptr().cast::<Header>() }
    }

    fn ring(&self, slot: usize) -> *mut i16 {
        // SAFETY: Mapping::open checked the file holds every ring; HEADER keeps
        // them aligned.
        unsafe {
            self.0
                .as_ptr()
                .cast_mut()
                .add(HEADER)
                .cast::<i16>()
                .add(slot * CAPACITY)
        }
    }
}

/// What keeps the file alive in the UI, and the path workers open.
struct Created {
    path: PathBuf,
    _file: File,
}

static CREATED: OnceLock<Option<Created>> = OnceLock::new();

/// The path to give a worker, creating the file the first time; none when it
/// can't be made, and media then stays out of streams.
pub(crate) fn path() -> Option<&'static Path> {
    CREATED
        .get_or_init(|| {
            create()
                .inspect_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "streams won't carry the sound of media Yapfast plays"
                    );
                })
                .ok()
        })
        .as_ref()
        .map(|created| created.path.as_path())
}

fn create() -> Result<Created> {
    let directory = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|directory| directory.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let (file, path) = create_file(directory).context("could not create the media sound file")?;
    file.set_len(SIZE as u64)
        .context("could not size the media sound file")?;
    // SAFETY: the file was just created and no one else has it yet.
    let mut map = unsafe { MmapMut::map_mut(&file) }.context("could not map the media sound")?;
    map[..4].copy_from_slice(&MAGIC.to_ne_bytes());
    map.flush().ok();
    Ok(Created { path, _file: file })
}

#[cfg(windows)]
fn create_file(directory: PathBuf) -> std::io::Result<(File, PathBuf)> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let path = directory.join(format!("yapfast-media-{}", std::process::id()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .attributes(FILE_ATTRIBUTE_TEMPORARY)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(&path)?;
    Ok((file, path))
}

#[cfg(not(windows))]
fn create_file(directory: PathBuf) -> std::io::Result<(File, PathBuf)> {
    use std::os::fd::AsRawFd;

    let file = tempfile::tempfile_in(directory)?;
    let path = PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        file.as_raw_fd()
    ));
    Ok((file, path))
}

/// This process's view of the file: the UI's own, or the one its worker was
/// given.
fn mapping() -> Option<&'static Mapping> {
    static MAPPING: OnceLock<Option<Mapping>> = OnceLock::new();
    MAPPING
        .get_or_init(|| {
            let path = match std::env::var_os(VARIABLE) {
                Some(given) => PathBuf::from(given),
                None => path()?.to_owned(),
            };
            Mapping::open(&path)
                .inspect_err(|error| {
                    tracing::warn!(error = format!("{error:#}"), "no media sound for streams");
                })
                .ok()
        })
        .as_ref()
}

/// Hands stereo samples at [`crate::audio_io::RATE`] that `slot`'s process
/// just gave the speakers to a listening stream. Silence is left out, so a
/// paused video keeps no stream sending.
pub(crate) fn send(slot: Slot, samples: &[i16]) {
    let Some(mapping) = mapping() else {
        return;
    };
    let header = mapping.header();
    if header.listening.load(Ordering::Relaxed) == 0 || samples.iter().all(|&s| s == 0) {
        return;
    }
    let slot = slot as usize;
    let ring = mapping.ring(slot);
    let written = header.written[slot].load(Ordering::Relaxed);
    // Only the newest ring's length of a long write could ever be read.
    let samples = &samples[samples.len().saturating_sub(CAPACITY)..];
    for (at, &sample) in (written..).zip(samples) {
        // SAFETY: the index is inside the ring; its one writer is this process.
        unsafe { ring.add((at % CAPACITY as u64) as usize).write_volatile(sample) };
    }
    header.written[slot].store(written + samples.len() as u64, Ordering::Release);
}

/// As [`send`], for float samples at full scale one.
pub(crate) fn send_float(slot: Slot, samples: &[f32]) {
    let Some(mapping) = mapping() else {
        return;
    };
    if mapping.header().listening.load(Ordering::Relaxed) == 0 {
        return;
    }
    let mut chunk = [0i16; 960];
    for part in samples.chunks(chunk.len()) {
        for (out, &sample) in chunk.iter_mut().zip(part) {
            *out = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
        }
        send(slot, &chunk[..part.len()]);
    }
}

/// The sharing worker's side: media sound is handed to it while it lives.
pub(crate) struct Listener {
    mapping: &'static Mapping,
    read: [u64; SLOTS],
}

impl Listener {
    /// Starts listening, when this worker was given the file.
    pub(crate) fn start() -> Option<Self> {
        let mapping = mapping()?;
        let header = mapping.header();
        let read = std::array::from_fn(|slot| header.written[slot].load(Ordering::Acquire));
        header.listening.store(1, Ordering::Relaxed);
        Some(Self { mapping, read })
    }

    /// Hands each ring's new samples, as floats, to `take` with the ring's
    /// number.
    pub(crate) fn take(&mut self, mut take: impl FnMut(usize, &mut dyn Iterator<Item = f32>)) {
        let header = self.mapping.header();
        for slot in 0..SLOTS {
            let written = header.written[slot].load(Ordering::Acquire);
            // Fell behind by more than the ring holds: the oldest is gone.
            let from = self.read[slot].max(written.saturating_sub(CAPACITY as u64));
            if from >= written {
                self.read[slot] = written;
                continue;
            }
            let ring = self.mapping.ring(slot);
            take(
                slot,
                &mut (from..written).map(|at| {
                    // SAFETY: the index is inside the ring.
                    let sample = unsafe { ring.add((at % CAPACITY as u64) as usize).read_volatile() };
                    f32::from(sample) / 32_768.0
                }),
            );
            self.read[slot] = written;
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.mapping.header().listening.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_hears_media_only_while_it_listens() {
        assert!(path().is_some());
        send(Slot::Ui, &[100; 8]);
        let mut listener = Listener::start().unwrap();
        let mut heard = Vec::new();
        listener.take(|_, samples| heard.extend(samples));
        assert!(heard.is_empty(), "what played before it listened is gone");
        send(Slot::Ui, &[0; 8]);
        send(Slot::Video, &[16_384; 4]);
        send_float(Slot::Ui, &[0.25; 6]);
        let mut by_slot = [Vec::new(), Vec::new()];
        listener.take(|slot, samples| by_slot[slot].extend(samples));
        assert_eq!(by_slot[0].len(), 6, "silence is left out");
        assert!((by_slot[0][0] - 0.25).abs() < 0.001);
        assert_eq!(by_slot[1], vec![0.5; 4]);
        // A writer a ring ahead of the reader loses only the oldest.
        send(Slot::Ui, &vec![1; CAPACITY + 10]);
        let mut count = 0;
        listener.take(|_, samples| count += samples.count());
        assert_eq!(count, CAPACITY);
        drop(listener);
        send(Slot::Ui, &[100; 8]);
        let mut listener = Listener::start().unwrap();
        let mut count = 0;
        listener.take(|_, samples| count += samples.count());
        assert_eq!(count, 0, "nothing is written while no stream listens");
    }
}
