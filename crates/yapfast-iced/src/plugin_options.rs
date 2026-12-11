//! Plugins' options, as Gravecord has them: each plugin with options
//! declares them here once, and the Plugins tab draws them (a switch, a
//! slider, a text field or a list), keeps them in `layout.json` under
//! `plugin_settings`, and applies them as they change. The keys are
//! Gravecord's own, so its saved settings come over as they are.
//!
//! The table is static and read in place: nothing is built while no
//! plugin's options show.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::layout::Layout;

/// What an option is, with its default.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle(bool),
    /// A whole number from `least` to `most`, by `step`.
    Slider {
        least: u32,
        most: u32,
        step: u32,
        default: u32,
    },
    Text {
        default: &'static str,
        placeholder: &'static str,
    },
    /// One of `choices`, each its value and its name.
    Choice {
        choices: &'static [(&'static str, &'static str)],
        default: &'static str,
    },
}

/// One option of a plugin.
#[derive(Debug)]
pub struct Opt {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub kind: Kind,
}

/// A plugin's options, by its Gravecord name.
#[derive(Debug)]
pub struct Plugin {
    pub name: &'static str,
    pub options: &'static [Opt],
}

/// Languages Google translates to, as Translate lists them, Detect left out.
fn languages() -> &'static [(&'static str, &'static str)] {
    &yapfast_core::yapfast_discord::translate::LANGUAGES[1..]
}

const fn toggle(key: &'static str, label: &'static str, hint: &'static str, on: bool) -> Opt {
    Opt {
        key,
        label,
        hint,
        kind: Kind::Toggle(on),
    }
}

/// Every plugin with options.
pub static PLUGINS: &[Plugin] = &[
    Plugin {
        name: "MessageLoggerEnhanced",
        options: &[
            toggle(
                "ignoreMutedGuilds",
                "Ignore muted servers",
                "Messages in servers you muted aren't kept.",
                false,
            ),
            toggle(
                "ignoreMutedCategories",
                "Ignore muted categories and channels",
                "Messages in channels you muted, or whose category you muted, aren't kept.",
                false,
            ),
            toggle(
                "ignoreSelf",
                "Ignore yourself",
                "Your own deleted and edited messages aren't kept.",
                false,
            ),
            toggle(
                "ignoreBots",
                "Ignore bots",
                "Bots' deleted and edited messages aren't kept.",
                false,
            ),
            Opt {
                key: "maxEdits",
                label: "Edits kept per message",
                hint: "The oldest earlier text goes once a message has more.",
                kind: Kind::Slider {
                    least: 1,
                    most: 50,
                    step: 1,
                    default: 20,
                },
            },
            Opt {
                key: "cacheMb",
                label: "Attachment cache",
                hint: "Copies of logged messages' attachments kept on disk, in MB; 0 keeps none.",
                kind: Kind::Slider {
                    least: 0,
                    most: 1000,
                    step: 10,
                    default: 100,
                },
            },
        ],
    },
    Plugin {
        name: "Translate",
        options: &[Opt {
            key: "receivedOutput",
            label: "Translate to",
            hint: "The language Translate shows messages in.",
            kind: Kind::Choice {
                // Filled in by `choices`, as the list lives in another crate.
                choices: &[],
                default: "en",
            },
        }],
    },
    Plugin {
        name: "OpenInApp",
        options: &[
            toggle("spotify", "Spotify", "Spotify links open in its app.", true),
            toggle("steam", "Steam", "Steam store and community links open in Steam.", true),
            toggle("epic", "Epic Games", "Epic Games Store links open in its launcher.", true),
            toggle("tidal", "Tidal", "Tidal links open in its app.", true),
            toggle("itunes", "Apple Music", "Apple Music links open in Music.", true),
            toggle("vrchat", "VRChat", "VRChat world and instance links open in VRChat.", true),
            toggle("telegram", "Telegram", "Telegram links open in its app.", true),
        ],
    },
    Plugin {
        name: "BetterMutualServers",
        options: &[
            toggle("showJoined", "Show join date", "When they joined each server.", true),
            toggle("showRoles", "Show roles", "Their two highest roles there.", true),
        ],
    },
    Plugin {
        name: "ClipUpload",
        options: &[Opt {
            key: "title",
            label: "Clip title",
            hint: "Every clip's title. Empty, the file's name.",
            kind: Kind::Text {
                default: "",
                placeholder: "The file's name",
            },
        }],
    },
];

/// A plugin's options, by its Gravecord name.
pub fn plugin(name: &str) -> Option<&'static Plugin> {
    PLUGINS.iter().find(|plugin| plugin.name == name)
}

/// An option's choices, with lists from elsewhere filled in.
pub fn choices(plugin: &str, opt: &Opt) -> &'static [(&'static str, &'static str)] {
    match (plugin, opt.kind) {
        ("Translate", _) => languages(),
        (_, Kind::Choice { choices, .. }) => choices,
        _ => &[],
    }
}

fn opt(plugin: &str, key: &str) -> Option<&'static Opt> {
    self::plugin(plugin)?.options.iter().find(|opt| opt.key == key)
}

/// The options saved, by plugin and key.
pub type Saved = BTreeMap<String, BTreeMap<String, Value>>;

fn saved<'a>(layout: &'a Layout, plugin: &str, key: &str) -> Option<&'a Value> {
    layout.plugin_settings.get(plugin)?.get(key)
}

/// A toggle's value, else its default.
pub fn on(layout: &Layout, plugin: &str, key: &str) -> bool {
    saved(layout, plugin, key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| match opt(plugin, key).map(|opt| opt.kind) {
            Some(Kind::Toggle(on)) => on,
            _ => false,
        })
}

/// A slider's value, else its default, within its bounds.
pub fn number(layout: &Layout, plugin: &str, key: &str) -> u32 {
    let Some(Kind::Slider {
        least,
        most,
        default,
        ..
    }) = opt(plugin, key).map(|opt| opt.kind)
    else {
        return 0;
    };
    saved(layout, plugin, key)
        .and_then(Value::as_u64)
        .map_or(default, |value| value.min(u64::from(most)) as u32)
        .max(least)
}

/// A text or choice's value, else its default.
pub fn words<'a>(layout: &'a Layout, plugin: &str, key: &str) -> &'a str {
    if let Some(value) = saved(layout, plugin, key).and_then(Value::as_str) {
        return value;
    }
    match opt(plugin, key).map(|opt| opt.kind) {
        Some(Kind::Text { default, .. } | Kind::Choice { default, .. }) => default,
        _ => "",
    }
}

/// Whether `value` suits the option, so a value from Gravecord of another
/// kind is left out.
pub fn fits(plugin: &str, key: &str, value: &Value) -> bool {
    match opt(plugin, key).map(|opt| opt.kind) {
        Some(Kind::Toggle(_)) => value.is_boolean(),
        Some(Kind::Slider { .. }) => value.is_u64(),
        Some(Kind::Text { .. }) => value.is_string(),
        Some(Kind::Choice { .. }) => value
            .as_str()
            .is_some_and(|chosen| choices(plugin, opt(plugin, key).unwrap()).iter().any(|(code, _)| *code == chosen)),
        None => false,
    }
}

/// Sets an option, keeping it in `layout.json` and applying it.
pub fn set(layout: &mut Layout, root: &std::path::Path, plugin: &str, key: &str, value: Value) {
    if !fits(plugin, key, &value) {
        return;
    }
    layout
        .plugin_settings
        .entry(plugin.to_owned())
        .or_default()
        .insert(key.to_owned(), value);
    crate::layout::store(root, "plugin_settings", &layout.plugin_settings);
    apply(layout);
}

/// Hands the options code away from the window reads to where it reads
/// them: on starting, and as one changes.
pub fn apply(layout: &Layout) {
    use std::sync::atomic::Ordering::Relaxed;
    use yapfast_core::{open_in_app, yapfast_discord::message_log};
    let logger = "MessageLoggerEnhanced";
    message_log::IGNORE_MUTED_GUILDS.store(on(layout, logger, "ignoreMutedGuilds"), Relaxed);
    message_log::IGNORE_MUTED_CHANNELS.store(on(layout, logger, "ignoreMutedCategories"), Relaxed);
    message_log::IGNORE_SELF.store(on(layout, logger, "ignoreSelf"), Relaxed);
    message_log::IGNORE_BOTS.store(on(layout, logger, "ignoreBots"), Relaxed);
    message_log::MOST_EDITS.store(number(layout, logger, "maxEdits") as usize, Relaxed);
    message_log::CACHE_MB.store(number(layout, logger, "cacheMb") as u64, Relaxed);
    let mut apps = 0u8;
    for (bit, key) in open_in_app::APPS.iter().enumerate() {
        if on(layout, "OpenInApp", key) {
            apps |= 1 << bit;
        }
    }
    open_in_app::ENABLED.store(apps, Relaxed);
    yapfast_core::yapfast_discord::clips::set_title(words(layout, "ClipUpload", "title"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_read_their_defaults_until_set_and_refuse_the_wrong_kind() {
        let folder = tempfile::tempdir().unwrap();
        let mut layout = Layout::default();
        assert!(!on(&layout, "MessageLoggerEnhanced", "ignoreMutedGuilds"));
        assert_eq!(number(&layout, "MessageLoggerEnhanced", "maxEdits"), 20);
        assert_eq!(words(&layout, "Translate", "receivedOutput"), "en");
        set(&mut layout, folder.path(), "MessageLoggerEnhanced", "maxEdits", Value::from(500));
        assert_eq!(number(&layout, "MessageLoggerEnhanced", "maxEdits"), 50, "held to its most");
        set(&mut layout, folder.path(), "Translate", "receivedOutput", Value::from("fr"));
        assert_eq!(words(&layout, "Translate", "receivedOutput"), "fr");
        set(&mut layout, folder.path(), "Translate", "receivedOutput", Value::from("xx"));
        assert_eq!(words(&layout, "Translate", "receivedOutput"), "fr", "not a language");
        set(&mut layout, folder.path(), "OpenInApp", "steam", Value::from("yes"));
        assert!(on(&layout, "OpenInApp", "steam"), "not a toggle's value");
        assert!(PLUGINS.iter().all(|plugin| !plugin.options.is_empty()));
    }
}
