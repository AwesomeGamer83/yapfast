//! OpenInApp, as Gravecord ports Vencord's plugin (`src/plugins/openInApp`,
//! GPL-3.0-or-later): a link of Spotify, Steam, Epic Games, Tidal, Apple
//! Music, VRChat or Telegram opens in its app (`spotify://…`,
//! `steam://openurl/…`, …) instead of the browser.
//!
//! Short links (`spotify.link`, `s.team`) open in the browser as they are:
//! following their redirects would cost a request on every click.

use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

use regex::Regex;

const RULES: [&str; 7] = [
    r"^https://open\.spotify\.com/(?:intl-[a-z]{2}/)?(track|album|artist|playlist|user|episode|prerelease)/([^?]+)(?:\?.*)?$",
    r"^https://(steamcommunity\.com|(?:help|store)\.steampowered\.com)/.+$",
    r"^https://store\.epicgames\.com/(.+)$",
    r"^https://(?:listen\.)?tidal\.com/(?:browse/)?(track|album|artist|playlist|user|video|mix)/([a-f0-9-]+).*",
    r"^https://(?:geo\.)?music\.apple\.com/([a-z]{2}/)?(album|artist|playlist|song|curator)/([^/?#]+)/?([^/?#]+)?(?:\?.*)?(?:#.*)?$",
    r"^https://vrchat\.com/home/(user|avatar|world|group)/(.+)$",
    r"^https://t\.me/([a-zA-Z0-9_]+)$",
];

/// Each rule's app, by the plugin option that turns it on, in [`RULES`]'
/// order.
pub const APPS: [&str; 7] = ["spotify", "steam", "epic", "tidal", "itunes", "vrchat", "telegram"];

/// Which of [`APPS`] open in their app, a bit each; all to start.
pub static ENABLED: AtomicU8 = AtomicU8::new(0x7F);

/// The address `link` opens in its app, or `None` for the browser.
pub fn app_link(link: &str) -> Option<String> {
    // Every rule's site is https; most links are cheaper to turn away here
    // than by the patterns, which compile only for one that may match.
    let rest = link.strip_prefix("https://")?;
    let hosts = [
        "open.spotify.com/",
        "steamcommunity.com/",
        "store.steampowered.com/",
        "help.steampowered.com/",
        "store.epicgames.com/",
        "tidal.com/",
        "listen.tidal.com/",
        "music.apple.com/",
        "geo.music.apple.com/",
        "vrchat.com/",
        "t.me/",
    ];
    if !hosts.iter().any(|host| rest.starts_with(host)) {
        return None;
    }
    static ALL: OnceLock<Vec<Regex>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        RULES
            .iter()
            .map(|rule| Regex::new(rule).expect("an OpenInApp pattern compiles"))
            .collect()
    });
    let enabled = ENABLED.load(Ordering::Relaxed);
    all.iter().enumerate().find_map(|(index, pattern)| {
        if enabled & (1 << index) == 0 {
            return None;
        }
        let found = pattern.captures(link)?;
        let group = |n: usize| found.get(n).map_or("", |m| m.as_str());
        Some(match index {
            0 => format!("spotify://{}/{}", group(1), group(2)),
            1 => format!("steam://openurl/{link}"),
            2 => format!("com.epicgames.launcher://store/{}", group(1)),
            3 => format!("tidal://{}/{}", group(1), group(2)),
            4 if found.get(4).is_some() => format!(
                "itunes://music.apple.com/us/{}/{}/{}",
                group(2),
                group(3),
                group(4)
            ),
            4 => format!("itunes://music.apple.com/us/{}/{}", group(2), group(3)),
            5 => format!("vrcx://{}/{}", group(1), group(2)),
            _ => format!("tg://resolve?domain={}", group(1)),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::app_link;

    #[test]
    fn app_links_open_in_their_apps() {
        assert_eq!(
            app_link("https://open.spotify.com/track/abc123?si=x").as_deref(),
            Some("spotify://track/abc123")
        );
        assert_eq!(
            app_link("https://store.steampowered.com/app/570/").as_deref(),
            Some("steam://openurl/https://store.steampowered.com/app/570/")
        );
        assert_eq!(
            app_link("https://t.me/somebody").as_deref(),
            Some("tg://resolve?domain=somebody")
        );
    }

    #[test]
    fn other_links_open_in_the_browser() {
        for link in [
            "https://example.com/track/1",
            "http://open.spotify.com/track/1",
            "https://spotify.link/abc",
            "https://t.me/a/b",
        ] {
            assert_eq!(app_link(link), None, "{link}");
        }
    }
}
