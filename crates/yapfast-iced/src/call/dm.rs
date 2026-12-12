//! A DM's call: the call's stage above the messages while this account is
//! in it, else who is in it and a way to join or answer (`call_invite`); a
//! call ringing in another conversation, over everything (`incoming_view`);
//! and the question before leaving one call for another (`switch_view`).

use std::time::Duration;

use iced::{
    Alignment, Border, Color, Element, Length, Padding,
    advanced::{Shell, renderer},
    widget::{Space, column, container, opaque, row, stack, text, tooltip},
    window,
};
use yapfast_core::chat::ChatRoom;

use super::{Event, ringing, stage::CONTROLS_HEIGHT, who_is_here};
use crate::{
    app::{App, Message},
    controls::{self, Kind, call_button, call_pill},
    dialog::dialog,
    fonts::BOLD,
    pictures::{Face, GroupIcon, Icon, room_group_icon},
    style::{card_shadow, fill, rounded},
    widgets::{At, Hooks, Inner, Renderer, Wrap},
};

/// A DM's call panel above its messages: the least it takes, in the call
/// or offering to join it, and its height offering to join until dragged.
const CALL_LEAST: f32 = 160.0;
/// The share of the room it takes by itself, unless dragged; and what's
/// left for the messages at its tallest.
const CALL_FIRST: f32 = 260.0;
const MESSAGES_LEAST: f32 = 120.0;
/// The grip along its bottom edge.
const GRIP: f32 = 7.0;
const INVITE: f32 = 210.0;
/// The pictures of who's in a call this account isn't in, as Discord's
/// client has them: this large, smaller only where the panel is too short
/// or narrow, and the space between two.
const FACE_LEAST: f32 = 16.0;
const FACE_MOST: f32 = 80.0;
const FACE_GAP: f32 = 16.0;
/// How far over the panel's foot the room they're in the middle of ends,
/// which has them a little above the panel's own middle.
const FACES_FOOT: f32 = 41.0;
/// How much of the room it takes beside the messages', more while a tile
/// shows large.
const SHARE: f32 = 0.8;
const SHARE_FOCUSED: f32 = 1.8;
/// The incoming call's card, and how far under the window's top it shows.
const INCOMING_WIDTH: f32 = 300.0;
/// About its height, which keeps it whole in the window as it's placed.
const INCOMING_HEIGHT: f32 = 290.0;

/// The open DM, where it has calls.
pub fn dm_call(app: &App) -> Option<&ChatRoom> {
    app.client
        .state()
        .selected_room()
        .filter(|room| room.direct && room.capabilities.dm_calls)
}

/// The DM's call shows above its messages: this account is in it,
/// someone else is, or it rings.
fn dm_call_shown(app: &App) -> Option<&ChatRoom> {
    dm_call(app).filter(|room| {
        crate::call::stage::voice_here(app) || !room.people.is_empty() || room.incoming
    })
}

/// The DM's call panel's height out of the room between the header
/// and the composer, `below_header` being all below the header. The room
/// is the composer's at one line, so the panel keeps its height while a
/// draft grows, as Discord's does, and the messages give way; only a
/// draft taller than the messages' room takes from the panel, so it never
/// pushes the composer out of the window.
pub fn dm_panel_height(app: &App, below_header: f32) -> f32 {
    let above = app.window.height - below_header;
    let room = (crate::composer::composer_rest_top(app) - above).max(0.0);
    let left = (crate::composer::composer_top(app) - above).max(0.0);
    let dragged = app.layout.dm_call_height;
    // Out of the call it's as tall as dragged, in it or out, else its own.
    if !crate::call::stage::voice_here(app) {
        return dragged.map_or(INVITE, |_| panel_beside_draft(room, left, dragged, false));
    }
    panel_beside_draft(room, left, dragged, app.call.focus.is_some())
}

/// The panel's height in the `room` above a one-line composer, with `left`
/// above the composer as it is now.
fn panel_beside_draft(room: f32, left: f32, dragged: Option<f32>, focused: bool) -> f32 {
    panel_fit(room, dragged, focused).min(left.max(CALL_LEAST))
}

/// The call panel's height in `room`: as dragged, between its least and
/// what leaves the messages theirs; else its share of the room.
fn panel_fit(room: f32, dragged: Option<f32>, focused: bool) -> f32 {
    let most = (room - MESSAGES_LEAST).max(CALL_LEAST);
    if let Some(dragged) = dragged {
        return dragged.clamp(CALL_LEAST, most);
    }
    let share = if focused { SHARE_FOCUSED } else { SHARE };
    (room * share / (1.0 + share)).max(CALL_FIRST).min(most)
}

#[cfg(test)]
mod panel_tests {
    use super::*;

    #[test]
    fn the_incoming_card_stays_in_the_window_as_it_changes_size() {
        let wide = iced::Size::new(1300.0, 890.0);
        assert_eq!(incoming_share(wide, iced::Point::new(500.0, 300.0)), (0.5, 0.5));
        assert_eq!(incoming_share(wide, iced::Point::new(-80.0, 5000.0)), (0.0, 1.0), "kept in");
        let tiny = iced::Size::new(200.0, 100.0);
        assert_eq!(incoming_share(tiny, iced::Point::new(40.0, 40.0)), (0.5, 0.5));
    }

    #[test]
    fn the_invitations_pictures_are_discords_size_where_they_fit() {
        let side = |width, height, people| face_side(iced::Size::new(width, height), people);
        assert_eq!(side(900.0, INVITE - GRIP, 3), FACE_MOST, "until dragged");
        assert_eq!(side(900.0, 700.0, 3), FACE_MOST, "no larger in a tall one");
        assert!(side(400.0, 700.0, 10) < 24.0, "ten still fit across");
        // Clear of the buttons however short the panel is.
        for height in (CALL_LEAST - GRIP) as u32..800 {
            let height = height as f32;
            let foot = (height - FACES_FOOT + side(900.0, height, 3)) / 2.0;
            assert!(foot <= height - CONTROLS_HEIGHT, "{height}");
        }
    }

    #[test]
    fn the_panel_keeps_its_height_while_a_draft_grows() {
        // 600 px above a one-line composer; a draft of a few lines takes
        // 100 px of it, then one of many lines 500.
        let rest = panel_beside_draft(600.0, 600.0, None, false);
        assert_eq!(panel_beside_draft(600.0, 500.0, None, false), rest, "the same");
        assert_eq!(panel_beside_draft(600.0, 500.0, Some(300.0), false), 300.0, "dragged");
        assert_eq!(panel_beside_draft(600.0, 100.0, Some(300.0), false), CALL_LEAST, "gives way last");
    }

    #[test]
    fn a_dragged_panel_keeps_its_height_within_bounds() {
        assert_eq!(panel_fit(900.0, Some(500.0), false), 500.0);
        assert_eq!(panel_fit(900.0, Some(5000.0), false), 900.0 - MESSAGES_LEAST);
        assert_eq!(panel_fit(900.0, Some(10.0), false), CALL_LEAST);
        assert_eq!(panel_fit(900.0, None, false), 900.0 * 0.8 / 1.8);
        assert_eq!(panel_fit(200.0, None, false), CALL_LEAST, "a short window");
    }
}

/// The DM's call above its messages, while it shows.
pub fn dm_call_view(app: &App) -> Option<Element<'_, Message>> {
    let room = dm_call_shown(app)?;
    let below_header = app.window.height - crate::header::HEIGHT - 1.0;
    let height = dm_panel_height(app, below_header);
    let in_call = crate::call::stage::voice_here(app);
    let body = if in_call {
        crate::call::stage::call_panel(app)
    } else {
        let width = crate::conversation::chat_right(app) - crate::conversation::chat_left(app);
        call_invite(app, room, iced::Size::new(width, height - GRIP))
    };
    let theme = &app.theme;
    let stage = theme.stage;
    // In the call or out, its bottom edge drags it taller or shorter, one
    // height for both; a double click puts it back.
    let held = app.call.panel_drag.is_some();
    let pill = if held { theme.accent } else { theme.muted };
    let grip = iced::widget::mouse_area(
        container(
            container(Space::new().width(36).height(3))
                .style(move |_| rounded(pill, 2.0)),
        )
        .width(Length::Fill)
        .height(GRIP - 1.0)
        .center_x(Length::Fill)
        .center_y(GRIP - 1.0)
        .style(move |_| fill(stage)),
    )
    .on_press(Message::Call(Event::PanelGrab))
    .on_double_click(Message::Call(Event::PanelReset))
    .interaction(iced::mouse::Interaction::ResizingVertically);
    Some(
        column![
            container(body)
                .width(Length::Fill)
                .height(height - GRIP)
                .style(move |_| fill(stage)),
            grip,
            controls::bar(theme.edge, Length::Fill, 1),
        ]
        .into(),
    )
}

/// How large the pictures of `people` are in an invitation of `size`: in
/// the middle of what's over [`FACES_FOOT`], clear of the buttons' row.
fn face_side(size: iced::Size, people: usize) -> f32 {
    let people = people.max(1) as f32;
    let tall = size.height + FACES_FOOT - 2.0 * CONTROLS_HEIGHT;
    let wide = (size.width - (people + 1.0) * FACE_GAP) / people;
    // Even, so its middle stays on a whole pixel as it's dragged.
    let side = (tall.min(wide) / 2.0).floor() * 2.0;
    side.clamp(FACE_LEAST, FACE_MOST)
}

/// A DM's call this account isn't in, in a panel of `size`, laid out as the
/// call is once in it: who is, in the middle, and at the foot, where the
/// call's controls are, a way to join it, or to answer it when it rings.
fn call_invite<'a>(app: &'a App, room: &'a ChatRoom, size: iced::Size) -> Element<'a, Message> {
    let theme = &app.theme;
    let tip = |of: Element<'a, Message>, words: &'a str| {
        tooltip(of, controls::tip(theme, words), tooltip::Position::Top).gap(6)
    };
    let side = face_side(size, room.people.len());
    let mut faces = row![].spacing(FACE_GAP);
    for person in &room.people {
        let face =
            app.ctx()
                .avatar(person.avatar.as_deref(), &person.name, side, side / 2.0, 1.0);
        faces = faces.push(tip(face, &person.name));
    }
    let incoming = room.incoming;
    let can_join = app.client.state().can_join_voice(&room.id);
    let answer = |icon, words, fill, accept: bool| {
        let can = can_join || !accept;
        let pill = call_pill(
            app.look().glyph(icon, 22, iced::Color::WHITE),
            fill,
            theme,
            can.then(|| Message::Call(Event::Answer(room.id.clone(), accept))),
        );
        tip(pill, words)
    };
    let buttons = row![
        incoming.then(|| answer(Icon::PhoneOff, "Decline", theme.danger, false)),
        answer(
            Icon::Phone,
            if incoming { "Accept" } else { "Join the call" },
            theme.live,
            true,
        ),
    ]
    .spacing(12);
    // The words over the call, where it has its own.
    let note = incoming.then(|| {
        let words = if room.people.is_empty() {
            "Incoming call.".to_owned()
        } else {
            format!("{} calling you.", who_is_here(&room.people))
        };
        container(text(words).size(14).color(theme.muted))
            .center_x(Length::Fill)
            .padding(Padding::from([16, 16]))
    });
    stack![
        container(faces).center(Length::Fill).padding(Padding {
            bottom: FACES_FOOT,
            ..Padding::ZERO
        }),
        container(
            container(buttons)
                .padding(Padding {
                    top: 8.0,
                    bottom: 16.0,
                    ..Padding::ZERO
                })
                .center_y(CONTROLS_HEIGHT),
        )
        .center_x(Length::Fill)
        .align_bottom(Length::Fill),
        note,
    ]
    .into()
}

/// A call ringing this account in a DM that isn't open, at the window's top
/// until it's answered or stops.
pub fn incoming_view(app: &App) -> Option<Element<'_, Message>> {
    let state = app.client.state();
    // The open DM's own call answers in its panel.
    let room = ringing(state).find(|room| state.selected.as_ref() != Some(&room.id))?;
    let theme = &app.theme;
    let detail = if room.person.is_some() || room.people.is_empty() {
        "Incoming call".to_owned()
    } else {
        format!("{} calling", who_is_here(&room.people))
    };
    // A ring that pulses while it rings.
    let ring = Pulse::new(
        container(
            app.ctx().face(
                Face::new(room.avatar.as_deref(), &room.name, 72.0)
                    .group(room_group_icon(room).as_ref().map(GroupIcon::as_face)),
            ),
        )
        .center(92),
        theme.live,
        3.0,
    );
    let answer = |accept: bool| Message::Call(Event::Answer(room.id.clone(), accept));
    let card = column![
        container(ring).center_x(Length::Fill),
        text(room.name.as_str())
            .size(18)
            .font(BOLD)
            .color(theme.text)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        text(detail)
            .size(15)
            .color(theme.secondary)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        container(
            row![
                call_button(
                    app.look().glyph(Icon::PhoneOff, 22, iced::Color::WHITE),
                    "Decline",
                    theme.danger,
                    theme,
                    Some(answer(false)),
                ),
                call_button(
                    app.look().glyph(Icon::Phone, 22, iced::Color::WHITE),
                    "Accept",
                    theme.live,
                    theme,
                    Some(answer(true)),
                ),
            ]
            .spacing(20)
        )
        .padding(Padding {
            top: 6.0,
            ..Padding::ZERO
        })
        .center_x(Length::Fill),
    ]
    .spacing(10)
    .padding(20);
    let (ground, edge) = (theme.raised, theme.edge);
    let border = theme.surface_border("dialog", 12.0, 1.0, edge);
    let shadow = theme.surface_shadow("dialog", card_shadow());
    let card = container(card)
        .width(INCOMING_WIDTH)
        .style(move |_| container::Style {
            background: Some(ground.into()),
            border,
            shadow,
            ..Default::default()
        });
    // Dragged anywhere in the window; a double click centres it again.
    // Inside `opaque`, which takes every press: outside it, the press never
    // reached the drag.
    let held = app.call.incoming_drag.is_some();
    let card = iced::widget::mouse_area(card)
        .on_press(Message::Call(Event::IncomingGrab))
        .on_double_click(Message::Call(Event::IncomingReset))
        .interaction(if held {
            iced::mouse::Interaction::Grabbing
        } else {
            iced::mouse::Interaction::Grab
        });
    let card = opaque(card);
    let corner = incoming_corner(app);
    Some(
        container(card)
            .padding(Padding {
                top: corner.y,
                left: corner.x,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    )
}

/// The room the incoming call's card has to move in a window of `window`.
fn incoming_room(window: iced::Size) -> iced::Size {
    iced::Size::new(
        (window.width - INCOMING_WIDTH).max(0.0),
        (window.height - INCOMING_HEIGHT).max(0.0),
    )
}

/// Where the incoming call's card's top left corner is: where it was
/// dragged, in the window as it is now, else the window's centre.
pub fn incoming_corner(app: &App) -> iced::Point {
    let (across, down) = app.layout.incoming_at.unwrap_or((0.5, 0.5));
    let room = incoming_room(app.window);
    iced::Point::new(
        (room.width * across.clamp(0.0, 1.0)).round(),
        (room.height * down.clamp(0.0, 1.0)).round(),
    )
}

/// A corner dragged to `corner` as shares of the room, kept in the window.
pub fn incoming_share(window: iced::Size, corner: iced::Point) -> (f32, f32) {
    let room = incoming_room(window);
    let share = |at: f32, room: f32| if room > 0.0 { (at / room).clamp(0.0, 1.0) } else { 0.5 };
    (share(corner.x, room.width), share(corner.y, room.height))
}

/// What switching calls asks, while it asks: to leave the call this
/// account is in for another, perhaps to watch someone's stream; and
/// whether it joins one (from none, to watch).
fn switch_prompt(app: &App) -> Option<(String, bool)> {
    let state = app.client.state();
    let id = state.switch_voice.as_ref()?;
    let voice = &state.voice;
    let room = state.rooms.iter().find(|room| &room.id == id);
    let target = room.map_or("the other channel", |room| room.name.as_str());
    let muted = if crate::call::stage::joins_muted(app) {
        " You'll join muted."
    } else {
        ""
    };
    let watch = state
        .pending_watch
        .as_ref()
        .filter(|(watched, _)| watched == id)
        .map(|(_, user)| {
            room.and_then(|room| room.people.iter().find(|person| &person.id == user))
                .map_or("someone", |person| person.name.as_str())
        });
    Some(match watch {
        Some(name) if !voice.active() => (format!("Join {target} to watch {name}'s stream?"), true),
        Some(name) => (
            format!(
                "You're already in {}. Leave it and join {target} to watch {name}'s stream?{muted}",
                voice.name
            ),
            false,
        ),
        None => (
            format!(
                "You're already in {}. Leave it and join {target}?{muted}",
                voice.name
            ),
            false,
        ),
    })
}

/// Switching voice channels asks first; Escape cancels and Enter confirms.
pub fn switch_view(app: &App) -> Option<Element<'_, Message>> {
    let (prompt, joins) = switch_prompt(app)?;
    let theme = &app.theme;
    let soft = theme.accent_soft;
    let badge = container(app.look().glyph(Icon::Volume, 20, theme.accent))
        .center(40)
        .style(move |_| rounded(soft, 20));
    let body = column![
        row![
            column![badge],
            column![
                text(if joins {
                    "Watch stream?"
                } else {
                    "Switch voice channel?"
                })
                .size(18)
                .font(BOLD)
                .color(theme.text),
                text(prompt).size(15).color(theme.secondary),
            ]
            .spacing(6)
            .width(Length::Fill),
        ]
        .spacing(14),
        row![
            Space::new().width(Length::Fill),
            Element::from(controls::action(
                theme,
                "Cancel",
                Kind::Ghost,
                Some(Message::Call(Event::Switch(false))),
            )),
            Element::from(controls::action(
                theme,
                if joins { "Join" } else { "Switch channel" },
                Kind::Primary,
                Some(Message::Call(Event::Switch(true))),
            )),
        ]
        .spacing(8),
    ]
    .spacing(18)
    .padding(20);
    let width = 420f32.min(app.window.width - 48.0);
    Some(dialog(
        theme,
        body.into(),
        width,
        Message::Call(Event::Switch(false)),
    ))
}

/// The call's layers over the window: the stage full screen, the
/// corner picture, a call ringing, the question before switching.
pub fn call_layers(app: &App) -> Vec<Element<'_, Message>> {
    let mut layers = Vec::new();
    if let Some(full) = crate::call::corner::stage_full_view(app) {
        layers.push(full);
    }
    if let Some(corner) = crate::call::corner::corner_view(app) {
        layers.push(corner);
    }
    if let Some(incoming) = incoming_view(app) {
        layers.push(incoming);
    }
    if let Some(switch) = switch_view(app) {
        layers.push(app.switch_popup(switch));
    }
    layers
}

/// A round ring of `color`, `width` px, under its child, its opacity
/// pulsing between 0.05 and 0.85 once a second (`0.45 + 0.4 × sin`), drawn
/// anew every [`PULSE_FRAME`] while it shows: a call ringing.
pub struct Pulse {
    color: Color,
    width: f32,
}

impl Pulse {
    pub fn new<'a>(
        child: impl Into<Element<'a, Message>>,
        color: Color,
        width: f32,
    ) -> Wrap<'a, Self, Message> {
        Wrap::new(child, Self { color, width })
    }
}

/// How often the ring is drawn anew: a fade over a second needs no more
/// than 30 frames a second, whatever the screen's rate.
const PULSE_FRAME: Duration = Duration::from_millis(33);

/// When it began, and the time of the frame being drawn.
#[derive(Default)]
pub struct PulseState {
    began: Option<std::time::Instant>,
    now: Option<std::time::Instant>,
}

/// The ring's opacity `elapsed` into its pulse.
pub fn pulse_opacity(elapsed: Duration) -> f32 {
    let degrees = elapsed.as_secs_f32() * 1000.0 * 0.36;
    0.45 + 0.4 * degrees.to_radians().sin()
}

impl Hooks<Message> for Pulse {
    type State = PulseState;

    fn update(
        &mut self,
        state: &mut PulseState,
        event: &iced::Event,
        _: At,
        shell: &mut Shell<'_, Message>,
        child: &mut Inner<'_, '_, Message>,
    ) {
        if let iced::Event::Window(window::Event::RedrawRequested(now)) = event {
            state.began.get_or_insert(*now);
            state.now = Some(*now);
            shell.request_redraw_at(*now + PULSE_FRAME);
        }
        child.update(shell);
    }

    fn draw(
        &self,
        state: &PulseState,
        renderer: &mut Renderer,
        at: At,
        child: &mut dyn FnMut(&mut Renderer),
    ) {
        use iced::advanced::Renderer as _;
        let elapsed = match (state.began, state.now) {
            (Some(began), Some(now)) => now.duration_since(began),
            _ => Duration::ZERO,
        };
        let bounds = at.bounds;
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: Color {
                        a: self.color.a * pulse_opacity(elapsed),
                        ..self.color
                    },
                    width: self.width,
                    radius: (bounds.width.min(bounds.height) / 2.0).into(),
                },
                ..Default::default()
            },
            Color::TRANSPARENT,
        );
        child(renderer);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ring_pulses_once_a_second() {
        use std::time::Duration;
        let at = |ms| super::pulse_opacity(Duration::from_millis(ms));
        assert!((at(0) - 0.45).abs() < 0.001);
        assert!((at(250) - 0.85).abs() < 0.001);
        assert!((at(750) - 0.05).abs() < 0.001);
        assert!((at(1000) - 0.45).abs() < 0.001);
    }
}
