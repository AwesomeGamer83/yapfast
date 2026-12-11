//! The Message Logger window (MessageLoggerEnhanced's log, as Equicord's
//! modal has it): tabs for messages deleted, edited and the ghost pings
//! among the deleted, a filter, the order, and ways to take entries out,
//! picked by their boxes or with Shift and Ctrl as a file list does.
//!
//! The list is virtualized: only the rows near the viewport are built, each
//! a fixed height, so thousands of entries scroll as a dozen do. What the
//! tab and filter leave is worked out when they or the log change, not on
//! every frame.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    sync::Arc,
};

use iced::{
    Alignment, Element, Length, Task,
    widget::{Space, button, column, container, mouse_area, row, text},
};
use yapfast_core::{
    application::Action,
    chat::{LogEntry, LogKind, LogbookChange},
};

use crate::{
    app::{App, Message},
    controls::{self, Kind, action},
    ctx::Ctx,
    dialog::dialog,
    fonts::{BOLD, MEDIUM},
    form,
    pictures::Icon,
    widgets::{Rows, scroll_view},
};

/// The window's width, and each entry's row height.
const WIDTH: f32 = 720.0;
const ROW: f32 = 84.0;
/// How far past the viewport rows are built.
const MARGIN: f32 = 2.0 * ROW;
/// The filter's field.
pub const FILTER: &str = "message-logger-filter";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Deleted,
    Edited,
    Ghost,
}

#[derive(Default)]
pub struct Logger {
    pub open: bool,
    tab: Tab,
    filter: String,
    /// Oldest first; newest first is the default, as Equicord's.
    oldest_first: bool,
    /// The entries picked, by number, and the one a Shift-click runs from.
    picked: BTreeSet<u64>,
    anchor: Option<u64>,
    /// Clear All asked first.
    confirming: bool,
    scroll: (f32, f32),
    /// What the tab and filter leave, by place in the log, in order, and
    /// what it was worked out from.
    shown: RefCell<Shown>,
}

#[derive(Default)]
struct Shown {
    from: Option<(usize, usize, Tab, String, bool)>,
    places: Vec<u32>,
}

#[derive(Clone, Debug)]
pub enum Event {
    Open,
    Close,
    Tab(Tab),
    Filter(String),
    Sort,
    /// A click on an entry's row: picked alone, or with Ctrl toggled, or
    /// with Shift the run from the last one picked.
    Pick(u64),
    /// An entry's box.
    Toggle(u64),
    /// The box over the list: every shown entry picked, or none.
    PickAll,
    RemovePicked,
    ClearVisible,
    /// Clear All Logs: asked, then answered.
    ClearAll,
    ConfirmClear(bool),
    Scrolled(f32, f32),
}

fn scrolled(offset: f32, height: f32) -> Message {
    Message::Logger(Event::Scrolled(offset, height))
}

impl Logger {
    /// The shown entries' places in `log`, worked out again when the log,
    /// tab, filter or order changed since.
    fn places(&self, log: &Arc<[Arc<LogEntry>]>) -> std::cell::Ref<'_, [u32]> {
        let key = (
            Arc::as_ptr(log).cast::<()>() as usize,
            log.len(),
            self.tab,
            self.filter.clone(),
            self.oldest_first,
        );
        {
            let mut shown = self.shown.borrow_mut();
            if shown.from.as_ref() != Some(&key) {
                let words = self.filter.to_lowercase();
                let tab = self.tab;
                shown.places = log
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| in_tab(entry, tab) && matches(entry, &words))
                    .map(|(at, _)| at as u32)
                    .collect();
                if !self.oldest_first {
                    shown.places.reverse();
                }
                shown.from = Some(key);
            }
        }
        std::cell::Ref::map(self.shown.borrow(), |shown| shown.places.as_slice())
    }

    fn shown_seqs(&self, log: &Arc<[Arc<LogEntry>]>) -> Vec<u64> {
        self.places(log)
            .iter()
            .map(|&at| log[at as usize].seq)
            .collect()
    }
}

fn in_tab(entry: &LogEntry, tab: Tab) -> bool {
    match tab {
        Tab::Deleted => entry.kind == LogKind::Deleted,
        Tab::Edited => entry.kind == LogKind::Edited,
        Tab::Ghost => entry.kind == LogKind::Deleted && entry.ghost,
    }
}

/// Whether the filter's words, lowercased, are in an entry's text, its
/// earlier text, its author's name or its attachments' names.
fn matches(entry: &LogEntry, words: &str) -> bool {
    if words.is_empty() {
        return true;
    }
    let has = |hay: &str| hay.to_lowercase().contains(words);
    has(&entry.content)
        || has(&entry.author)
        || entry.before.as_deref().is_some_and(has)
        || entry.files.iter().any(|file| has(&file.name))
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let log = app.client.state().logbook.clone();
    let logger = &mut app.logger;
    match event {
        Event::Open => {
            logger.open = true;
            logger.confirming = false;
            app.client.dispatch(Action::Logbook(LogbookChange::Show));
            return Task::batch([app.sync(), iced::widget::operation::focus(FILTER)]);
        }
        Event::Close => {
            logger.open = false;
            logger.picked.clear();
            logger.anchor = None;
            logger.confirming = false;
        }
        Event::Tab(tab) => {
            logger.tab = tab;
            logger.picked.clear();
            logger.anchor = None;
        }
        Event::Filter(words) => logger.filter = words,
        Event::Sort => logger.oldest_first = !logger.oldest_first,
        Event::Toggle(seq) => {
            if !logger.picked.remove(&seq) {
                logger.picked.insert(seq);
            }
            logger.anchor = Some(seq);
        }
        Event::Pick(seq) => {
            let modifiers = app.modifiers;
            if modifiers.shift()
                && let Some(anchor) = logger.anchor
            {
                let shown = logger.shown_seqs(&log);
                let at = |seq| shown.iter().position(|each| *each == seq);
                if let (Some(from), Some(to)) = (at(anchor), at(seq)) {
                    let (from, to) = (from.min(to), from.max(to));
                    if !modifiers.command() {
                        logger.picked.clear();
                    }
                    logger.picked.extend(&shown[from..=to]);
                }
            } else if modifiers.command() {
                if !logger.picked.remove(&seq) {
                    logger.picked.insert(seq);
                }
                logger.anchor = Some(seq);
            } else {
                logger.picked.clear();
                logger.picked.insert(seq);
                logger.anchor = Some(seq);
            }
        }
        Event::PickAll => {
            let shown = logger.shown_seqs(&log);
            if shown.iter().all(|seq| logger.picked.contains(seq)) {
                logger.picked.clear();
            } else {
                logger.picked.extend(shown);
            }
        }
        Event::RemovePicked => {
            let picked: Vec<u64> = std::mem::take(&mut logger.picked).into_iter().collect();
            logger.anchor = None;
            if !picked.is_empty() {
                app.client.dispatch(Action::Logbook(LogbookChange::Remove(picked)));
            }
        }
        Event::ClearVisible => {
            let mut shown = logger.shown_seqs(&log);
            logger.picked.clear();
            logger.anchor = None;
            if !shown.is_empty() {
                shown.sort_unstable();
                app.client.dispatch(Action::Logbook(LogbookChange::Remove(shown)));
            }
        }
        Event::ClearAll => logger.confirming = true,
        Event::ConfirmClear(clear) => {
            logger.confirming = false;
            if clear {
                logger.picked.clear();
                logger.anchor = None;
                app.client.dispatch(Action::Logbook(LogbookChange::Clear));
            }
        }
        Event::Scrolled(offset, height) => logger.scroll = (offset, height),
    }
    app.sync()
}

pub fn view<'a>(logger: &'a Logger, cx: Ctx<'a>) -> Option<Element<'a, Message>> {
    if !logger.open {
        return None;
    }
    let theme = cx.look.theme;
    let log = &cx.state.logbook;
    let send = |event| Message::Logger(event);
    let tab = |label: &'a str, which: Tab| -> Element<'a, Message> {
        let on = logger.tab == which;
        let count = log.iter().filter(|entry| in_tab(entry, which)).count();
        action(
            theme,
            format!("{label} ({count})"),
            if on { Kind::Primary } else { Kind::Ghost },
            Some(send(Event::Tab(which))),
        )
        .into()
    };
    let tabs: Element<'a, Message> = row![
        tab("Deleted", Tab::Deleted),
        tab("Edited", Tab::Edited),
        tab("Ghost Pinged", Tab::Ghost),
    ]
    .spacing(6)
    .into();
    let filter = form::field(theme, FILTER, "Filter messages", &logger.filter)
        .on_input(|words| Message::Logger(Event::Filter(words)));
    let places = logger.places(log);
    let all_picked =
        !places.is_empty() && places.iter().all(|&at| logger.picked.contains(&log[at as usize].seq));
    let sort = if logger.oldest_first {
        "Sort Newest First"
    } else {
        "Sort Oldest First"
    };
    let picked = logger.picked.len();
    let mut tools = row![
        tick(cx, all_picked, send(Event::PickAll)),
        action(theme, sort, Kind::Plain, Some(send(Event::Sort))),
        Space::new().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if picked > 0 {
        tools = tools.push(action(
            theme,
            format!("Delete Selected ({picked})"),
            Kind::Danger,
            Some(send(Event::RemovePicked)),
        ));
    }
    tools = tools.push(action(
        theme,
        "Clear Visible Logs",
        Kind::Plain,
        (!places.is_empty()).then(|| send(Event::ClearVisible)),
    ));
    if logger.confirming {
        tools = tools
            .push(action(theme, "Cancel", Kind::Ghost, Some(send(Event::ConfirmClear(false)))))
            .push(action(
                theme,
                "Delete every entry?",
                Kind::Danger,
                Some(send(Event::ConfirmClear(true))),
            ));
    } else {
        tools = tools.push(action(
            theme,
            "Clear All Logs",
            Kind::Danger,
            (!log.is_empty()).then(|| send(Event::ClearAll)),
        ));
    }
    // Only the rows near the viewport, each at its place in the whole.
    let (offset, height) = logger.scroll;
    let mut rows = Rows::new(places.len() as f32 * ROW);
    let first = ((offset - MARGIN).max(0.0) / ROW) as usize;
    let last = (((offset + height.max(ROW * 8.0) + MARGIN) / ROW).ceil() as usize).min(places.len());
    for (index, &at) in places.iter().enumerate().take(last).skip(first) {
        let entry = &log[at as usize];
        rows.push(entry.seq, index as f32 * ROW, ROW, entry_row(cx, logger, entry));
    }
    let list: Element<'a, Message> = if places.is_empty() {
        container(
            text(if log.is_empty() {
                "Nothing logged yet."
            } else {
                "No entries here."
            })
            .size(14)
            .color(theme.muted),
        )
        .center(Length::Fill)
        .into()
    } else {
        scroll_view(rows)
            .on_vertical_viewport(scrolled)
            .height(Length::Fill)
            .style(crate::style::scrollbar(theme))
            .into()
    };
    drop(places);
    let body = column![
        cx.look.dialog_head("Message Logger", send(Event::Close)),
        tabs,
        filter,
        tools,
        container(list).height(520),
    ]
    .spacing(12)
    .padding(20);
    Some(dialog(theme, body.into(), WIDTH, send(Event::Close)))
}

/// A box, ticked or not.
fn tick<'a>(cx: Ctx<'a>, on: bool, press: Message) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let face = cx.look.glyph(
        if on { Icon::Check } else { Icon::Square },
        16,
        if on { theme.accent } else { theme.secondary },
    );
    button(face)
        .padding(2)
        .on_press(press)
        .style(controls::lit_style(None, theme.hover, 4.0))
        .into()
}

/// An entry: its box, its author and place and when, its text (an edit's
/// earlier text over it), and its attachments, kept copies first.
fn entry_row<'a>(cx: Ctx<'a>, logger: &'a Logger, entry: &'a LogEntry) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let picked = logger.picked.contains(&entry.seq);
    let place = place_name(cx, entry);
    let now = yapfast_core::clock::now_ms();
    let when = yapfast_core::clock::sent(entry.at / 1000, now / 1000, cx.layout.prefs.twelve_hour(), false);
    let mut head = row![
        text(entry.author.as_str()).size(15).font(BOLD).color(theme.text),
        text(place).size(13).color(theme.muted),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if entry.ghost {
        head = head.push(text("Ghost ping").size(12).font(MEDIUM).color(theme.danger));
    }
    head = head
        .push(Space::new().width(Length::Fill))
        .push(text(when).size(12).color(theme.muted));
    let one_line = |words: &'a str, ink| {
        text(words)
            .size(14)
            .color(ink)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill)
    };
    let mut lines = column![head].spacing(4);
    if let Some(before) = &entry.before {
        lines = lines.push(one_line(before.as_str(), theme.muted));
    }
    if !entry.content.is_empty() {
        lines = lines.push(one_line(entry.content.as_str(), theme.text));
    }
    if !entry.files.is_empty() {
        let mut files = row![].spacing(6).align_y(Alignment::Center);
        for file in entry.files.iter().take(6) {
            files = files.push(match (&file.local, file.image) {
                (Some(path), true) => iced::widget::image(iced::widget::image::Handle::from_path(path))
                    .width(28)
                    .height(28)
                    .content_fit(iced::ContentFit::Cover)
                    .into(),
                _ => Element::from(text(file.name.as_str()).size(12).color(theme.link)),
            });
        }
        lines = lines.push(files);
    }
    let ground = if picked { theme.active } else { theme.raised };
    let inside = row![tick(cx, picked, Message::Logger(Event::Toggle(entry.seq))), lines]
        .spacing(10)
        .align_y(Alignment::Start);
    let card = container(inside)
        .padding([8, 10])
        .height(ROW - 6.0)
        .width(Length::Fill)
        .clip(true)
        .style(move |_| crate::style::rounded(ground, 8));
    container(mouse_area(card).on_press(Message::Logger(Event::Pick(entry.seq))))
        .padding(iced::Padding { bottom: 6.0, ..iced::Padding::ZERO })
        .into()
}

/// Where it was: its channel's name with a `#`, or its DM's name.
fn place_name(cx: Ctx<'_>, entry: &LogEntry) -> String {
    let guild = entry.guild.as_deref().unwrap_or(yapfast_discord_private());
    let room = yapfast_core::discord::room_id(guild, &entry.channel);
    match cx.state.rooms.iter().find(|room_| room_.id == room) {
        Some(room) if room.direct => format!("in {}", room.name),
        Some(room) => format!("in #{}", room.name),
        None => String::new(),
    }
}

fn yapfast_discord_private() -> &'static str {
    "@me"
}

#[cfg(test)]
mod tests {
    use super::*;
    use yapfast_core::chat::LoggedFile;

    fn entry(seq: u64, kind: LogKind, ghost: bool, content: &str) -> Arc<LogEntry> {
        Arc::new(LogEntry {
            seq,
            kind,
            ghost,
            at: seq,
            sent: seq,
            guild: None,
            channel: "1".into(),
            message: seq.to_string(),
            author_id: "2".into(),
            author: "Bob".into(),
            content: content.into(),
            before: None,
            files: vec![LoggedFile {
                name: "cat.png".into(),
                url: String::new(),
                image: true,
                local: None,
                size: 0,
            }],
        })
    }

    /// Tabs, the filter and the order pick what shows, and the work is
    /// kept until one of them or the log changes.
    #[test]
    fn the_tab_filter_and_order_pick_the_entries_shown() {
        let log: Arc<[Arc<LogEntry>]> = vec![
            entry(0, LogKind::Deleted, false, "hello there"),
            entry(1, LogKind::Edited, false, "fixed"),
            entry(2, LogKind::Deleted, true, "@you HEY"),
        ]
        .into();
        let mut logger = Logger::default();
        assert_eq!(logger.shown_seqs(&log), [2, 0], "deleted, newest first");
        logger.oldest_first = true;
        assert_eq!(logger.shown_seqs(&log), [0, 2]);
        logger.tab = Tab::Ghost;
        assert_eq!(logger.shown_seqs(&log), [2]);
        logger.tab = Tab::Deleted;
        logger.filter = "hey".into();
        assert_eq!(logger.shown_seqs(&log), [2], "the filter ignores case");
        logger.filter = "cat.png".into();
        assert_eq!(logger.shown_seqs(&log), [0, 2], "and finds attachments");
        logger.tab = Tab::Edited;
        logger.filter.clear();
        assert_eq!(logger.shown_seqs(&log), [1]);
    }
}
