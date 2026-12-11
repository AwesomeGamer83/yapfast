//! MessageLoggerEnhanced's switch (Gravecord's port of Equicord's,
//! GPL-3.0-or-later): messages deleted while their channel is open stay in
//! it, marked deleted, and an edit keeps the text it replaced. Kept in
//! memory with the channel, so it costs nothing while off; muted servers'
//! and categories' messages aren't kept, as the plugin's settings have it.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};

/// The plugin's switch.
pub static KEEP: AtomicBool = AtomicBool::new(false);

/// Its options (see the window's `plugin_options`): messages in muted
/// servers, in muted channels or categories, this account's and bots'
/// aren't kept.
pub static IGNORE_MUTED_GUILDS: AtomicBool = AtomicBool::new(false);
pub static IGNORE_MUTED_CHANNELS: AtomicBool = AtomicBool::new(false);
pub static IGNORE_SELF: AtomicBool = AtomicBool::new(false);
pub static IGNORE_BOTS: AtomicBool = AtomicBool::new(false);

/// The most earlier texts kept for a message.
pub static MOST_EDITS: AtomicUsize = AtomicUsize::new(20);

/// How many megabytes of logged messages' attachments are kept on disk;
/// 0 keeps none.
pub static CACHE_MB: AtomicU64 = AtomicU64::new(100);
