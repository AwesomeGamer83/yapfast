//! MessageLoggerEnhanced's switch (Gravecord's port of Equicord's,
//! GPL-3.0-or-later): messages deleted while their channel is open stay in
//! it, marked deleted, and an edit keeps the text it replaced. Kept in
//! memory with the channel, so it costs nothing while off; muted servers'
//! and categories' messages aren't kept, as the plugin's settings have it.

use std::sync::atomic::AtomicBool;

/// The plugin's switch.
pub static KEEP: AtomicBool = AtomicBool::new(false);

/// The most earlier texts kept for a message.
pub const MOST_EDITS: usize = 20;
