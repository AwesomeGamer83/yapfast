//! Recording Discord voice messages directly from the chosen microphone into
//! an RFC 7845 Ogg Opus stream. The microphone opens raw, without the
//! system's effects, and nothing processes it on the way: no noise
//! suppression, echo cancelling or gain, which calls keep. Frames are
//! Opus-encoded as they arrive so RAM stays proportional to the compressed
//! bitrate (~12 KB/s at 96 kbps) rather than raw PCM.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use tokio::sync::mpsc::UnboundedSender;
use yapfast_discord::{
    ogg_opus::{OggOpusWriter, downsample_waveform},
    opus::{Application, Encoder},
};

use crate::{
    audio_io::{Input, RATE},
    chat::Event,
};

/// 20 ms frame at 48 kHz, in samples per channel.
const FRAME_SAMPLES: usize = 960;
/// Bitrate for voice messages (96 kbps mono Opus), unless the raw
/// microphone is on.
const BITRATE: i32 = 96_000;
/// Maximum recording length: 5 minutes (~3.6 MB compressed).
const MAX_DURATION_MS: u64 = 5 * 60 * 1000;
/// How often the recording thread sends elapsed time and waveform bars.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// Number of recent live bars sent to the composer while recording.
const LIVE_BARS: usize = 32;
/// Discord's maximum waveform points.
const WAVEFORM_POINTS: usize = 256;

/// Finished voice message ready to upload to Discord.
pub struct RecordedVoice {
    pub ogg: Vec<u8>,
    pub duration_secs: f32,
    pub waveform: Vec<u8>,
}

/// Active microphone recording session.
struct Session {
    room: String,
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    handle: JoinHandle<Result<Option<RecordedVoice>>>,
}

static ACTIVE: Mutex<Option<Session>> = Mutex::new(None);

/// A recording stopped before it's sent, kept to play back, then send or
/// throw away. Its Ogg Opus is shared with the player while it plays.
struct Draft {
    room: String,
    ogg: Arc<Vec<u8>>,
    duration_secs: f32,
    waveform: Vec<u8>,
}

static DRAFT: Mutex<Option<Draft>> = Mutex::new(None);

fn draft_slot() -> std::sync::MutexGuard<'static, Option<Draft>> {
    DRAFT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts recording from `device` (or the default microphone) for `room`.
/// Any previous recording is cancelled first.
pub fn start(room: String, device: Option<String>, events: UnboundedSender<Event>) -> Result<()> {
    cancel();
    let stop = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let cancel_flag = cancelled.clone();
    let room_for_thread = room.clone();

    let handle = std::thread::Builder::new()
        .name("yapfast-voice-record".into())
        .spawn(move || {
            let recorded = record_loop(
                room_for_thread,
                device,
                stop_flag,
                cancel_flag,
                events.clone(),
            );
            // A microphone that doesn't open or stops reading ends the
            // recording on screen at once, rather than at Send.
            if let Err(error) = &recorded {
                tracing::warn!(error = format!("{error:#}"), "voice recording failed");
                let _ = events.send(Event::VoiceRecordingEnded(Err(format!(
                    "Could not record: {error}"
                ))));
            }
            recorded
        })
        .context("could not start the voice recording thread")?;

    let mut guard = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(Session {
        room,
        stop,
        cancelled,
        handle,
    });
    Ok(())
}

/// Cancels any active recording, or the one stopped, and frees its
/// resources.
pub fn cancel() {
    draft_slot().take();
    let session = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(session) = session {
        session.cancelled.store(true, Ordering::Relaxed);
        session.stop.store(true, Ordering::Relaxed);
        let _ = session.handle.join();
    }
}

/// Stops the active recording for `room` and keeps it to play back, then
/// send or throw away: its length in milliseconds and its waveform's
/// bars. None when there was none to stop, as when it was sent first.
pub fn stop(room: &str) -> Result<Option<(u64, Vec<u8>)>> {
    if ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_none()
    {
        return Ok(None);
    }
    let recorded = finish(room)?;
    let length = (recorded.duration_secs * 1000.0).round() as u64;
    let bars = downsample_waveform(&recorded.waveform, LIVE_BARS);
    *draft_slot() = Some(Draft {
        room: room.to_owned(),
        ogg: Arc::new(recorded.ogg),
        duration_secs: recorded.duration_secs,
        waveform: recorded.waveform,
    });
    Ok(Some((length, bars)))
}

/// The stopped recording's Ogg Opus for `room`, shared, to play back.
pub fn draft(room: &str) -> Option<Arc<Vec<u8>>> {
    draft_slot()
        .as_ref()
        .filter(|draft| draft.room == room)
        .map(|draft| draft.ogg.clone())
}

/// Stops the active recording for `room`, or takes the one stopped, and
/// returns the finalized Ogg Opus recording, duration, and waveform.
pub fn finish(room: &str) -> Result<RecordedVoice> {
    let session = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    let Some(session) = session else {
        let Some(draft) = draft_slot().take_if(|draft| draft.room == room) else {
            bail!("No voice recording is active.");
        };
        // Its player let go of it once stopped; copied only if it hasn't yet.
        let ogg = Arc::try_unwrap(draft.ogg).unwrap_or_else(|shared| shared.as_ref().clone());
        return Ok(RecordedVoice {
            ogg,
            duration_secs: draft.duration_secs,
            waveform: draft.waveform,
        });
    };
    if session.room != room {
        session.cancelled.store(true, Ordering::Relaxed);
        session.stop.store(true, Ordering::Relaxed);
        let _ = session.handle.join();
        bail!("Voice recording belonged to another channel.");
    }
    session.stop.store(true, Ordering::Relaxed);
    match session.handle.join() {
        Ok(Ok(Some(recorded))) => Ok(recorded),
        Ok(Ok(None)) => bail!("Voice recording was empty."),
        Ok(Err(error)) => Err(error),
        Err(_) => bail!("Voice recording thread panicked."),
    }
}

/// How a voice message is encoded: mono at 96 kbps, or with the raw
/// microphone on, as the call sends it: its bitrate and constant bitrate,
/// in stereo with the stereo microphone, the encoder tuned as for a raw
/// microphone.
fn encoding(modules: crate::voice_modules::Modules) -> (u16, i32, bool) {
    if modules.raw {
        (modules.channels(), modules.bitrate(), true)
    } else {
        (1, BITRATE, false)
    }
}

fn record_loop(
    room: String,
    device: Option<String>,
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    events: UnboundedSender<Event>,
) -> Result<Option<RecordedVoice>> {
    let modules = crate::voice_modules::get();
    let (channels, bitrate, raw) = encoding(modules);
    let mut input = match Input::<f32>::open_raw(
        device.as_deref(),
        "Yapfast Voice Message",
        RATE,
        channels,
        Duration::from_millis(20),
    ) {
        Ok(input) => input,
        Err(error) if device.is_some() => {
            tracing::warn!(%error, "falling back to default microphone for voice message");
            Input::<f32>::open_raw(
                None,
                "Yapfast Voice Message",
                RATE,
                channels,
                Duration::from_millis(20),
            )?
        }
        Err(error) => return Err(error),
    };
    // Opus's general mode, not its speech mode with its high-pass filter and
    // error correction a file doesn't need.
    let mut encoder = Encoder::new(channels, Application::Audio, bitrate)?;
    if raw {
        encoder.set_raw(true)?;
        encoder.set_constant_bitrate(modules.constant_bitrate)?;
    }
    let serial = rand::random::<u32>();
    let mut writer = OggOpusWriter::new(serial, channels as u8);
    let mut frame = [0.0f32; FRAME_SAMPLES * 2];
    let pcm = &mut frame[..FRAME_SAMPLES * usize::from(channels)];
    let mut opus_buf = [0u8; 4000];
    let mut peaks: Vec<u8> = Vec::with_capacity(256);
    let mut frames: u64 = 0;
    let mut last_report = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        if let Err(error) = input.read(pcm) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            return Err(error.context("could not read from the microphone"));
        }
        let encoded = encoder.encode_float(pcm, &mut opus_buf)?;
        writer.push_packet(&opus_buf[..encoded]);

        // Both channels count toward a stereo frame's level.
        let rms = (pcm.iter().map(|&s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
        // Perceptual curve matching voice levels cleanly across 0..=255.
        let level = ((rms * 3.2).clamp(0.0, 1.0).powf(0.6) * 255.0).round() as u8;
        peaks.push(level);
        frames += 1;

        let duration_ms = frames * 20;
        if last_report.elapsed() >= PROGRESS_EVERY {
            last_report = Instant::now();
            let recent: Vec<u8> = peaks
                .iter()
                .rev()
                .take(LIVE_BARS)
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let _ = events.send(Event::VoiceRecordingProgress {
                room: room.clone(),
                duration_ms,
                levels: recent,
            });
        }
        if duration_ms >= MAX_DURATION_MS {
            break;
        }
    }

    if cancelled.load(Ordering::Relaxed) || frames == 0 {
        return Ok(None);
    }

    let ogg = writer.finish();
    let duration_secs = (frames as f32 * 0.02).max(0.1);
    let waveform = downsample_waveform(&peaks, WAVEFORM_POINTS);
    Ok(Some(RecordedVoice {
        ogg,
        duration_secs,
        waveform,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the raw microphone a voice message stays mono at 96 kbps;
    /// with it, it goes as the call: its bitrate, stereo with the stereo
    /// microphone, the encoder tuned raw.
    #[test]
    fn a_voice_message_follows_the_raw_microphone_only_when_its_on() {
        use crate::voice_modules::Modules;
        let plain = Modules {
            stereo: true,
            bitrate_kbps: 256,
            ..Modules::default()
        };
        assert_eq!(encoding(plain), (1, 96_000, false));
        let raw = Modules { raw: true, ..plain };
        assert_eq!(encoding(raw), (2, 256_000, true));
        let mono = Modules {
            stereo: false,
            ..raw
        };
        assert_eq!(encoding(mono), (1, 256_000, true));
    }

    #[test]
    fn a_stopped_recording_plays_back_then_sends_without_a_copy() {
        cancel();
        *draft_slot() = Some(Draft {
            room: "discord:1:2".into(),
            ogg: Arc::new(vec![1, 2, 3]),
            duration_secs: 1.5,
            waveform: vec![9],
        });
        assert!(draft("discord:1:3").is_none(), "only its own room's");
        let playing = draft("discord:1:2").unwrap();
        let buffer = playing.as_ptr();
        drop(playing);
        assert!(finish("discord:1:3").is_err());
        let sent = finish("discord:1:2").unwrap();
        assert_eq!((sent.ogg.as_ptr(), sent.duration_secs), (buffer, 1.5));
        assert!(draft("discord:1:2").is_none() && finish("discord:1:2").is_err());
    }
}
