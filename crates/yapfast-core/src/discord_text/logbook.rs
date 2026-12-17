//! MessageLoggerEnhanced's log across channels, which the Message Logger
//! window lists: messages deleted, with those that mentioned this account
//! (ghost pings) marked, and edits with the text they replaced. It holds
//! what Yapfast had loaded of a message when the gateway said it went or
//! changed, and copies of its attachments while the cache has room. Kept
//! sealed on disk for the login, as its channels are, and loaded the first
//! time it's needed; nothing runs while nothing is deleted or edited.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;

use super::*;
use crate::chat::{LogEntry, LogKind, LogbookChange, LoggedFile};

/// The most entries kept; the oldest go first.
pub(super) const MOST_ENTRIES: usize = 10_000;
/// Messages that mentioned this account lately, kept to tell a ghost ping
/// in a channel that isn't loaded.
const PINGS: usize = 256;
/// The newest messages of channels that aren't loaded, kept while the
/// logger is on so a message deleted or edited there, as MessageLoggerEnhanced
/// logs it in any channel Discord's client has seen, has what it said.
const SEEN: usize = 500;

#[derive(Default)]
pub struct Logbook {
    entries: Vec<Arc<LogEntry>>,
    loaded: bool,
    next: u64,
    pings: VecDeque<Message>,
    /// The newest messages of channels that aren't loaded ([`SEEN`]).
    seen: VecDeque<Message>,
    /// Keeps them whatever the switch says, as a test has it.
    #[cfg(test)]
    pub(super) keep_always: bool,
    /// The window asked for it, so changes go to it.
    shown: bool,
}

/// What finished of a kept attachment's download: its entry and place, and
/// its size, or none when it failed.
pub struct FileKept {
    pub seq: u64,
    pub index: usize,
    pub size: Option<u64>,
}

impl Logbook {
    fn load(&mut self) {
        if std::mem::replace(&mut self.loaded, true) {
            return;
        }
        let saved: Vec<LogEntry> = yapfast_discord::cache::logbook().unwrap_or_default();
        self.next = saved.iter().map(|entry| entry.seq + 1).max().unwrap_or(0);
        self.entries = saved.into_iter().map(Arc::new).collect();
    }

    /// The bytes of attachments kept on disk now.
    fn kept_bytes(&self) -> u64 {
        self.entries
            .iter()
            .flat_map(|entry| &entry.files)
            .filter(|file| file.local.is_some())
            .map(|file| file.size)
            .sum()
    }

    /// Notes a message that mentioned this account, so its deletion is
    /// known as a ghost ping wherever it was; and, while the logger is on,
    /// one in a channel that isn't `loaded`, so its deletion or an edit can
    /// be logged.
    pub(super) fn created(&mut self, message: &Message, me: &str, loaded: bool) {
        if message.author_id != me && message.mentions.iter().any(|user| user == me) {
            if self.pings.len() == PINGS {
                self.pings.pop_front();
            }
            self.pings.push_back(message.clone());
        } else if !loaded && self.keeps() {
            if self.seen.len() == SEEN {
                self.seen.pop_front();
            }
            self.seen.push_back(message.clone());
        }
    }

    /// A message kept from a channel that isn't loaded, as it was before
    /// `updated` changed it; the kept copy becomes `updated`, so the next
    /// edit is told against it.
    pub(super) fn seen_before(&mut self, updated: &Message) -> Option<Message> {
        let kept = self
            .seen
            .iter_mut()
            .chain(&mut self.pings)
            .find(|kept| kept.id == updated.id && kept.channel_id == updated.channel_id)?;
        Some(std::mem::replace(kept, updated.clone()))
    }

    fn keeps(&self) -> bool {
        #[cfg(test)]
        if self.keep_always {
            return true;
        }
        yapfast_discord::message_log::KEEP.load(Relaxed)
    }

    /// A message kept from a channel that isn't loaded, which was deleted.
    pub(super) fn take_seen(&mut self, channel: &str, id: &str) -> Option<Message> {
        let at = self
            .seen
            .iter()
            .position(|seen| seen.id == id && seen.channel_id == channel)?;
        self.seen.remove(at)
    }

    /// The message that mentioned this account, if it's this one.
    fn take_ping(&mut self, channel: &str, id: &str) -> Option<Message> {
        let at = self
            .pings
            .iter()
            .position(|ping| ping.id == id && ping.channel_id == channel)?;
        self.pings.remove(at)
    }

    /// A deleted message, as Yapfast had it; `found` is the copy a loaded
    /// channel holds, if one does.
    pub(super) fn deleted(
        &mut self,
        channel: &str,
        id: &str,
        found: Option<&Message>,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        events: &UnboundedSender<Event>,
    ) {
        let ping = self.take_ping(channel, id);
        let ghost = ping.is_some();
        let seen = if found.is_none() && ping.is_none() {
            self.take_seen(channel, id)
        } else {
            None
        };
        let Some(message) = found.or(ping.as_ref()).or(seen.as_ref()) else {
            return;
        };
        let Some(mut entry) = entry(LogKind::Deleted, message, discord) else {
            return;
        };
        entry.ghost = ghost;
        self.load();
        entry.seq = self.next;
        self.next += 1;
        self.keep_files(&mut entry, discord, done);
        self.push(entry, discord, events);
    }

    /// An edit, beside the message as it was before.
    pub(super) fn edited(
        &mut self,
        before: &Message,
        after: &Message,
        discord: &Discord,
        events: &UnboundedSender<Event>,
    ) {
        if before.content == after.content || before.content.is_empty() {
            return;
        }
        let Some(mut entry) = entry(LogKind::Edited, after, discord) else {
            return;
        };
        entry.before = Some(before.content.clone());
        self.load();
        entry.seq = self.next;
        self.next += 1;
        self.push(entry, discord, events);
    }

    fn push(&mut self, entry: LogEntry, discord: &Discord, events: &UnboundedSender<Event>) {
        self.entries.push(Arc::new(entry));
        let excess = self.entries.len().saturating_sub(MOST_ENTRIES);
        if excess > 0 {
            let gone: Vec<Arc<LogEntry>> = self.entries.drain(..excess).collect();
            remove_files(gone);
        }
        self.changed(discord, events);
    }

    /// Starts downloading a new entry's attachments while the cache has
    /// room, setting where each copy goes; [`Self::file_kept`] hears back.
    fn keep_files(&self, entry: &mut LogEntry, discord: &Discord, done: &UnboundedSender<Done>) {
        let cap = yapfast_discord::message_log::CACHE_MB.load(Relaxed) * 1024 * 1024;
        if cap == 0 || entry.files.is_empty() {
            return;
        }
        let Some(folder) = yapfast_discord::cache::logged_files() else {
            return;
        };
        let mut room = cap.saturating_sub(self.kept_bytes());
        for (index, file) in entry.files.iter_mut().enumerate() {
            // A size Discord didn't give may take what room is left.
            let limit = if file.size == 0 { room } else { file.size };
            if limit == 0 || file.size > room {
                continue;
            }
            room -= file.size;
            let path = folder.join(format!("{}-{index}-{}", entry.message, safe_name(&file.name)));
            file.local = Some(path.clone());
            let (discord, done, url, seq) = (discord.clone(), done.clone(), file.url.clone(), entry.seq);
            tokio::spawn(async move {
                let size = keep_file(&discord, &url, &path, limit).await;
                let _ = done.send(Done::LogFile(FileKept { seq, index, size }));
            });
        }
    }

    /// A kept attachment's download finished.
    pub(super) fn file_kept(
        &mut self,
        kept: FileKept,
        discord: &Discord,
        events: &UnboundedSender<Event>,
    ) {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.seq == kept.seq) else {
            return;
        };
        let Some(file) = Arc::make_mut(entry).files.get_mut(kept.index) else {
            return;
        };
        match kept.size {
            Some(size) => file.size = size,
            None => file.local = None,
        }
        self.changed(discord, events);
    }

    /// What the window asked.
    pub(super) fn change(
        &mut self,
        change: LogbookChange,
        discord: &Discord,
        events: &UnboundedSender<Event>,
    ) {
        self.load();
        match change {
            LogbookChange::Show => {
                self.shown = true;
                let _ = events.send(Event::Logbook(self.listed(discord)));
                return;
            }
            LogbookChange::Remove(seqs) => {
                let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
                    .into_iter()
                    .partition(|entry| seqs.binary_search(&entry.seq).is_ok());
                self.entries = kept;
                remove_files(gone);
            }
            LogbookChange::Clear => {
                self.entries.clear();
                if let Some(folder) = yapfast_discord::cache::logged_files() {
                    tokio::task::spawn_blocking(move || {
                        let _ = std::fs::remove_dir_all(folder);
                    });
                }
            }
        }
        self.changed(discord, events);
    }

    /// The log to show, each author named as the shared name resolver
    /// names them now (a friend's nickname, a server nickname), which
    /// stays with the entry for when the resolver doesn't know them.
    fn listed(&mut self, discord: &Discord) -> Arc<[Arc<LogEntry>]> {
        for entry in &mut self.entries {
            let place = entry.guild.as_deref().unwrap_or(yapfast_discord::ready::PRIVATE);
            if let Some(name) = discord.name(place, &entry.author_id)
                && name != entry.author
            {
                Arc::make_mut(entry).author = name;
            }
        }
        self.entries.iter().cloned().collect()
    }

    /// Saves the log, and shows it where the window asked for it.
    fn changed(&mut self, discord: &Discord, events: &UnboundedSender<Event>) {
        let entries = self.entries.clone();
        tokio::task::spawn_blocking(move || {
            let entries: Vec<&LogEntry> = entries.iter().map(Arc::as_ref).collect();
            yapfast_discord::cache::save_logbook(&entries);
        });
        if self.shown {
            let _ = events.send(Event::Logbook(self.listed(discord)));
        }
    }
}

/// An entry for `message`, unless the plugin's options leave it out.
fn entry(kind: LogKind, message: &Message, discord: &Discord) -> Option<LogEntry> {
    let snapshots = discord.snapshots();
    let snapshot = snapshots.borrow();
    let me = snapshot.user_id.as_deref().unwrap_or_default();
    let server = message
        .guild_id
        .as_deref()
        .and_then(|guild| snapshot.servers.iter().find(|server| server.id == guild));
    super::open_channel::logs_here(server, &message.channel_id, message, me)
        .then(|| entry_of(kind, message))
}

/// What the log keeps of `message`.
fn entry_of(kind: LogKind, message: &Message) -> LogEntry {
    LogEntry {
        seq: 0,
        kind,
        ghost: false,
        at: crate::clock::now_ms(),
        sent: yapfast_discord::message::snowflake_ms(&message.id),
        guild: message.guild_id.clone(),
        channel: message.channel_id.clone(),
        message: message.id.clone(),
        author_id: message.author_id.clone(),
        author: message.author.clone(),
        content: message.content.clone(),
        before: None,
        files: message
            .attachments
            .iter()
            .map(|file| LoggedFile {
                name: file.name.clone(),
                url: file.url.to_string(),
                image: file.image,
                local: None,
                size: file.size.unwrap_or(0),
            })
            .collect(),
    }
}

/// Downloads `url` to `path`; its size, or none if it failed, when the
/// partial file goes.
async fn keep_file(discord: &Discord, url: &str, path: &std::path::Path, limit: u64) -> Option<u64> {
    let target = path.to_owned();
    let file = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(target.parent()?).ok()?;
        std::fs::File::create(&target).ok()
    })
    .await
    .ok()
    .flatten();
    let mut file = file?;
    match discord.download_into(url, &mut file, limit).await {
        Ok(size) => Some(size),
        Err(error) => {
            tracing::debug!(%error, "could not keep a logged attachment");
            drop(file);
            let path = path.to_owned();
            let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(path)).await;
            None
        }
    }
}

/// Deletes the kept copies of entries taken out.
fn remove_files(gone: Vec<Arc<LogEntry>>) {
    let paths: Vec<PathBuf> = gone
        .iter()
        .flat_map(|entry| &entry.files)
        .filter_map(|file| file.local.clone())
        .collect();
    if !paths.is_empty() {
        tokio::task::spawn_blocking(move || {
            for path in paths {
                let _ = std::fs::remove_file(path);
            }
        });
    }
}

/// A file name with nothing a path could read as a folder or a drive.
fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(80)
        .collect();
    if name.is_empty() || name.starts_with('.') {
        format!("file{name}")
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, mentions: &[&str]) -> Message {
        Message {
            id: id.into(),
            channel_id: "11".into(),
            author_id: "2".into(),
            author: "Bob".into(),
            content: "hey".into(),
            mentions: mentions.iter().map(|user| (*user).to_owned()).collect(),
            ..Message::default()
        }
    }

    /// A message that mentioned this account is known as a ghost ping
    /// when it goes, once; others, and its author's own mentions, aren't.
    #[test]
    fn a_deleted_mention_is_a_ghost_ping() {
        let mut log = Logbook::default();
        log.created(&message("5", &["1"]), "1", false);
        log.created(&message("6", &["3"]), "1", false);
        assert!(log.take_ping("11", "6").is_none(), "not this account");
        assert!(log.take_ping("12", "5").is_none(), "another channel's");
        assert_eq!(log.take_ping("11", "5").map(|ping| ping.id), Some("5".into()));
        assert!(log.take_ping("11", "5").is_none(), "once");
        let mut own = message("7", &["1"]);
        own.author_id = "1".into();
        log.created(&own, "1", false);
        assert!(log.take_ping("11", "7").is_none(), "one's own");
    }

    /// An entry keeps the message's text, author and attachments.
    #[test]
    fn an_entry_keeps_what_the_message_had() {
        let mut deleted = message("1420070400000", &[]);
        deleted.attachments.push(yapfast_discord::message::Attachment {
            name: "cat.png".into(),
            size: Some(10),
            url: "https://cdn.discordapp.com/cat.png".into(),
            image: true,
            dimensions: None,
            preview_url: None,
            view_url: None,
            still_url: None,
            video_url: None,
            audio: false,
            link_url: None,
            animated: false,
            shown: Default::default(),
            from_embed: false,
            spoiler: false,
            description: None,
        });
        let entry = entry_of(LogKind::Deleted, &deleted);
        assert_eq!((entry.content.as_str(), entry.author.as_str()), ("hey", "Bob"));
        assert_eq!(entry.files[0].size, 10);
        assert!(entry.files[0].image && entry.files[0].local.is_none());
    }

    #[test]
    fn a_kept_files_name_stays_in_its_folder() {
        assert_eq!(safe_name("cat.png"), "cat.png");
        assert_eq!(safe_name("../../evil.exe"), "file.._.._evil.exe");
        assert_eq!(safe_name("C:\\x.png"), "C__x.png");
        assert_eq!(safe_name(""), "file");
    }
}
