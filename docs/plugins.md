# Plugins

This fork builds in the Vencord and Equicord plugins its user had on in
Gravecord (GPL-3.0-or-later, as Yapfast), ported from Gravecord's Rust.
There is no plugin loader: each is a switch on the Plugins card of
Settings' Messages page, and off costs nothing (no task, timer or
compiled rules). On the first start, `gravecord.rs` turns on those on in
Gravecord's `storage.json`.

| Plugin | Here |
| --- | --- |
| JumpToTop | Jump to Top in a Discord text channel or DM's header: the messages around id 1 load, and the oldest is shown (`Action::JumpToTop`). |
| ClearURLs | After Yapfast's own tracking list, the ClearURLs rules (`assets/plugins/clearurls-rules.json`, LGPL-3.0) clean sent and edited links (`yapfast_core::clear_urls`). The rules compile the first time a sent link has a query. |
| NoTypingAnimation | The typing dots stand full and still and ask for no frames (`typing::STILL`). |
| OpenInApp | Spotify, Steam, Epic Games, Tidal, Apple Music, VRChat and Telegram links open in their apps (`yapfast_core::open_in_app`, `browser::IN_APP`). Short links (`spotify.link`, `s.team`) open in the browser, unresolved. |
| ColorSighted | Status dots are plain dots of their colour; mobile online is online's dot (`paint::COLOR_SIGHTED`). |
| SearchFix | Past Discord's offset 5000, a search page is asked for in the other order from the start (`search::FIX_PAST_LIMIT`), as Equicord's does; not exact. |
| Declutter | Its Remove button tooltips is a switch (`controls::NO_TOOLTIPS`). Yapfast has no Quests or Family Center above the DMs to remove. |
| EquiTweaks | Its Remove activity section hides Active Now. The camera preview isn't mirrored, dialogs don't animate and there are no holiday notifications, so its other settings hold already. |
| ValidReply | Yapfast's own: a reply whose original isn't loaded asks Discord for it. |
| ValidUser | Yapfast's own, on a click rather than hovering: an unknown user's mention opens their profile, which names them everywhere. |
| BetterMutualServers | A full profile's Mutual Servers rows add the join date and the two highest roles, with how many more, from the members Yapfast already knows; no extra requests. |
| FixYoutubeEmbeds | Nothing to fix: Yapfast opens YouTube videos on their page instead of playing Discord's embed. |
| Translate | Translate after Copy text in a Discord message's menu sends its text to Google Translate's public endpoint (`yapfast_discord::translate`), with no Discord token or cookies, and shows the English under the message until Hide translation. Translate+'s artistic languages aren't ported: Toki Pona goes through a third party's server. |
| ZipPreview | A `.zip` attachment's card gets Show contents, which lists its files and sizes. Leaner than Equicord's, which downloads the whole archive and unpacks it: only the archive's central directory is fetched, by HTTP ranges from its end (`yapfast_discord::zip_list`), so a listing costs a few kilobytes. Files can't be previewed one by one. |
| ClipUpload | With Send videos as clips on, an `.mp4` or `.m4v` up to 500 MB goes up as a Discord clip: the reservation and the message carry its clip fields (title from the file name, made when the file was). Discord wants its metadata box last in the file; Gravecord rewrites your file to add it, Yapfast adds it to the bytes sent (`yapfast_discord::clips`) and leaves the file alone. A file Discord itself recorded keeps its own box. Gravecord's dialog for the title, date and participants isn't ported. |
| InstantScreenshare | Keybinds offers Toggle Screen Share, which goes live in the call at once with the last source and settings (the primary screen before any), or stops sharing, as the plugin's keybind (`keybindScreenshare`, which you had on). Its instant share on joining was off in your settings, so it isn't ported. |
| LimitlessScreenshare | Nothing to unlock: Yapfast never held Go Live's resolution or frame rate to Nitro, so Source (up to 4K) and 60 fps are always offered. Its free-form slider isn't ported. |
| MessageLoggerEnhanced | With Keep deleted messages on, a message deleted while its channel is open stays, its text in red, and an edit keeps the texts it replaced above it (20 at most). Muted servers and categories are left alone, as your `ignoreMutedGuilds` and `ignoreMutedCategories` had it. Lean by design: the log lives with the open channel in memory, so there's no database, log viewer or export, and a channel closed and opened again shows what Discord has. |
| NotificationVolume | Yapfast's Event volume; its setting is brought over. |
| CancelFriendRequest | Yapfast's own Cancel friend request. |
| ReadAllNotificationsButton | Yapfast's Mark All as Read in the inbox. |
| WhosWatching | Yapfast's stream viewers in calls. |

## Options

Plugins with options get an Options row under their switch on the Plugins
tab. Each plugin declares its options once in
`crates/yapfast-iced/src/plugin_options.rs` (a toggle, a slider, a text
field or a list, with its default), and the tab draws them from that table.
Values are kept in `layout.json` under `plugin_settings`, by plugin and by
Gravecord's own option key, so Gravecord's saved values come over on import
when they're of the right kind. A change applies at once.

| Plugin | Options |
| --- | --- |
| MessageLoggerEnhanced | Ignore muted servers; ignore muted categories and channels (one switch: Yapfast's marks don't tell a channel's own mute from its category's); ignore yourself; ignore bots; edits kept per message (1 to 50). |
| Translate | The language to translate to (`receivedOutput`). |
| OpenInApp | Which apps' links open in their app: Spotify, Steam, Epic Games, Tidal, Apple Music, VRChat, Telegram. |
| BetterMutualServers | Show join date; show roles. |
| ClipUpload | A title for every clip; empty uses the file's name. |

## Message Logger window

The log takes deletions and edits in any channel Yapfast has the message of:
those loaded (the open one, the thread beside it and those open lately) and,
while the plugin is on, the newest 500 messages the gateway brought from
channels that aren't (`discord_text/logbook.rs`, `SEEN`), as Equicord's logs
whatever Discord's client has seen. In the chat, a message's menu has Remove
Edit History while it shows texts its edits replaced, and a deleted message's
has Remove from history; the window's log keeps its entries.

With MessageLoggerEnhanced on, a history button on the title bar, beside the
Inbox (or beside it at a header's end, with Discord's bar off), opens the
Message Logger window from anywhere. Its tabs list deleted messages, edited messages
(with the text they replaced), and the ghost pings among the deleted: those
that mentioned you. You can filter by text, author or file name, and switch
the order. Clear Visible Logs takes out only what the tab and filter show,
and Clear All Logs asks first. Pick entries with their boxes, a click,
Ctrl-click or Shift-click, then Delete Selected. Authors are named the way
chat names them, so friend nicknames come first outside servers.

The log is kept sealed on disk for the login (`discord-message-log.json`),
up to 10,000 entries with the oldest going first. When a message is logged
as deleted, its attachments are downloaded into `discord-logged-files`,
while the cache size option (MB, 0 for none) has room. That way they still
show after Discord's links stop working. The list builds only the rows in
view.
