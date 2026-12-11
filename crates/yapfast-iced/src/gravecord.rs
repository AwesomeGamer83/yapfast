//! Brings the person's settings over from Gravecord, once: the microphone
//! and voice settings, people's volumes and mutes, the pitch-black theme and
//! Gravecord's Iosevka Curly font. Gravecord keeps them in
//! `%LOCALAPPDATA%\gravecord\storage.json`, under Discord's own store names.
//!
//! It runs as the window starts, before the layout is read, and marks
//! `layout.json` with [`MARK`] so it never runs again; a setting changed in
//! Yapfast afterwards stays changed. People's volumes and mutes are merged:
//! one already set in Yapfast keeps its value.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// The key in `layout.json` that says the import ran.
pub const MARK: &str = "gravecord_imported";

/// The theme Gravecord's Midnight appearance becomes.
const THEME: &str = "pitch-black";

/// Gravecord's data folder, where it is on this machine.
fn folder() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let folder = PathBuf::from(local).join("gravecord");
    folder.join("storage.json").is_file().then_some(folder)
}

/// Imports Gravecord's settings into the layout in `root`, unless they
/// were imported before or there is no Gravecord here.
pub fn import_once(root: &Path) {
    let layout = std::fs::read(root.join("layout.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or_else(|| Value::Object(Map::new()));
    if layout[MARK] == true {
        return;
    }
    let Some(gravecord) = folder() else {
        return;
    };
    let storage = match std::fs::read(gravecord.join("storage.json"))
        .map_err(anyhow::Error::from)
        .and_then(|bytes| Ok(serde_json::from_slice::<Value>(&bytes)?))
    {
        Ok(storage) => storage,
        Err(error) => {
            tracing::warn!(%error, "could not read Gravecord's settings");
            return;
        }
    };
    let mut keys = settings(&storage, &layout);
    if layout["ui_font_files"].as_array().is_none_or(Vec::is_empty)
        && let Some(files) = copy_font(&gravecord, root)
    {
        keys.push(("ui_font_files", json!(files)));
    }
    let count = keys.len();
    for (key, value) in keys {
        crate::layout::store(root, key, value);
    }
    crate::layout::store(root, MARK, true);
    tracing::info!(settings = count, "imported Gravecord's settings");
}

/// The `layout.json` keys Gravecord's `storage` sets, given the `layout`
/// there is now.
pub fn settings(storage: &Value, layout: &Value) -> Vec<(&'static str, Value)> {
    let mut keys = Vec::new();
    let audio = |name: &str| &storage[format!("audio.{name}").as_str()];

    if let Some(push) = audio("push_to_talk").as_bool() {
        let mode = if push { "push_to_talk" } else { "voice_activity" };
        keys.push(("input_mode", json!(mode)));
    }
    // Discord's sensitivity, chosen by hand; automatic leaves Yapfast's.
    if audio("auto_threshold") == false
        && let Some(threshold) = audio("threshold").as_f64()
    {
        let decibels = (threshold.round() as i32).clamp(yapfast_core::noise::QUIETEST_SENSITIVITY, 0);
        keys.push(("input_sensitivity", json!(decibels)));
    }
    // Discord's None, Standard and Krisp.
    if let Some(level) = audio("noise_suppression").as_u64() {
        let suppressor = match level {
            0 => "off",
            1 => "rnnoise",
            _ => "deepfilternet",
        };
        keys.push(("noise_suppression", json!(suppressor)));
    }
    if let Some(on) = audio("room_echo").as_bool() {
        keys.push(("reduce_room_echo", json!(on)));
    }
    if let Some(on) = audio("automatic_gain_control").as_bool() {
        keys.push(("level_voice", json!(on)));
    }
    // Bypassing the system's input processing turns Windows' effects off.
    if let Some(bypass) = audio("bypass_system_input_processing").as_bool() {
        keys.push(("windows_microphone_effects", json!(!bypass)));
    }
    if let Some(delay) = audio("push_to_talk_delay").as_f64() {
        keys.push(("push_to_talk_release_delay", json!(delay.round().max(0.0) as u32)));
    }
    if let Some(gain) = audio("input_volume").as_f64() {
        let percent = yapfast_core::volume::to_slider(gain as f32).round();
        let most = f32::from(yapfast_core::volume::MAX_PERCENT);
        keys.push(("microphone_volume", json!(percent.clamp(0.0, most) as u16)));
    }
    // NotificationVolume's volume is Yapfast's event volume.
    let plugin = |name: &str| {
        let plugin = &storage["plugins"]["plugins"][name];
        (plugin["enabled"] == true).then_some(&plugin["settings"])
    };
    if let Some(percent) = plugin("NotificationVolume").and_then(|s| s["notificationVolume"].as_f64()) {
        keys.push(("sound_volume", json!(percent.round().clamp(0.0, 100.0) as u8)));
    }
    // The plugins built in, on where Gravecord has them on.
    for (name, key) in [
        ("JumpToTop", "plugin_jump_to_top"),
        ("ClearURLs", "plugin_clear_urls"),
        ("NoTypingAnimation", "plugin_no_typing_animation"),
        ("OpenInApp", "plugin_open_in_app"),
        ("ColorSighted", "plugin_color_sighted"),
        ("SearchFix", "plugin_search_fix"),
        ("BetterMutualServers", "plugin_better_mutual_servers"),
        ("Translate", "plugin_translate"),
        ("ZipPreview", "plugin_zip_preview"),
        ("ClipUpload", "plugin_clip_upload"),
        ("MessageLoggerEnhanced", "plugin_message_logger"),
    ] {
        if plugin(name).is_some() {
            keys.push((key, json!(true)));
        }
    }
    // Their options, where Gravecord has a value that suits Yapfast's.
    let mut options = serde_json::Map::new();
    for spec in crate::plugin_options::PLUGINS {
        let Some(settings) = plugin(spec.name).and_then(Value::as_object) else {
            continue;
        };
        let kept: serde_json::Map<String, Value> = spec
            .options
            .iter()
            .filter_map(|opt| {
                let value = settings.get(opt.key)?;
                crate::plugin_options::fits(spec.name, opt.key, value)
                    .then(|| (opt.key.to_owned(), value.clone()))
            })
            .collect();
        if !kept.is_empty() {
            options.insert(spec.name.to_owned(), Value::Object(kept));
        }
    }
    if !options.is_empty() {
        keys.push(("plugin_settings", Value::Object(options)));
    }
    // Plugins of several settings, by the one Yapfast has.
    for (name, setting, key) in [
        ("Declutter", "removeButtonTooltips", "plugin_no_button_tooltips"),
        ("EquiTweaks", "removeActivitySection", "plugin_hide_active_now"),
    ] {
        if plugin(name).is_some_and(|settings| settings[setting] == true) {
            keys.push((key, json!(true)));
        }
    }
    // Gravecord processes the microphone; a raw one would skip the gate,
    // its sensitivity and the noise suppression chosen above.
    let mut modules = layout["voice_modules"].clone();
    if modules.is_object() {
        modules["raw"] = json!(false);
        keys.push(("voice_modules", modules));
    }

    // Discord keeps volumes as amplitude times 100: 199.53 is +6 dB, the
    // slider's 200%. Yapfast keeps the gain itself.
    let engine = &storage["MediaEngineStore"]["default"];
    if let Some(volumes) = merged_gains(&engine["localVolumes"], &layout["volumes"]) {
        keys.push(("volumes", volumes));
    }
    if let Some(volumes) = merged_gains(audio("stream_volumes"), &layout["stream_volumes"]) {
        keys.push(("stream_volumes", volumes));
    }
    if let Some(mutes) = engine["localMutes"].as_object() {
        let mut people: Vec<String> = layout["muted_people"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|person| person.as_str().map(str::to_owned))
            .collect();
        let had = people.len();
        people.extend(
            mutes
                .iter()
                .filter(|(_, muted)| **muted == true)
                .map(|(person, _)| person.clone()),
        );
        people.sort_unstable();
        people.dedup();
        if people.len() != had {
            keys.push(("muted_people", json!(people)));
        }
    }

    if layout["theme"].as_str() != Some(THEME) {
        if let Some(previous) = layout["theme"].as_str() {
            keys.push(("previous_theme", json!(previous)));
        }
        keys.push(("theme", json!(THEME)));
    }
    keys
}

/// Gravecord's volumes as gains, with those Yapfast has already set kept;
/// none when that adds nobody.
fn merged_gains(gravecord: &Value, yapfast: &Value) -> Option<Value> {
    let gravecord = gravecord.as_object()?;
    let mut gains = yapfast.as_object().cloned().unwrap_or_default();
    let had = gains.len();
    for (person, volume) in gravecord {
        let Some(volume) = volume.as_f64() else {
            continue;
        };
        let gain = (volume / 100.0).clamp(0.0, f64::from(yapfast_core::volume::MAX));
        // As they come: nothing to keep.
        if (gain - 1.0).abs() < 1e-3 {
            continue;
        }
        gains.entry(person.clone()).or_insert(json!(gain as f32));
    }
    (gains.len() != had).then_some(Value::Object(gains))
}

/// Copies Gravecord's Iosevka Curly into Yapfast's data folder, so the
/// window keeps it if Gravecord goes; the copies' paths.
fn copy_font(gravecord: &Path, root: &Path) -> Option<Vec<String>> {
    let from = gravecord.join("fonts").join("external").join("iosevka_curly");
    let to = root.join("fonts").join("iosevka-curly");
    let mut files = Vec::new();
    for face in ["face-0.ttf", "face-1.ttf"] {
        let source = from.join(face);
        if !source.is_file() {
            continue;
        }
        if let Err(error) = std::fs::create_dir_all(&to)
            .and_then(|()| std::fs::copy(&source, to.join(face)).map(drop))
        {
            tracing::warn!(%error, "could not copy Gravecord's font");
            return None;
        }
        files.push(to.join(face).to_string_lossy().into_owned());
    }
    (!files.is_empty()).then_some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key<'a>(keys: &'a [(&str, Value)], name: &str) -> Option<&'a Value> {
        keys.iter().find(|(key, _)| *key == name).map(|(_, value)| value)
    }

    #[test]
    fn brings_the_microphone_settings_over() {
        let storage = json!({
            "audio.push_to_talk": false,
            "audio.auto_threshold": false,
            "audio.threshold": -100.0,
            "audio.noise_suppression": 2,
            "audio.room_echo": false,
            "audio.automatic_gain_control": false,
            "audio.bypass_system_input_processing": true,
            "audio.push_to_talk_delay": 20.0,
            "audio.input_volume": 1.0,
            "plugins": {"plugins": {
                "NotificationVolume": {"enabled": true, "settings": {"notificationVolume": 55}},
                "JumpToTop": {"enabled": true, "settings": {}},
                "MessageLoggerEnhanced": {"enabled": true, "settings": {
                    "ignoreMutedGuilds": true, "permanentlyRemoveLogByDefault": true}},
                "Translate": {"enabled": true, "settings": {"receivedOutput": "de", "service": "google"}},
                "ClearURLs": {"enabled": false},
            }},
        });
        let layout = json!({"voice_modules": {"raw": true, "stereo": false, "bitrate_kbps": 128}});
        let keys = settings(&storage, &layout);
        assert_eq!(key(&keys, "input_mode"), Some(&json!("voice_activity")));
        assert_eq!(key(&keys, "input_sensitivity"), Some(&json!(-100)));
        assert_eq!(key(&keys, "noise_suppression"), Some(&json!("deepfilternet")));
        assert_eq!(key(&keys, "reduce_room_echo"), Some(&json!(false)));
        assert_eq!(key(&keys, "level_voice"), Some(&json!(false)));
        assert_eq!(key(&keys, "windows_microphone_effects"), Some(&json!(false)));
        assert_eq!(key(&keys, "push_to_talk_release_delay"), Some(&json!(20)));
        assert_eq!(key(&keys, "microphone_volume"), Some(&json!(100)));
        assert_eq!(key(&keys, "sound_volume"), Some(&json!(55)));
        assert_eq!(key(&keys, "plugin_jump_to_top"), Some(&json!(true)));
        assert_eq!(key(&keys, "plugin_clear_urls"), None, "off in Gravecord");
        assert_eq!(
            key(&keys, "plugin_settings"),
            Some(&json!({
                "MessageLoggerEnhanced": {"ignoreMutedGuilds": true},
                "Translate": {"receivedOutput": "de"},
            })),
            "only the options Yapfast has, of their kind"
        );
        // The rest of the modules stay; the microphone is processed again.
        assert_eq!(
            key(&keys, "voice_modules"),
            Some(&json!({"raw": false, "stereo": false, "bitrate_kbps": 128}))
        );
        assert_eq!(key(&keys, "theme"), Some(&json!("pitch-black")));
    }

    #[test]
    fn automatic_sensitivity_leaves_yapfasts() {
        let storage = json!({"audio.auto_threshold": true, "audio.threshold": -40.0});
        assert_eq!(key(&settings(&storage, &json!({})), "input_sensitivity"), None);
    }

    #[test]
    fn merges_volumes_and_mutes_keeping_yapfasts() {
        let storage = json!({
            "MediaEngineStore": {"default": {
                "localVolumes": {"1": 199.52623, "2": 50.0, "3": 100.0},
                "localMutes": {"4": true, "5": false},
            }},
            "audio.stream_volumes": {"6": 15.0},
        });
        let layout = json!({"volumes": {"2": 0.9}, "muted_people": ["7"], "theme": "void"});
        let keys = settings(&storage, &layout);
        let volumes = key(&keys, "volumes").unwrap();
        assert!((volumes["1"].as_f64().unwrap() - 1.9952623).abs() < 1e-4);
        // Yapfast's own choice for 2 stays; 3 plays as it comes.
        assert!((volumes["2"].as_f64().unwrap() - 0.9).abs() < 1e-6);
        assert!(volumes.get("3").is_none());
        assert!((key(&keys, "stream_volumes").unwrap()["6"].as_f64().unwrap() - 0.15).abs() < 1e-6);
        assert_eq!(key(&keys, "muted_people"), Some(&json!(["4", "7"])));
        assert_eq!(key(&keys, "previous_theme"), Some(&json!("void")));
    }
}
