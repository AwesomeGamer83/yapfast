//! The call: the dock's noise toggle, the device menus' volumes and a
//! device gone away, the share menu in a short window, its settings' rows
//! with their choices beside them, the application remembered for the
//! stream's audio, the microphone's level only while its menu shows, the
//! dock's channel line and who it lists once turned on, the call's hint
//! closed for good, a voice channel's Join, someone's volumes and menu from
//! their tile, a camera's tile before its first frame, the corner picture's
//! grip resizing it, the call's own order under its channel, and a tile
//! popped out into a window of its own.

use iced::{Point, Rectangle, Size};
use yapfast_core::{
    application::{Action, Navigation},
    noise::Suppressor,
    stream_worker::{Shareable, Source},
    voice,
};

use super::{interact, last, preview, shows};
use crate::{
    app::App,
    call::{Event, Popup},
};

/// In the preview's call in Lounge, its channel open: a click on it joins,
/// as Discord's does, and a second shows it.
fn in_call() -> (App, tempfile::TempDir, String) {
    let (mut app, folder) = preview();
    let room = "lounge".to_owned();
    app.client.dispatch(Action::SelectRoom(room.clone()));
    let _ = app.sync();
    assert!(app.client.state().voice.active(), "the preview joins");
    assert_ne!(app.client.state().selected.as_deref(), Some("lounge"));
    app.client.dispatch(Action::SelectRoom(room.clone()));
    let _ = app.sync();
    (app, folder, room)
}

/// Discord's client keeps the user's own mute apart from deafening: a
/// call joined deafened undeafens to the microphone its other preference
/// asks for, and deafening in a call leaves the mute as it was.
#[test]
fn undeafening_leaves_the_mute_as_it_was() {
    let call = |app: &App| {
        let voice = &app.client.state().voice;
        (voice.muted, voice.deafened)
    };
    let deafen = |app: &mut App| {
        let _ = app.update(crate::app::Message::Account(crate::account::Event::Deafen));
        let _ = app.sync();
    };
    for unmute in [true, false] {
        let (mut app, _folder) = preview();
        app.layout.deafen_on_join = true;
        app.layout.unmute_on_join = Some(unmute);
        app.client
            .dispatch(Action::Voice(voice::Command::Join("lounge".into())));
        // Once for the join, which deafens, and once for the deafening.
        let _ = app.sync();
        let _ = app.sync();
        assert_eq!(call(&app), (true, true), "joined deafened, and so muted");
        deafen(&mut app);
        assert_eq!(call(&app), (!unmute, false));
        deafen(&mut app);
        assert_eq!(call(&app), (true, true));
        deafen(&mut app);
        assert_eq!(call(&app), (!unmute, false), "and so each time");
    }
}

#[test]
fn push_to_talk_sounds_activate_and_deactivate_only_while_unmuted_in_ptt_call() {
    let (mut app, _folder, _room) = in_call();
    // Silence output so tests don't play audio on the host.
    app.layout.voice.sound_volume = Some(0);
    // Unmute the call.
    app.client
        .dispatch(Action::Voice(voice::Command::Mute(false)));
    let _ = app.sync();
    assert!(!app.client.state().voice.muted);

    // Voice activity mode: pressing PTT does not trigger PTT sound state.
    app.layout.voice.input_mode = crate::layout::InputMode::VoiceActivity;
    let _ = app.update(crate::app::Message::PushToTalk(true));
    assert!(!app.call.ptt_sounded);

    // Push-to-talk mode: pressing activates, releasing deactivates.
    app.layout.voice.input_mode = crate::layout::InputMode::PushToTalk;
    let _ = app.update(crate::app::Message::PushToTalk(true));
    assert!(app.call.ptt_sounded);
    let _ = app.update(crate::app::Message::PushToTalk(false));
    assert!(!app.call.ptt_sounded);

    // While muted, pressing PTT does not activate.
    app.client
        .dispatch(Action::Voice(voice::Command::Mute(true)));
    let _ = app.sync();
    let _ = app.update(crate::app::Message::PushToTalk(true));
    assert!(!app.call.ptt_sounded);
}

#[test]
fn the_docks_noise_toggle_turns_back_on_the_kind_last_used() {
    let (mut app, folder) = preview();
    let stored = || {
        crate::layout::Layout::read(folder.path())
            .voice
            .noise_suppression
    };
    // DeepFilterNet, as it comes, goes off and comes back.
    let _ = crate::call::update(&mut app, Event::Noise);
    assert_eq!(app.layout.voice.noise_suppression, Suppressor::Off);
    assert_eq!(stored(), Suppressor::Off, "saved");
    let _ = crate::call::update(&mut app, Event::Noise);
    assert_eq!(
        app.layout.voice.noise_suppression,
        Suppressor::DeepFilterNet
    );
    // RNNoise, picked in the input menu, is the one it brings back.
    let _ = crate::call::update(&mut app, Event::Suppressor(Suppressor::RNNoise));
    let _ = crate::call::update(&mut app, Event::Noise);
    assert_eq!(app.layout.voice.noise_suppression, Suppressor::Off);
    let _ = crate::call::update(&mut app, Event::Noise);
    assert_eq!(app.layout.voice.noise_suppression, Suppressor::RNNoise);
    assert_eq!(stored(), Suppressor::RNNoise);
    // Off picked there after RNNoise brings RNNoise back too.
    let _ = crate::call::update(&mut app, Event::Suppressor(Suppressor::Off));
    let _ = crate::call::update(&mut app, Event::Noise);
    assert_eq!(app.layout.voice.noise_suppression, Suppressor::RNNoise);
    let _ = crate::call::update(&mut app, Event::Suppressor(Suppressor::DeepFilterNet));
}

#[test]
fn a_chosen_device_that_went_away_shows_as_not_connected() {
    use crate::call::device_rows;
    let device = |id: &str, name: &str| voice::Device {
        id: id.into(),
        name: name.into(),
    };
    let both = [
        device("{speakers}", "Speakers"),
        device("{headphones}", "Headphones"),
    ];
    let (rows, index) = device_rows(&both, Some("{headphones}"));
    assert_eq!(rows, ["Speakers", "Headphones"]);
    assert_eq!(index, Some(1));
    // A device known by its name, as on PulseAudio, has it in its id.
    let (rows, index) = device_rows(&both[..1], Some("name:USB headset"));
    assert_eq!(rows, ["Speakers", "USB headset (not connected)"]);
    assert_eq!(index, Some(1));
    // The default entry's id names the default it had; it stays the default.
    let pulse = [
        device("name:default: Headset", "default: Headset"),
        device("name:Headset", "Headset"),
    ];
    let (rows, index) = device_rows(&pulse, Some("name:default: Built-in"));
    assert_eq!(rows, ["Default (Headset)", "Headset"]);
    assert_eq!(index, Some(0));
    assert_eq!(device_rows(&[], None), (vec![], None), "nothing to choose");
    assert_eq!(device_rows(&both, None).1, Some(0), "the default, first");
}

#[test]
fn call_volumes_play_while_dragged_and_are_remembered() {
    let (mut app, folder) = preview();
    // Other tests' windows play their volumes as they open.
    let _volumes = crate::layout::tests::hold_volumes();
    let stored = || crate::layout::Layout::read(folder.path()).voice;
    let _ = crate::call::update(&mut app, Event::DeviceVolume(true, 400, false));
    let _ = crate::call::update(&mut app, Event::DeviceVolume(false, 50, false));
    assert!((yapfast_core::volume::microphone() - 7.943).abs() < 1e-3);
    assert!((yapfast_core::volume::speakers() - 0.143).abs() < 1e-3);
    assert_eq!(
        stored().microphone_volume,
        None,
        "a drag's steps aren't saved"
    );
    let _ = crate::call::update(&mut app, Event::DeviceVolume(true, 400, true));
    let _ = crate::call::update(&mut app, Event::DeviceVolume(false, 50, true));
    assert_eq!(stored().microphone_volume, Some(400));
    assert_eq!(stored().speaker_volume, Some(50));
    // A new window plays at the volumes kept, and the defaults at none.
    crate::layout::Voice::default().play_volumes();
    assert_eq!(yapfast_core::volume::microphone(), 1.0);
    stored().play_volumes();
    assert!((yapfast_core::volume::microphone() - 7.943).abs() < 1e-3);
    assert!((yapfast_core::volume::speakers() - 0.143).abs() < 1e-3);
    crate::layout::Voice::default().play_volumes();
}

/// What a listing of the screens and windows says, as it comes.
fn listed(count: u64) -> Event {
    use crate::call::{Listing, ShareEvent};
    let listed = vec![Shareable {
        source: Source::Display(1),
        title: "Entire screen".into(),
        program: None,
    }];
    Event::Share(ShareEvent::Listed(
        count,
        std::sync::Arc::new(Listing(listed)),
    ))
}

#[test]
fn the_share_menu_waits_for_its_own_listing_and_a_cancel_drops_it() {
    use iced::keyboard::{Key, key};
    let (mut app, _folder, _) = in_call();
    // Escape while it's listed cancels it: what's listed after opens nothing.
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let first = app.call.share_listing.expect("listing");
    let _ = app.update(crate::app::Message::Key(
        Key::Named(key::Named::Escape),
        Default::default(),
    ));
    assert_eq!(app.call.share_listing, None, "Escape cancels it");
    let _ = crate::call::update(&mut app, listed(first));
    assert_eq!(app.call.popup, None, "nothing opens after the cancel");
    // A second click on Go Live cancels it too, and a third lists anew,
    // which the first listing's late answer doesn't open.
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    assert_eq!(app.call.share_listing, None);
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let third = app.call.share_listing.expect("listing again");
    let _ = crate::call::update(&mut app, listed(first));
    assert_eq!(app.call.popup, None, "an older listing's answer");
    // The input menu opened meanwhile stays.
    let _ = crate::call::update(&mut app, Event::Open(Popup::Input));
    let _ = crate::call::update(&mut app, listed(third));
    assert_eq!(app.call.popup, Some(Popup::Input));
    // Out of the call, its listing opens nothing.
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let fourth = app.call.share_listing.expect("listing");
    app.client
        .dispatch(Action::Voice(yapfast_core::voice::Command::Leave));
    let _ = app.sync();
    let _ = crate::call::update(&mut app, listed(fourth));
    assert_eq!(app.call.popup, None, "left the call meanwhile");
    // Its own answer, in the call, opens it.
    let (mut app, _folder, _) = in_call();
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let count = app.call.share_listing.expect("listing");
    let _ = crate::call::update(&mut app, listed(count));
    assert_eq!(app.call.popup, Some(Popup::Share));
}

#[test]
fn the_share_menu_fits_a_short_window_and_keeps_its_button() {
    use crate::call::{Listing, ShareEvent};
    let (mut app, _folder, _) = in_call();
    app.shell.frame = Size::new(800.0, 560.0);
    crate::window_bar::fit_window(&mut app);
    // More than the window is tall: a screen, twelve windows, four cameras.
    let mut listed = vec![Shareable {
        source: Source::Display(1),
        title: "Entire screen".into(),
        program: None,
    }];
    listed.extend((0..12).map(|index| Shareable {
        source: Source::Window(index),
        title: format!("Window {index}"),
        program: None,
    }));
    listed.extend((0..4).map(|index| Shareable {
        source: Source::Camera(format!("camera{index}")),
        title: format!("Camera {index}"),
        program: None,
    }));
    // Opened from the share button near the window's foot.
    app.call.spot.set(Rectangle::new(
        Point::new(500.0, 500.0),
        Size::new(52.0, 52.0),
    ));
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let count = app.call.share_listing.expect("listing");
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Listed(
            count,
            std::sync::Arc::new(Listing(listed)),
        )),
    );
    assert_eq!(app.call.popup, Some(Popup::Share));
    let mut go = None;
    interact(&mut app, |ui| {
        let at = last(ui, "Go Live");
        go = Some(at);
        assert!(at.y < 560.0 - 8.0, "Go Live is in view, at {at:?}");
        // The settings' rows stay in view with it, over the sources,
        // which scroll.
        assert!(last(ui, "Audio").y < at.y && last(ui, "Higher quality").y < at.y);
        let screen = ui.find("Entire screen").expect("the screen");
        ui.point_at(screen.visible_bounds().expect("in view").center());
        ui.simulate(crate::widgets::swipe(-240.0));
        ui.click("Window 1").expect("a window to pick");
    });
    assert_eq!(
        app.call.share.as_ref().and_then(|share| share.pick),
        Some(2)
    );

    // Window 1 and the screen have the same numeric ID. A picture is applied
    // only to its source kind and only to the listing that requested it.
    for preview_count in [count + 1, count] {
        let _ = crate::call::update(
            &mut app,
            Event::Share(ShareEvent::Picture(
                preview_count,
                Source::Window(1),
                crate::call::popups::share::SourcePreview {
                    handle: iced::advanced::image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255]),
                    width: 1,
                    height: 1,
                },
            )),
        );
        let share = app.call.share.as_ref().expect("share menu");
        assert!(share.screens[0].1.is_none());
        assert_eq!(share.windows[1].1.is_some(), preview_count == count);
    }
}

/// The share menu open over a window `size` large from the share button
/// at `spot`, with `listed` to share; `applications` as on Windows, where
/// the stream's audio can be one application's.
fn share_menu(
    size: Size,
    spot: Point,
    listed: Vec<Shareable>,
    applications: bool,
) -> (App, tempfile::TempDir) {
    let (mut app, folder, _) = in_call();
    open_share_menu(&mut app, size, spot, listed, applications);
    (app, folder)
}

fn open_share_menu(
    app: &mut App,
    size: Size,
    spot: Point,
    listed: Vec<Shareable>,
    applications: bool,
) {
    app.shell.frame = size;
    crate::window_bar::fit_window(app);
    app.call
        .spot
        .set(Rectangle::new(spot, Size::new(52.0, 52.0)));
    let _ = crate::call::update(app, Event::Close);
    let _ = crate::call::update(app, Event::Open(Popup::Share));
    let count = app.call.share_listing.expect("listing");
    let listing = crate::call::Listing(listed);
    let _ = crate::call::popups::share::list(app, count, &listing, applications);
    assert_eq!(app.call.popup, Some(Popup::Share));
}

/// A screen, `windows` windows, each of a program of its own
/// (`app<index>.exe`), and a camera.
fn sources(windows: u64) -> Vec<Shareable> {
    let mut listed = vec![Shareable {
        source: Source::Display(1),
        title: "Entire screen".into(),
        program: None,
    }];
    listed.extend((0..windows).map(|index| Shareable {
        source: Source::Window(index),
        title: format!("Window {index}"),
        program: Some(format!("app{index}.exe")),
    }));
    listed.push(Shareable {
        source: Source::Camera("camera".into()),
        title: "Camera".into(),
        program: None,
    });
    listed
}

/// The pointer moved onto the text reading `text`.
fn point_at(app: &mut App, text: &str) {
    interact(app, |ui| {
        let at = last(ui, text);
        ui.point_at(at);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: at,
        })]);
    });
}

/// Where the texts reading each of `texts` are, in view.
fn places(app: &App, texts: &[&str]) -> Vec<Point> {
    use iced_test::Simulator;
    let mut ui = Simulator::with_size(iced::Settings::default(), app.shell.frame, app.view());
    texts.iter().map(|text| last(&mut ui, text)).collect()
}

/// A click on the last text reading `text`: a choice beside the menu,
/// which is drawn after it.
fn click_last(app: &mut App, text: &str) {
    interact(app, |ui| {
        let at = last(ui, text);
        ui.point_at(at);
        ui.simulate(iced_test::simulator::click());
    });
}

fn side(app: &App) -> Option<crate::call::popups::share::Setting> {
    app.call.share.as_ref().and_then(|share| share.side)
}

#[test]
fn the_share_menus_settings_are_rows_that_open_their_choices_beside_them() {
    use crate::call::{ShareEvent, popups::share::Setting};
    use iced::keyboard::{Key, key};
    let spot = Point::new(300.0, 640.0);
    let (mut app, _folder) = share_menu(Size::new(1200.0, 720.0), spot, sources(3), false);
    assert!(shows(&app, "Quality preset for the GPU encoder"));
    interact(&mut app, |ui| {
        ui.click("Higher quality").expect("GPU quality");
    });
    app.layout.voice.gpu_encoding = Some(false);
    assert!(shows(&app, "Sharper, at twice the CPU"));
    interact(&mut app, |ui| {
        ui.click("Higher quality").expect("CPU quality");
    });
    let quality = app.call.share.as_ref().unwrap().quality;
    assert!(quality.gpu_high_quality && quality.high_quality);
    assert!(app.call.share.as_ref().unwrap().side.is_none());
    // Each setting is one row that names what's chosen, and none of the
    // choices show.
    for shown in [
        "Audio",
        "All applications",
        "Resolution",
        "1080p",
        "Frame rate",
        "30 fps",
        "Higher quality",
        "Go Live",
    ] {
        assert!(shows(&app, shown), "{shown}");
    }
    for hidden in [
        "No audio", "480p", "720p", "1440p", "Source", "15 fps", "60 fps",
    ] {
        assert!(!super::present(&app, hidden), "{hidden}");
    }
    // The resolution list opens to the right and shifts up to fit the
    // window. Nothing in the menu moves.
    let parts = [
        "Entire screen",
        "Audio",
        "Resolution",
        "Frame rate",
        "Higher quality",
        "Go Live",
    ];
    let closed = places(&app, &parts);
    let right = spot.x - 6.0 + 496.0;
    point_at(&mut app, "Resolution");
    assert_eq!(side(&app), Some(Setting::Resolution));
    assert_eq!(places(&app, &parts), closed, "the menu stays as it was");
    let choices = places(&app, &["480p", "Source", "Resolution"]);
    assert!(choices[0].x > right, "beside the menu: {choices:?}");
    assert!(choices[0].y <= choices[2].y + 3.0, "{choices:?}");
    assert!(choices[1].y > choices[0].y && choices[1].y < 720.0);
    // Another row's take their place: one list at a time.
    point_at(&mut app, "Frame rate");
    assert_eq!(side(&app), Some(Setting::FrameRate));
    assert!(!super::present(&app, "720p"));
    assert_eq!(places(&app, &parts), closed);
    let choices = places(&app, &["15 fps", "Frame rate"]);
    assert!(choices[0].x > right && (choices[0].y - choices[1].y).abs() < 3.0);
    // A choice is taken and its list closes; the row names it.
    interact(&mut app, |ui| {
        ui.click("60 fps").expect("a frame rate");
    });
    let share = app.call.share.as_ref().expect("the menu stays");
    assert_eq!((share.quality.fps, share.side), (60, None));
    assert!(shows(&app, "60 fps") && !super::present(&app, "15 fps"));
    assert_eq!(places(&app, &parts), closed);
    // A click on a row opens its choices too.
    interact(&mut app, |ui| {
        ui.click("Resolution").expect("the row");
    });
    assert_eq!(side(&app), Some(Setting::Resolution));
    interact(&mut app, |ui| {
        ui.click("Source").expect("a resolution");
    });
    let share = app.call.share.as_ref().expect("the menu stays");
    assert_eq!(share.quality.resolution, voice::Resolution::Source);
    assert_eq!(share.side, None);
    // The audio's choices: here, without an application's.
    point_at(&mut app, "Audio");
    assert_eq!(side(&app), Some(Setting::Audio));
    assert!(shows(&app, "No audio") && shows(&app, "Excludes Yapfast's own audio"));
    assert!(!super::present(&app, "Changes apply immediately"));
    // The pointer on a row without choices closes them, as picking what
    // to share does.
    point_at(&mut app, "Higher quality");
    assert_eq!(side(&app), None);
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Side(Some(Setting::Audio))),
    );
    // Under the sliders, the windows scroll into view.
    interact(&mut app, |ui| {
        let screen = ui.find("Entire screen").expect("the screen");
        ui.point_at(screen.visible_bounds().expect("in view").center());
        ui.simulate(crate::widgets::swipe(-240.0));
        ui.click("Window 1").expect("a window to share");
    });
    let share = app.call.share.as_ref().expect("the menu stays");
    assert_eq!((share.pick, share.side), (Some(2), None));
    // Escape closes the choices, then the menu.
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Side(Some(Setting::Audio))),
    );
    let escape = crate::app::Message::Key(Key::Named(key::Named::Escape), Default::default());
    let _ = app.update(escape.clone());
    assert_eq!(side(&app), None);
    assert_eq!(app.call.popup, Some(Popup::Share));
    let _ = app.update(escape);
    assert_eq!(app.call.popup, None);

    // Without room on the right the choices open on the left, the menu
    // where it was.
    let spot = Point::new(900.0, 640.0);
    open_share_menu(&mut app, Size::new(1200.0, 720.0), spot, sources(3), false);
    let closed = places(&app, &parts);
    point_at(&mut app, "Frame rate");
    assert_eq!(places(&app, &parts), closed);
    let left = 1200.0 - 8.0 - 496.0;
    let choices = places(&app, &["15 fps", "Frame rate"]);
    assert!(
        choices[0].x < left,
        "left of the menu: {choices:?} {closed:?}"
    );
    assert!((choices[0].y - choices[1].y).abs() < 3.0);
}

/// A theme that dashes the menus' outlines lays the outline over the
/// panel: a setting's choices still open level with its row.
#[test]
fn the_share_menus_choices_open_beside_their_row_under_a_themes_outline() {
    use crate::call::{ShareEvent, popups::share::Setting};
    let (mut app, _folder) = super::themed(
        serde_json::json!({ "shape": { "borders": { "menu": "dashed" } } }),
        &[],
    );
    assert!(app.ctx().look.theme.outline("menu").is_some());
    app.client.dispatch(Action::SelectRoom("lounge".into()));
    let _ = app.sync();
    assert!(app.client.state().voice.active(), "the preview joins");
    let spot = Point::new(300.0, 640.0);
    open_share_menu(&mut app, Size::new(1200.0, 720.0), spot, sources(3), false);
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Side(Some(Setting::FrameRate))),
    );
    let choices = places(&app, &["15 fps", "Frame rate"]);
    assert!(choices[0].x > spot.x - 6.0 + 496.0, "{choices:?}");
    assert!((choices[0].y - choices[1].y).abs() < 3.0, "{choices:?}");
}

#[test]
fn the_share_menus_audio_is_an_application_picked_beside_its_row() {
    use crate::call::{ShareEvent, popups::share::Setting};
    let size = Size::new(1200.0, 720.0);
    let spot = Point::new(300.0, 640.0);
    // Where the audio can be one application's, its windows follow the
    // two choices there always are.
    let (mut app, _folder) = share_menu(size, spot, sources(3), true);
    point_at(&mut app, "Audio");
    click_last(&mut app, "Window 1");
    assert_eq!(
        app.call.share.as_ref().and_then(|share| share.pick),
        Some(0),
        "its row beside the menu, not its card"
    );
    assert_eq!(
        app.client.state().voice.stream_audio,
        voice::StreamAudio::Window(1)
    );
    assert_eq!(side(&app), None);
    let named = places(&app, &["Audio", "Window 1"]);
    assert!((named[0].y - named[1].y).abs() < 3.0, "its row names it");
    // More windows than fit: the list scrolls inside the window, and the
    // menu stays where it was.
    let parts = ["Entire screen", "Audio", "Go Live"];
    open_share_menu(&mut app, size, spot, sources(40), true);
    let closed = places(&app, &parts);
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Side(Some(Setting::Audio))),
    );
    assert_eq!(places(&app, &parts), closed);
    assert!(shows(&app, "No audio"));
    assert!(!shows(&app, "Window 39"), "the last is scrolled to");
}

#[test]
fn an_application_chosen_for_the_audio_is_found_again_or_everything_is_shared() {
    let size = Size::new(1200.0, 720.0);
    let spot = Point::new(300.0, 640.0);
    let remembered = |app: &mut App, audio| {
        super::change(app, |state| {
            state.voice.stream_audio = audio;
            state.voice.stream_app = Some("app2.exe".into());
        });
    };
    let audio = |app: &App| app.client.state().voice.stream_audio;
    let named = |app: &App, title: &str| {
        let named = places(app, &["Audio", title]);
        (named[0].y - named[1].y).abs() < 3.0
    };
    // As a new start has it: the application by its program, everything
    // shared until a window of it is listed.
    let (mut app, _folder, _) = in_call();
    remembered(&mut app, voice::StreamAudio::All);
    open_share_menu(&mut app, size, spot, sources(4), true);
    assert_eq!(audio(&app), voice::StreamAudio::Window(2));
    assert!(named(&app, "Window 2"));
    // Not running: everything is shared, and it's still the one looked
    // for the next time.
    remembered(&mut app, voice::StreamAudio::All);
    open_share_menu(&mut app, size, spot, sources(2), true);
    assert_eq!(audio(&app), voice::StreamAudio::All);
    assert!(named(&app, "All applications"));
    assert_eq!(
        app.client.state().voice.stream_app.as_deref(),
        Some("app2.exe")
    );
    // Its window closed since it was chosen: another of its windows is
    // taken, and without one the menu says it's gone.
    remembered(&mut app, voice::StreamAudio::Window(77));
    let mut listed = sources(2);
    listed.push(Shareable {
        source: Source::Window(9),
        title: "Second window".into(),
        program: Some("app2.exe".into()),
    });
    open_share_menu(&mut app, size, spot, listed, true);
    assert_eq!(audio(&app), voice::StreamAudio::Window(9));
    remembered(&mut app, voice::StreamAudio::Window(77));
    open_share_menu(&mut app, size, spot, sources(2), true);
    assert_eq!(audio(&app), voice::StreamAudio::Window(77));
    assert!(named(&app, "Unavailable application"));
    // A window of it chosen and still open stays the choice.
    remembered(&mut app, voice::StreamAudio::Window(9));
    let mut listed = sources(3);
    listed.push(Shareable {
        source: Source::Window(9),
        title: "Second window".into(),
        program: Some("app2.exe".into()),
    });
    open_share_menu(&mut app, size, spot, listed, true);
    assert_eq!(audio(&app), voice::StreamAudio::Window(9));
    // A live stream's audio isn't changed by opening the menu.
    remembered(&mut app, voice::StreamAudio::All);
    super::change(&mut app, |state| {
        state.voice.sharing = Some(voice::Sharing {
            phase: voice::SharePhase::Live,
            gpu_encoding_fallback: false,
            frames: std::sync::Arc::new(yapfast_core::frames::Frames::create(16, 16).unwrap()),
            viewers: vec![],
        });
    });
    open_share_menu(&mut app, size, spot, sources(4), true);
    assert_eq!(audio(&app), voice::StreamAudio::All);
}

#[test]
fn the_input_menu_measures_the_microphone_only_while_it_shows() {
    let (mut app, _folder) = preview();
    assert!(!crate::call::metering(&app));
    let _ = crate::call::update(&mut app, Event::Open(Popup::Input));
    assert!(crate::call::metering(&app), "the level shows");
    assert!(shows(&app, "INPUT LEVEL"));
    assert!(shows(&app, "Input Device"));
    let _ = crate::call::update(&mut app, Event::Close);
    assert!(!crate::call::metering(&app));
    let _ = crate::call::update(&mut app, Event::Open(Popup::Output));
    assert!(
        !crate::call::metering(&app),
        "the speakers' menu has no level"
    );
    assert!(shows(&app, "Output Volume"));
}

#[test]
fn right_clicking_the_soundboard_opens_its_volume_alone() {
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        state.discord_linked = true;
        state.soundboard_volume = 100.0;
    });
    // Discord's output menu has no soundboard slider.
    let _ = app.update(crate::app::Message::Call(Event::Open(Popup::Output)));
    assert!(!shows(&app, "Soundboard volume"));

    let _ = app.update(crate::app::Message::Call(Event::Open(
        Popup::SoundboardVolume,
    )));
    assert!(shows(&app, "Soundboard volume"));
    assert!(!shows(&app, "Output Volume"));
    let _ = app.update(crate::app::Message::Call(Event::SoundboardVolume(
        37, false,
    )));
    assert!(shows(&app, "37%"));
    let _ = app.update(crate::app::Message::Call(Event::SoundboardVolume(
        100, true,
    )));
    assert_eq!(app.call.soundboard_volume, None);
    assert!(!shows(&app, "37%"));
    let _ = app.update(crate::app::Message::Call(Event::SoundboardVolume(
        45, false,
    )));
    assert!(shows(&app, "45%"));
    let _ = app.update(crate::app::Message::Call(Event::Close));
    assert_eq!(app.call.soundboard_volume, None);
}

#[test]
fn clicking_the_docks_channel_line_opens_the_call() {
    let (mut app, _folder, room) = in_call();
    app.client
        .dispatch(Action::Navigate(Navigation::DirectMessages));
    let _ = app.sync();
    assert_ne!(app.client.state().selected.as_deref(), Some(room.as_str()));
    assert!(shows(&app, "Preview voice"));
    interact(&mut app, |ui| {
        let line = super::starting(ui, "Lounge").expect("the dock's line");
        ui.point_at(line);
        ui.simulate(iced_test::simulator::click());
    });
    assert_eq!(app.client.state().selected.as_deref(), Some(room.as_str()));
    assert!(
        shows(&app, &crate::call::stage::voice_description(&app)),
        "the call shows"
    );
}

#[test]
fn the_calls_stays_connected_hint_closes_for_good() {
    let (mut app, folder, _) = in_call();
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bob".into();
        bob.local = false;
        state.voice.participants.push(bob);
    });
    let hint = "Voice stays connected while you browse other conversations.";
    assert_eq!(crate::call::stage::voice_description(&app), hint);
    assert!(shows(&app, hint));
    // Its close button sits just after it.
    interact(&mut app, |ui| {
        let words = ui.find(hint).expect("the hint");
        let bounds = words.visible_bounds().expect("in view");
        ui.point_at(Point::new(
            bounds.x + bounds.width + 14.0,
            bounds.center_y(),
        ));
        ui.simulate(iced_test::simulator::click());
    });
    assert!(app.layout.hide_voice_hint);
    assert!(!super::present(&app, hint));
    assert!(
        crate::layout::Layout::read(folder.path()).hide_voice_hint,
        "kept for the next start"
    );
    // The call's other lines still show.
    super::change(&mut app, |state| {
        state.voice.participants.truncate(1);
    });
    let alone = crate::call::stage::voice_description(&app);
    assert!(alone.starts_with("You're here alone."), "{alone}");
    assert!(shows(&app, &alone));
}

#[test]
fn the_dock_lists_whos_in_the_call_once_turned_on_and_opens_their_menu() {
    let (mut app, _folder, room) = in_call();
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bobbington".into();
        bob.local = false;
        bob.muted = false;
        bob.speaking = true;
        state.voice.participants.push(bob);
    });
    // Away from the channel, nothing lists them unless the dock's list
    // is turned on.
    app.client
        .dispatch(Action::Navigate(Navigation::DirectMessages));
    let _ = app.sync();
    assert_ne!(app.client.state().selected.as_deref(), Some(room.as_str()));
    assert!(!app.layout.dock_people, "off by default");
    assert!(!super::present(&app, "Bobbington"));
    app.layout.dock_people = true;
    assert!(shows(&app, "Bobbington"));
    interact(&mut app, |ui| super::right_click(ui, "Bobbington"));
    let volumes = app.win.menu.as_ref().and_then(|menu| menu.volumes.as_ref());
    assert_eq!(
        volumes.map(|volumes| volumes.name.as_str()),
        Some("Bobbington")
    );
    // Nine others: the first eight, and how many more (this account
    // isn't counted).
    super::change(&mut app, |state| {
        let bob = state.voice.participants[1].clone();
        for n in 0..8 {
            let mut more = bob.clone();
            more.id = format!("preview-more-{n}");
            more.person = format!("more-{n}");
            more.user = format!("Guest {n}");
            state.voice.participants.push(more);
        }
    });
    app.win.menu = None;
    assert!(shows(&app, "Guest 6"));
    assert!(!super::present(&app, "Guest 7"));
    assert!(shows(&app, "and 1 more"));
    let _ = crate::call::update(&mut app, Event::Leave);
    let _ = app.sync();
    assert!(!super::present(&app, "Bobbington"), "gone with the call");
}

#[test]
fn a_voice_channel_this_account_isnt_in_offers_to_join() {
    let (mut app, _folder, _) = in_call();
    let _ = crate::call::update(&mut app, Event::Leave);
    let _ = app.sync();
    assert!(!app.client.state().voice.active());
    assert!(shows(&app, "Join voice"));
    let description = crate::call::stage::voice_description(&app);
    assert!(description.contains("Join and hang out."), "{description}");
    assert!(shows(&app, &description));
}

#[test]
fn someones_tile_right_clicked_sets_their_volume_and_keeps_it() {
    let (mut app, folder, room) = in_call();
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bob".into();
        bob.local = false;
        state.voice.participants.push(bob);
    });
    // One's own tile has nothing to set in the preview.
    let you = app.client.state().voice.participants[0].person.clone();
    let _ = crate::call::update(
        &mut app,
        Event::Person(room.clone(), you, Point::new(400.0, 300.0)),
    );
    assert!(app.win.menu.is_none());
    let _ = crate::call::update(
        &mut app,
        Event::Person(room, "bob".into(), Point::new(400.0, 300.0)),
    );
    let volumes = app.win.menu.as_ref().and_then(|menu| menu.volumes.as_ref());
    assert_eq!(volumes.map(|volumes| volumes.name.as_str()), Some("Bob"));
    assert!(shows(&app, "User volume"));
    assert!(!shows(&app, "Stream volume"), "Bob isn't streaming");
    let gain = || yapfast_core::volume::get(yapfast_core::volume::Kind::Voice, "bob");
    let _ = crate::call::update(&mut app, Event::Volume(false, 50, false));
    let halved = gain();
    assert!(halved < 1.0, "plays quieter while dragged: {halved}");
    let stored = || crate::layout::Layout::read(folder.path()).voice.volumes;
    assert!(stored().is_empty(), "a drag's steps aren't saved");
    let _ = crate::call::update(&mut app, Event::Volume(false, 400, true));
    assert!((gain() - 7.943).abs() < 1e-3);
    assert_eq!(stored().get("bob"), Some(&gain()));
    // Back at its default it's forgotten.
    let default = yapfast_core::volume::to_slider(yapfast_core::volume::Kind::Voice.default_gain());
    let _ = crate::call::update(&mut app, Event::Volume(false, default.round() as u32, true));
    assert!(stored().is_empty());
}

#[test]
fn the_signal_opens_the_connections_details_with_their_tabs() {
    use crate::call::{LinkEvent, LinkTab};
    let (mut app, _folder, _) = in_call();
    assert!(
        !crate::call::details::link_measured(app.ctx()),
        "the preview doesn't measure"
    );
    let stats = voice::LinkStats {
        pings: vec![40, 80],
        loss: Some(1.5),
        privacy_code: Some("123456789012345678901234567890".into()),
        stream: Some(voice::StreamStats {
            engine: "h264_nvenc".into(),
            codec: "H264".into(),
            captured: "2560×1440 screen".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            target_kbps: 4000,
            sent_kbps: 3812,
            keyframe_requests: 2,
            packets: 1000,
            resent: 5,
        }),
        watching: Some(voice::WatchStats {
            decoder: "dav1d".into(),
            codec: "AV1".into(),
            width: 1280,
            height: 720,
            fps: 30,
            received_kbps: 2500,
            packets: 4000,
            lost: 8,
            repaired: 31,
            keyframe_requests: 1,
            dropped: 0,
        }),
    };
    app.client.app.state.voice.link = Some(voice::Link::new(move || stats.clone()));
    let _ = app.sync();
    assert!(crate::call::details::link_measured(app.ctx()));
    // The pointer on the signal reads the ping for its tooltip.
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::Pointed(true)));
    assert!(app.call.details.stats.is_some());
    let _ = crate::call::update(&mut app, Event::Open(Popup::Link));
    for words in [
        "Average ping:",
        "60 ms",
        "Last ping:",
        "80 ms",
        "1.5%",
        "100 ms",
        "50 ms",
        "Connection",
        "Secure connection",
    ] {
        assert!(shows(&app, words), "{words}");
    }
    assert!(!shows(&app, "Privacy"), "alone, no code to compare");
    // Someone else joins to compare it with.
    let voice = &mut app.client.app.state.voice;
    let mut other = voice.participants[0].clone();
    other.id = "other".into();
    voice.participants.push(other);
    let _ = app.sync();
    interact(&mut app, |ui| {
        ui.click("Privacy").expect("the privacy tab");
    });
    assert_eq!(app.call.details.tab, LinkTab::Privacy);
    assert!(shows(&app, "Voice Privacy Code"));
    assert!(shows(&app, "67890"));
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::Copy));
    assert!(shows(&app, "Copied"));
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::CopiedDone));
    assert!(shows(&app, "Copy"));
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::Tab(LinkTab::Stream)));
    for words in [
        "Sharing",
        "NVENC on the GPU",
        "H264",
        "2560×1440 screen",
        "1920×1080 at 60 fps",
        "3.8 Mbit/s",
        "4.0 Mbit/s",
        "5 (0.5%)",
        "Watching",
        "dav1d on the CPU",
        "1280×720 at 30 fps",
        "2.5 Mbit/s",
        "8 (0.2%)",
        "Copy diagnostics",
    ] {
        assert!(shows(&app, words), "{words}");
    }
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::Diagnostics));
    assert!(shows(&app, "Copied"));
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::CopiedDone));
    // Closed with the pointer gone, nothing is copied out of the call.
    let _ = crate::call::update(&mut app, Event::Link(LinkEvent::Pointed(false)));
    let _ = crate::call::update(&mut app, Event::Close);
    assert!(app.call.details.stats.is_none());
    assert_eq!(app.call.details.tab, LinkTab::Connection);
}

/// Connection details show the voice host. A Discord DM's region picker
/// opens from the call options.
#[test]
fn stream_previews_are_asked_for_only_when_turned_on() {
    let (mut app, _folder, _) = in_call();
    let dm = "discord:@me:42";
    super::change(&mut app, move |state| {
        state.voice.room = Some(dm.into());
        let mut ana = state.voice.participants[0].clone();
        ana.id = "ana-call".into();
        ana.person = "77".into();
        ana.user = "Ana".into();
        ana.local = false;
        ana.streaming = true;
        state.voice.participants.retain(|person| person.local);
        state.voice.participants.push(ana);
        state.voice.watching.clear();
    });
    let _ = app.sync();
    assert!(app.call.previews_asked.is_empty(), "off by default");
    app.layout.voice.stream_previews = true;
    let _ = app.sync();
    let asked = *app.call.previews_asked.get("77").expect("asked as it's on");
    let _ = app.sync();
    assert_eq!(app.call.previews_asked["77"], asked, "not again so soon");
    // Her stream ends: nothing is kept for it.
    super::change(&mut app, |state| {
        for person in &mut state.voice.participants {
            person.streaming = false;
        }
    });
    let _ = app.sync();
    assert!(app.call.previews_asked.is_empty());
}

#[test]
fn ring_is_offered_in_a_dm_calls_menus_only_while_in_it() {
    use yapfast_core::application::MenuChoice;
    let (mut app, _folder, _) = in_call();
    let dm = "discord:@me:42";
    let group = "discord:@me:43";
    super::change(&mut app, move |state| {
        let riley = (**state
            .rooms
            .iter()
            .find(|room| room.id == "riley")
            .expect("Riley's DM"))
        .clone();
        let mut one = riley.clone();
        one.id = dm.into();
        one.person = Some("77".into());
        one.capabilities.dm_calls = true;
        let mut many = riley;
        many.id = group.into();
        many.person = None;
        many.capabilities.dm_calls = true;
        state.rooms.push(std::sync::Arc::new(one));
        state.rooms.push(std::sync::Arc::new(many));
        state.voice.participants.retain(|person| person.local);
    });
    let rings = |app: &App, id: &str| app.client.state().menu_choices(id).contains(&MenuChoice::Ring);
    // In a server's voice channel: nobody can be rung.
    assert!(!rings(&app, dm), "not in that DM's call");
    super::change(&mut app, move |state| state.voice.room = Some(dm.into()));
    assert!(rings(&app, dm), "in its call, without them");
    assert!(!rings(&app, group), "another DM's call");
    super::change(&mut app, |state| {
        let mut ana = state.voice.participants[0].clone();
        ana.id = "ana-call".into();
        ana.person = "77".into();
        ana.local = false;
        state.voice.participants.push(ana);
    });
    assert!(!rings(&app, dm), "they're in the call");
    super::change(&mut app, move |state| state.voice.room = Some(group.into()));
    assert!(rings(&app, group), "a group's row rings everyone who isn't there");
    // In the group's member list: a member not in the call, not one who is.
    app.client.dispatch(Action::Open(group.into()));
    let _ = app.sync();
    let state = app.client.state();
    assert!(state.person_choices("88").contains(&MenuChoice::Ring));
    assert!(!state.person_choices("77").contains(&MenuChoice::Ring), "she's in it");
    let _ = crate::person_menu::choose_person(
        &mut app,
        "77".into(),
        crate::person_menu::CONTEXT_MENU,
        MenuChoice::Ring,
        None,
    );
}

#[test]
fn a_dm_calls_region_is_available_from_call_options() {
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        let riley = state
            .rooms
            .iter_mut()
            .find(|room| room.id == "riley")
            .expect("Riley's DM");
        let riley = std::sync::Arc::make_mut(riley);
        riley.capabilities.dm_calls = true;
        assert!(riley.direct);
        state.voice.room = Some("riley".into());
        state.voice.server_host = Some("c-otp01-cc88ee98".into());
        state.discord_online = true;
        state.call_regions = Some(Ok(vec![
            yapfast_core::chat::VoiceRegion {
                id: "bucharest".into(),
                name: "Bucharest".into(),
            },
            yapfast_core::chat::VoiceRegion {
                id: "tel-aviv".into(),
                name: "Tel Aviv".into(),
            },
        ]));
    });
    app.client.dispatch(Action::Open("riley".into()));
    let _ = app.sync();
    assert!(!shows(&app, "Region"), "nothing above the DM's call");
    let _ = crate::call::update(&mut app, Event::Open(Popup::Link));
    assert!(shows(&app, "c-otp01-cc88ee98"));
    assert!(!shows(&app, "Region:"));
    let _ = crate::call::update(&mut app, Event::Open(Popup::DmOptions));
    assert!(shows(&app, "Region:"));
    assert!(shows(&app, "Automatic"));
    super::change(&mut app, |state| {
        let riley = state
            .rooms
            .iter_mut()
            .find(|room| room.id == "riley")
            .expect("Riley's DM");
        std::sync::Arc::make_mut(riley).call_region = Some("bucharest".into());
    });
    assert!(shows(&app, "Bucharest"));
    let _ = crate::call::update(&mut app, Event::ToggleRegionPicker("riley".into()));
    assert_eq!(app.call.region_picker.as_deref(), Some("riley"));
    assert!(shows(&app, "Tel Aviv"), "the menu lists Discord's regions");
    let _ = crate::call::update(&mut app, Event::Close);
    assert_eq!(app.call.region_picker, None, "closes with call options");
    assert!(!shows(&app, "Region:"));
}

#[test]
fn the_banners_show_over_a_voice_channels_call_too() {
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        state.notice = Some("Discord asked Yapfast to slow down.".into());
    });
    assert!(crate::call::stage::voice_panel(&app), "the call's view");
    assert!(shows(&app, "Discord asked Yapfast to slow down."));
}

#[test]
fn cameras_are_made_at_the_windows_pixels_on_a_scaled_display() {
    let (mut app, _folder, _) = in_call();
    let feed = yapfast_core::picture::Feed::new();
    let camera = feed.clone();
    super::change(&mut app, move |state| {
        state.voice.participants[0].video = Some(camera);
    });
    let (width, height) = feed.shown_at().expect("made for its tile");
    let id = app.shell.window.expect("the window");
    let _ = app.update(crate::app::Message::Shell(crate::shell::Event::Scaled(
        id, 2.0,
    )));
    let (wide, tall) = feed.shown_at().expect("made for its tile");
    assert!(
        wide.abs_diff(width * 2) <= 1 && tall.abs_diff(height * 2) <= 1,
        "{width}x{height} at 100%, {wide}x{tall} at 200%"
    );
}

#[test]
fn a_camera_without_a_frame_yet_shows_their_picture_and_name() {
    let (mut app, _folder, _) = in_call();
    // Bob's camera is on, but no frame has come.
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bob".into();
        bob.local = false;
        bob.video = Some(yapfast_core::picture::Feed::new());
        state.voice.participants.push(bob);
    });
    assert!(crate::call::stage::voice_panel(&app), "the call's view");
    // His tile has his name at its foot, over his picture, until the
    // first frame.
    assert!(shows(&app, "Bob"), "his tile's name");
}

/// Discord's picture in picture: its grip resizes it horizontally only,
/// from 200 px up to the window's room, and settles on the nearest 40 px
/// when let go.
#[test]
fn the_corner_pictures_grip_resizes_it_and_the_width_is_kept() {
    use crate::app::Message;
    let (mut app, folder, _) = in_call();
    // Bob's camera stays in the corner once the call is off screen.
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.local = false;
        bob.video = Some(yapfast_core::picture::Feed::new());
        state.voice.participants.push(bob);
    });
    app.client.dispatch(Action::SelectRoom("general".into()));
    let _ = app.sync();
    assert!(
        crate::call::corner::corner_view(&app).is_some(),
        "in the corner"
    );
    let width = |app: &App| crate::call::corner::corner_size(app).width;
    let size = crate::call::corner::corner_size(&app);
    assert_eq!((size.width, size.height), (320.0, 180.0), "as it comes");
    // Its grip, 90 px towards the window's middle: 90 px wider while
    // dragged, whatever the pointer does up or down, then 400 px, the
    // nearest 40, once let go.
    let grip = crate::call::corner::grip(&app).center();
    app.pressed.set(grip);
    let _ = app.update(Message::Call(Event::Grab));
    assert!(app.call.resize.is_some(), "its grip resizes it");
    for down in [0.0, 120.0, -60.0] {
        let _ = app.update(Message::Call(Event::DragTo(Point::new(
            grip.x - 90.0,
            grip.y + down,
        ))));
        assert_eq!(width(&app), 410.0, "across only, {down} px down");
    }
    let _ = app.update(Message::Call(Event::Drop));
    assert!(app.call.resize.is_none() && app.call.grab.is_none());
    assert_eq!(width(&app), 400.0, "settled on 40 px");
    assert_eq!(
        crate::layout::Layout::read(folder.path()).corner_width,
        Some(400.0),
        "kept"
    );
    // Up and down alone change nothing.
    let grip = crate::call::corner::grip(&app).center();
    app.pressed.set(grip);
    let _ = app.update(Message::Call(Event::Grab));
    let _ = app.update(Message::Call(Event::DragTo(Point::new(
        grip.x,
        grip.y + 200.0,
    ))));
    let _ = app.update(Message::Call(Event::Drop));
    assert_eq!(width(&app), 400.0, "the same");
    // Towards the window's edge it shrinks, to 200 px at least.
    let grip = crate::call::corner::grip(&app).center();
    app.pressed.set(grip);
    let _ = app.update(Message::Call(Event::Grab));
    let _ = app.update(Message::Call(Event::DragTo(Point::new(
        grip.x + 500.0,
        grip.y,
    ))));
    assert_eq!(width(&app), 200.0, "no narrower");
    let _ = app.update(Message::Call(Event::Drop));
    assert_eq!(width(&app), 200.0);
    // And as wide as the window has room for, no cap under it, in a window
    // with plenty of room.
    app.shell.frame = Size::new(3000.0, 2000.0);
    crate::window_bar::fit_window(&mut app);
    let room = crate::call::corner::room(&app);
    let grip = crate::call::corner::grip(&app).center();
    app.pressed.set(grip);
    let _ = app.update(Message::Call(Event::Grab));
    let _ = app.update(Message::Call(Event::DragTo(Point::new(
        grip.x - 5000.0,
        grip.y,
    ))));
    assert!(width(&app) > 960.0, "no 960 px cap: {}", width(&app));
    assert!(
        (width(&app) - room).abs() < 1.0,
        "the window's room, {room}: {}",
        width(&app)
    );
    let _ = app.update(Message::Call(Event::Drop));
    assert!(width(&app) > 960.0 && width(&app) % 40.0 == 0.0);
    // A smaller window narrows it to the room it settles on.
    app.shell.frame = Size::new(1000.0, 700.0);
    crate::window_bar::fit_window(&mut app);
    assert!(width(&app) < 960.0 && width(&app) % 40.0 == 0.0);
    // A click on its grip opens nothing, where one on the picture returns
    // to the call.
    let selected = app.client.state().selected.clone();
    app.pressed.set(crate::call::corner::grip(&app).center());
    let _ = app.update(Message::Call(Event::Grab));
    let _ = app.update(Message::Call(Event::Drop));
    assert_eq!(app.client.state().selected, selected, "no call opened");
    // Pressed on the picture instead, it's moved, not resized.
    let grip = crate::call::corner::grip(&app).center();
    app.pressed.set(Point::new(grip.x + 100.0, grip.y - 100.0));
    let _ = app.update(Message::Call(Event::Grab));
    assert!(
        app.call.grab.is_some() && app.call.resize.is_none(),
        "moved"
    );
    let _ = app.update(Message::Call(Event::Drop));
    // Its edges fall on the window's own pixels, at any zoom, so its
    // picture and the shade over it end on the same row.
    app.shell.zoom = 1.15;
    let size = crate::call::corner::corner_size(&app);
    let pixels = app.device_scale();
    for length in [size.width, size.height] {
        assert!(
            ((length * pixels).round() - length * pixels).abs() < 0.01,
            "{length} is a whole window pixel: {}",
            length * pixels
        );
    }
}

/// Sat top left, the corner picture's grip is its bottom right, over the
/// stop button's corner: a press there resizes, as the pointer says, and
/// doesn't stop the share; the button's middle still stops it.
#[test]
fn the_corner_pictures_grip_over_its_stop_button_resizes() {
    use crate::app::Message;
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        state.voice.sharing = Some(voice::Sharing {
            phase: voice::SharePhase::Live,
            gpu_encoding_fallback: false,
            frames: std::sync::Arc::new(yapfast_core::frames::Frames::create(16, 16).unwrap()),
            viewers: vec![],
        });
    });
    app.client.dispatch(Action::SelectRoom("general".into()));
    let _ = app.sync();
    assert!(
        crate::call::corner::corner_view(&app).is_some(),
        "your screen in the corner"
    );
    app.call.left = true;
    app.call.bottom = false;
    let grip = crate::call::corner::grip(&app);
    let size = crate::call::corner::corner_size(&app);
    // The button: 32 px, 8 px in from the picture's bottom right, where
    // the grip ends.
    let corner = Point::new(grip.x + grip.width, grip.y + grip.height);
    let overlap = Point::new(corner.x - 15.0, corner.y - 15.0);
    let button = Point::new(corner.x - 24.0, corner.y - 24.0);
    assert!(grip.contains(overlap) && !grip.contains(button));
    assert!(size.width > 64.0);
    let press = |app: &App, at: Point| -> Vec<Message> {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.shell.frame, app.view());
        ui.point_at(at);
        let _ = ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect()
    };
    let stops = |messages: &[Message]| {
        messages
            .iter()
            .any(|message| matches!(message, Message::Call(Event::StopSharing)))
    };
    let grabs = |messages: &[Message]| {
        messages
            .iter()
            .any(|message| matches!(message, Message::Call(Event::Grab)))
    };
    let messages = press(&app, button);
    assert!(stops(&messages), "the button's middle stops the share");
    let messages = press(&app, overlap);
    assert!(
        grabs(&messages) && !stops(&messages),
        "the grip takes it, {} messages",
        messages.len()
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert!(app.call.resize.is_some(), "resized, not stopped");
    assert!(app.client.state().voice.sharing.is_some());
}

#[test]
fn the_call_this_account_is_in_lists_it_first_under_its_channel() {
    let (mut app, _folder, room) = in_call();
    let person = |id: &str, name: &str| yapfast_core::chat::VoicePerson {
        id: id.into(),
        name: name.into(),
        avatar: None,
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        streaming: false,
        video: false,
        elsewhere: false,
        joined: None,
        style: None,
        tag: None,
    };
    // Discord lists a channel's people by name; this account is among them.
    let you = app.client.state().voice.participants[0].person.clone();
    super::change(&mut app, |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.local = false;
        state.voice.participants.push(bob);
        let lounge = state
            .rooms
            .iter_mut()
            .find(|listed| listed.id == room)
            .expect("Lounge");
        std::sync::Arc::make_mut(lounge).people = vec![
            person("ann", "Ann Listed"),
            person("bob", "Bob Listed"),
            person(&you, "Zed Listed"),
        ];
    });
    let mut at = Vec::new();
    interact(&mut app, |ui| {
        for name in ["Zed Listed", "Ann Listed", "Bob Listed"] {
            at.push(last(ui, name).y);
        }
    });
    // This account first, then the call's others in its order, then
    // anyone the call hasn't got yet.
    assert!(at[0] < at[2] && at[2] < at[1], "{at:?}");
}

#[test]
fn this_accounts_own_row_marks_its_mute_deafening_camera_and_stream() {
    use crate::sidebar::voice::Marks;
    let (app, _folder, _) = in_call();
    let mut me = app.client.state().voice.participants[0].clone();
    assert!(me.local);
    // Discord's listing, not yet caught up with any of it.
    let listed = yapfast_core::chat::VoicePerson {
        id: me.person.clone(),
        name: me.user.clone(),
        ..Default::default()
    };
    me.muted = true;
    me.deafened = true;
    me.streaming = true;
    me.video = Some(yapfast_core::picture::Feed::new());
    let own = Marks::of(&listed, Some(&me));
    assert!(own.muted && own.deafened && own.streaming && own.video);
    // Unmuting in the call clears the mark, whatever the listing says.
    me.muted = false;
    me.deafened = false;
    let stale = yapfast_core::chat::VoicePerson {
        muted: true,
        deafened: true,
        ..listed.clone()
    };
    let own = Marks::of(&stale, Some(&me));
    assert!(!own.muted && !own.deafened);
    // Joined on this client, so not dimmed as another client's.
    let elsewhere = yapfast_core::chat::VoicePerson {
        elsewhere: true,
        ..listed
    };
    assert!(!Marks::of(&elsewhere, Some(&me)).elsewhere);
    // Someone else's row keeps what Discord lists.
    me.local = false;
    assert_eq!(Marks::of(&stale, Some(&me)), Marks::of(&stale, None));
    assert!(Marks::of(&elsewhere, None).elsewhere);
}

#[test]
fn the_large_tile_full_screen_puts_the_window_full_screen() {
    use crate::app::Message;
    use iced::keyboard::{Key, key};
    let (mut app, _folder, _) = in_call();
    let id = app.shell.window.expect("a window");
    let _ = app.update(Message::Call(Event::Focus(Some(0))));
    assert_eq!(app.call.screen, None, "large isn't full screen");
    let _ = app.update(Message::Call(Event::Full(true)));
    assert_eq!(
        app.call.screen,
        Some((id, false)),
        "the window goes full screen"
    );
    // Escape leaves it, and the window goes back.
    let _ = app.update(Message::Key(
        Key::Named(key::Named::Escape),
        Default::default(),
    ));
    assert!(!app.call.full);
    assert_eq!(app.call.screen, None);
    // A window the desktop made full screen is left so.
    app.shell.full_screen = true;
    let _ = app.update(Message::Call(Event::Full(true)));
    assert_eq!(app.call.screen, Some((id, true)));
    // Leaving the call leaves full screen too.
    let _ = app.update(Message::Call(Event::Leave));
    assert!(!crate::call::stage::full_shown(&app));
    assert_eq!(app.call.screen, None);
}

#[test]
fn a_window_closed_with_the_large_tile_full_screen_opens_again_as_a_window() {
    use crate::app::Message;
    let (mut app, _folder, _) = in_call();
    let id = app.shell.window.expect("a window");
    let _ = app.update(Message::Call(Event::Focus(Some(0))));
    let _ = app.update(Message::Call(Event::Full(true)));
    // As the window said, once it was.
    app.shell.full_screen = true;
    // Closed, as to the tray.
    let _ = app.update(Message::Shell(crate::shell::Event::Closed(id)));
    assert!(!app.call.full, "the tile is back in the call");
    assert_eq!(app.call.screen, None);
    assert!(!app.shell.full_screen, "the next window isn't full screen");
}

#[test]
fn stream_audio_can_change_while_sharing_without_picking_a_new_source() {
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        state.voice.sharing = Some(voice::Sharing {
            phase: voice::SharePhase::Live,
            gpu_encoding_fallback: false,
            frames: std::sync::Arc::new(yapfast_core::frames::Frames::create(16, 16).unwrap()),
            viewers: vec![],
        });
    });
    let _ = crate::call::update(&mut app, Event::Open(Popup::Share));
    let count = app.call.share_listing.expect("listing");
    let _ = crate::call::update(
        &mut app,
        Event::Share(crate::call::ShareEvent::Listed(
            count,
            std::sync::Arc::new(crate::call::Listing(vec![])),
        )),
    );
    assert_eq!(app.call.popup, Some(Popup::Share));
    assert_eq!(app.call.share.as_ref().and_then(|share| share.pick), None);
    // A live stream's audio, resolution and frame rate change at once,
    // on their rows and sliders; Higher quality waits for the next stream.
    assert!(shows(&app, "Audio") && shows(&app, "Switch"));
    for row in ["Resolution", "Frame rate", "Stream quality", "FPS"] {
        assert!(shows(&app, row), "{row}");
    }
    assert!(!super::present(&app, "Higher quality"));
    let fps = |app: &App| app.client.state().voice.quality.fps;
    let wanted = if fps(&app) == 60 { 15 } else { 60 };
    let _ = crate::call::update(&mut app, Event::Share(crate::call::ShareEvent::Fps(wanted)));
    assert_eq!(fps(&app), wanted, "the stream takes it, live");
    let _ = crate::call::update(
        &mut app,
        Event::Share(crate::call::ShareEvent::Resolution(voice::Resolution::P720)),
    );
    assert_eq!(app.client.state().voice.quality.resolution, voice::Resolution::P720);
    assert_eq!(app.call.popup, Some(Popup::Share), "the menu stays");
    point_at(&mut app, "Audio");
    assert!(shows(&app, "Changes apply immediately"));
    interact(&mut app, |ui| {
        ui.click("No audio").expect("a choice");
    });
    assert_eq!(
        app.client.state().voice.stream_audio,
        voice::StreamAudio::Off
    );
    assert_eq!(app.call.popup, Some(Popup::Share));
    assert_eq!(side(&app), None);
    assert!(shows(&app, "No audio"), "the row names it");
}

/// A right click on one's own stream's tile: Stream audio's checkbox
/// turns its sound off and on, and its resolution and frame rate are
/// chosen there, the stream taking each at once.
#[test]
fn ones_own_streams_menu_turns_its_sound_and_quality_live() {
    use crate::app::Message;
    use crate::menus::{Event as Menu, MenuAct};
    let (mut app, _folder, room) = in_call();
    super::change(&mut app, |state| {
        state.voice.sharing = Some(voice::Sharing {
            phase: voice::SharePhase::Live,
            gpu_encoding_fallback: false,
            frames: std::sync::Arc::new(yapfast_core::frames::Frames::create(16, 16).unwrap()),
            viewers: vec![],
        });
        state.voice.stream_audio = voice::StreamAudio::All;
    });
    let me = app
        .client
        .state()
        .voice
        .participants
        .iter()
        .find(|person| person.local)
        .expect("in the call")
        .id
        .clone();
    let open = |app: &mut App| {
        let _ = crate::call::update(
            app,
            Event::TileMenu(
                room.clone(),
                me.clone(),
                crate::call::Focus::OwnScreen,
                Point::new(400.0, 300.0),
            ),
        );
        app.win.menu.as_ref().expect("its menu").rows.clone()
    };
    let rows = open(&mut app);
    let acts: Vec<_> = rows.iter().take(3).map(|row| row.act.clone()).collect();
    assert_eq!(acts, [MenuAct::StreamAudio, MenuAct::StreamResolution, MenuAct::StreamFps]);
    assert!(shows(&app, "Stream audio") && shows(&app, "Stream quality"));
    assert_eq!(rows[0].check, crate::controls::Check::Box(true));

    // Its sound off, the menu staying, then on again.
    let _ = app.update(Message::Menu(Menu::Choose(0)));
    assert_eq!(app.client.state().voice.stream_audio, voice::StreamAudio::Off);
    assert!(app.win.menu.is_some(), "a checkbox keeps the menu");
    let _ = app.update(Message::Menu(Menu::Choose(0)));
    assert_eq!(app.client.state().voice.stream_audio, voice::StreamAudio::All);

    // 30 fps from the frame rate's choices, 720p from the resolution's.
    let pick = |app: &mut App, row: usize, label: &str| {
        let _ = app.update(Message::Menu(Menu::Light(row)));
        let menu = app.win.menu.as_ref().expect("its menu");
        assert_eq!(menu.sub, Some(row), "its choices open");
        let at = menu.rows[row]
            .submenu
            .iter()
            .position(|choice| choice.label == label)
            .expect(label);
        let _ = app.update(Message::Menu(Menu::SubChoose(at)));
    };
    let wanted = if app.client.state().voice.quality.fps == 30 { 60 } else { 30 };
    pick(&mut app, 2, &format!("{wanted} FPS"));
    assert_eq!(app.client.state().voice.quality.fps, wanted);
    let _ = open(&mut app);
    pick(&mut app, 1, "720p");
    assert_eq!(app.client.state().voice.quality.resolution, voice::Resolution::P720);
    // Reopened, the menu ticks what the stream has now.
    let rows = open(&mut app);
    let ticked = |row: &crate::menus::MenuRow| {
        row.submenu
            .iter()
            .find(|choice| choice.check == crate::controls::Check::Current)
            .map(|choice| choice.label.to_string())
    };
    assert_eq!(ticked(&rows[1]).as_deref(), Some("720p"));
    assert_eq!(ticked(&rows[2]), Some(format!("{wanted} FPS")));
    // Someone else's tile has none of them.
    let _ = crate::call::update(&mut app, Event::Close);
    app.win.menu = None;
    let _ = crate::call::update(
        &mut app,
        Event::TileMenu(room.clone(), me.clone(), crate::call::Focus::Person(me.clone()), Point::new(400.0, 300.0)),
    );
    if let Some(menu) = &app.win.menu {
        assert!(menu.rows.iter().all(|row| row.act != MenuAct::StreamAudio));
    }
}

#[test]
fn someones_voice_menu_keeps_the_cores_order_with_an_icon_on_each_row() {
    use yapfast_core::application::{MenuChoice, member_server};
    let (mut app, _folder) = preview();
    app.client.app = member_server(&["30"]);
    app.layout.developer_mode = true;
    let _ = app.sync();
    let lounge = "discord:10:12";
    let choices = app.client.app.voice_person_choices(lounge, "4");
    assert!(choices.contains(&MenuChoice::Profile) && choices.contains(&MenuChoice::CopyId));
    let _ = crate::call::update(
        &mut app,
        Event::Person(lounge.into(), "4".into(), Point::new(400.0, 300.0)),
    );
    let menu = app.win.menu.as_ref().expect("Dave's voice menu");
    let shown: Vec<_> = menu.rows.iter().map(|row| row.label.as_ref()).collect();
    let listed: Vec<_> = choices
        .iter()
        .map(|&choice| crate::place_menus::label(choice))
        .collect();
    assert_eq!(shown, listed, "the core's order");
    for row in &menu.rows {
        assert!(row.icon.is_some(), "{} has its icon", row.label);
    }
}

#[test]
fn hiding_members_collapses_the_strip_stops_hidden_cameras_and_toggles_back() {
    use crate::call::stage::MEMBERS_TOGGLE;
    use iced::widget::Id;
    use iced_test::selector::Candidate;

    let (mut app, _folder, _) = in_call();
    let bob_feed = yapfast_core::picture::Feed::new();
    let bob_camera = bob_feed.clone();
    super::change(&mut app, move |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bob".into();
        bob.local = false;
        bob.video = Some(bob_camera);
        state.voice.participants.push(bob);
    });
    app.shell.frame = Size::new(1400.0, 760.0);
    crate::window_bar::fit_window(&mut app);
    crate::call::stage::place_videos(&mut app);

    let on_stage = |app: &App, name: &str| {
        let left = crate::conversation::chat_left(app);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.shell.frame, app.view());
        let mut found = false;
        let _ = ui.find(|candidate: Candidate<'_>| {
            if let Candidate::Text {
                content,
                visible_bounds: Some(bounds),
                ..
            } = candidate
                && content == name
                && bounds.x >= left
            {
                found = true;
            }
            None::<()>
        });
        found
    };

    // Grid mode has no strip to hide.
    interact(&mut app, |ui| {
        assert!(ui.find(Id::new(MEMBERS_TOGGLE)).is_err());
    });

    // Focus the local tile: Bob sits in the bottom strip and his camera decodes.
    let _ = crate::call::update(&mut app, Event::Focus(Some(0)));
    let (_, _, before_tiles, _) = crate::call::stage::stage(&app);
    assert!(before_tiles[1].width > 0.0 && before_tiles[1].height > 0.0);
    assert!(bob_feed.shown_at().is_some(), "strip camera decodes");
    assert!(on_stage(&app, "Bob"), "Bob shows in the strip");

    let mut shown_toggle = None;
    interact(&mut app, |ui| {
        let target = ui
            .find(Id::new(MEMBERS_TOGGLE))
            .expect("Hide Members button");
        let bounds = target.visible_bounds().expect("in view");
        assert_eq!(bounds.size(), Size::new(60.0, 32.0));
        let tip_area = Rectangle::new(
            Point::new(bounds.x - 40.0, bounds.y - 44.0),
            Size::new(140.0, 38.0),
        );
        assert!(
            super::hover_draws(ui, bounds.center(), tip_area),
            "Hide Members tooltip"
        );
        shown_toggle = Some(bounds);
    });
    interact(&mut app, |ui| {
        ui.click(Id::new(MEMBERS_TOGGLE))
            .expect("click Hide Members");
    });

    assert!(crate::call::members_hidden(&app));
    let (_, _, after_tiles, _) = crate::call::stage::stage(&app);
    assert_eq!(after_tiles[1].size(), Size::ZERO);
    assert_eq!(
        bob_feed.shown_at(),
        None,
        "hidden participant camera stops decoding"
    );
    assert!(after_tiles[0].height > before_tiles[0].height);
    assert!(after_tiles[0].width > before_tiles[0].width);
    assert!(!on_stage(&app, "Bob"), "Bob is hidden from the stage");

    interact(&mut app, |ui| {
        let target = ui
            .find(Id::new(MEMBERS_TOGGLE))
            .expect("Show Members button");
        let bounds = target.visible_bounds().expect("in view");
        assert_eq!(bounds.size(), Size::new(60.0, 32.0));
        assert!(
            bounds.y > shown_toggle.unwrap().y,
            "Show Members sits just above the controls"
        );
        let tip_area = Rectangle::new(
            Point::new(bounds.x - 40.0, bounds.y - 44.0),
            Size::new(140.0, 38.0),
        );
        assert!(
            super::hover_draws(ui, bounds.center(), tip_area),
            "Show Members tooltip"
        );
    });
    interact(&mut app, |ui| {
        ui.click(Id::new(MEMBERS_TOGGLE))
            .expect("click Show Members");
    });

    assert!(!crate::call::members_hidden(&app));
    let (_, _, restored_tiles, _) = crate::call::stage::stage(&app);
    assert_eq!(restored_tiles, before_tiles);
    assert!(
        bob_feed.shown_at().is_some(),
        "participant camera resumes decoding"
    );
    assert!(on_stage(&app, "Bob"), "Bob returns to the strip");

    // The channel keeps its choice after the call is left, as Discord's
    // client keeps it while it runs.
    let _ = crate::call::update(&mut app, Event::ToggleMembers);
    assert!(crate::call::members_hidden(&app));
    let room = app.client.state().voice.room.clone().expect("in a call");
    let _ = crate::call::update(&mut app, Event::Leave);
    assert!(app.call.members_hidden.contains(&room));
}

/// A call tile's name takes its person's display name style's font, as
/// the call's voice channel lists them by user id; anyone else's is bold.
#[test]
fn a_call_tiles_name_takes_its_persons_style_font() {
    use std::sync::Arc;
    use yapfast_core::chat::{NameStyle, VoicePerson};
    let (mut app, _folder) = preview();
    super::change(&mut app, |state| {
        state.voice.room = Some("party-voice".into());
        let party = state
            .rooms
            .iter_mut()
            .find(|room| room.id == "party-voice")
            .expect("the preview's Party");
        Arc::make_mut(party).people = vec![VoicePerson {
            id: "riley".into(),
            name: "Riley".into(),
            style: Some(Arc::new(NameStyle::new(12, 2, &[0xff00ff]))),
            ..Default::default()
        }];
    });
    let riley = crate::call::stage::call_name_font(&app, "riley");
    assert_eq!(riley.family, iced::font::Family::Name("Tempo"));
    let other = crate::call::stage::call_name_font(&app, "sam");
    assert_eq!(other, crate::fonts::BOLD);
}

/// Up to nine people fit the stage under the preview's line and over the
/// controls: every one's name shows whole, none cut off at the stage's foot
/// or behind the controls, in a small window and a large one.
#[test]
fn everyone_in_a_call_of_nine_shows_by_name_over_the_controls() {
    let names = ["Ada", "Bea", "Cy", "Dot", "Eli", "Fay", "Gus", "Hal", "Ivy"];
    for (width, height) in [(900.0, 640.0), (1120.0, 760.0), (1440.0, 900.0)] {
        let (mut app, _folder, _) = in_call();
        app.shell.frame = Size::new(width, height);
        crate::window_bar::fit_window(&mut app);
        super::change(&mut app, |state| {
            let voice = &mut state.voice;
            let mut template = voice.participants[0].clone();
            template.local = false;
            template.video = None;
            template.streaming = false;
            voice.participants.truncate(1);
            for (index, name) in names.iter().enumerate().skip(1) {
                let mut person = template.clone();
                person.id = format!("person-{index}");
                person.person = person.id.clone();
                person.user = (*name).to_owned();
                voice.participants.push(person);
            }
        });
        let local = app.client.state().voice.participants[0].user.clone();
        for name in names.iter().skip(1).chain([&local.as_str()]) {
            assert!(shows(&app, name), "{name} in {width}x{height}");
        }
    }
}

#[test]
fn the_own_stream_preview_follows_its_tile_and_the_corner() {
    use crate::call::stage::{self, OWN_SCREEN};
    use std::sync::Arc;
    use yapfast_core::frames::Frames;

    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        state.voice.sharing = Some(voice::Sharing {
            phase: voice::SharePhase::Live,
            gpu_encoding_fallback: false,
            frames: Arc::new(Frames::create(16, 16).unwrap()),
            viewers: vec![],
        });
        let template = state.voice.participants[0].clone();
        state.voice.participants.extend((0..12).map(|index| {
            let mut person = template.clone();
            person.id = format!("person-{index}");
            person.person = person.id.clone();
            person.local = false;
            person.video = None;
            person.streaming = false;
            person
        }));
    });

    app.call.stage_seen.set(Some(Size::new(640.0, 180.0)));
    let _ = crate::call::update(&mut app, Event::Focus(None));
    assert!(app.video.looks_at(OWN_SCREEN));
    let (_, _, tiles, content) = stage::stage(&app);
    let scroll = content - stage::stage_size(&app).height;
    assert!(scroll >= tiles[0].y + tiles[0].height);
    let _ = crate::call::update(&mut app, Event::Scrolled(scroll));
    assert!(!app.video.looks_at(OWN_SCREEN));
    let _ = crate::call::update(&mut app, Event::Scrolled(0.0));
    assert!(app.video.looks_at(OWN_SCREEN));

    let _ = crate::call::update(&mut app, Event::Focus(Some(2)));
    let _ = crate::call::update(&mut app, Event::Full(true));
    assert!(!app.video.looks_at(OWN_SCREEN));

    let _ = crate::call::update(&mut app, Event::Full(false));
    app.client.dispatch(Action::SelectRoom("general".into()));
    let _ = app.sync();
    assert!(app.video.looks_at(OWN_SCREEN));
}

/// Several streams watched at once, as Discord's client allows: one
/// watched in place of another shows large, one beside it leaves what's
/// large, one stopped while large leaves the grid; each tile's frames are
/// looked for only while it's in sight, and the corner shows the stream
/// watched last.
#[test]
fn several_streams_watched_share_the_stage_and_only_those_in_sight_decode() {
    use crate::call::stage::{Focus, Pip, stream_key};
    use std::sync::Arc;
    use yapfast_core::frames::Frames;

    let (mut app, _folder, _) = in_call();
    let bob_frames = Arc::new(Frames::create(16, 16).unwrap());
    let cy_frames = Arc::new(Frames::create(16, 16).unwrap());
    let streamer = |state: &yapfast_core::application::AppState, id: &str, name: &str| {
        let mut person = state.voice.participants[0].clone();
        person.id = id.into();
        person.person = id.into();
        person.user = name.into();
        person.local = false;
        person.streaming = true;
        person.video = None;
        person
    };
    let watching = |id: &str, name: &str, frames: &Arc<Frames>| voice::Watching {
        user: id.into(),
        name: name.into(),
        opening: false,
        frames: Some(frames.clone()),
        viewers: vec![],
    };
    let (bob, cy) = ("preview-bob", "preview-cy");
    super::change(&mut app, |state| {
        let people = [streamer(state, bob, "Bob"), streamer(state, cy, "Cy")];
        state.voice.participants.extend(people);
    });
    app.shell.frame = Size::new(1400.0, 760.0);
    crate::window_bar::fit_window(&mut app);

    // Bob's alone: it shows large.
    let bob_watched = watching(bob, "Bob", &bob_frames);
    super::change(&mut app, move |state| {
        state.voice.watching = vec![bob_watched];
    });
    assert_eq!(app.call.focus, Some(Focus::Stream(bob.into())));
    // Cy's beside it leaves Bob's large, and both decode for their tiles.
    let cy_watched = watching(cy, "Cy", &cy_frames);
    super::change(&mut app, move |state| state.voice.watching.push(cy_watched));
    assert_eq!(app.call.focus, Some(Focus::Stream(bob.into())));
    assert!(app.video.looks_at(&stream_key(bob)));
    assert!(app.video.looks_at(&stream_key(cy)), "in the strip");
    // Full screen shows Bob's alone, and Cy's isn't looked at.
    let _ = crate::call::update(&mut app, Event::Full(true));
    assert!(app.video.looks_at(&stream_key(bob)));
    assert!(!app.video.looks_at(&stream_key(cy)), "nothing shows it");
    let _ = crate::call::update(&mut app, Event::Full(false));
    assert!(app.video.looks_at(&stream_key(cy)));

    // Off screen, the corner shows the one watched last.
    let _ = crate::call::update(&mut app, Event::Focus(None));
    app.client.dispatch(Action::SelectRoom("general".into()));
    let _ = app.sync();
    let corner = crate::call::stage::corner(&app);
    let cy_place = app
        .client
        .state()
        .voice
        .participants
        .iter()
        .position(|person| person.id == cy);
    assert_eq!(Some(corner), cy_place.map(Pip::Watched));
    assert!(app.video.looks_at(&stream_key(cy)));
    assert!(!app.video.looks_at(&stream_key(bob)), "not in the corner");

    // Back in the call, Bob's large; stopping it leaves the grid.
    let _ = crate::call::update(&mut app, Event::OpenCall);
    app.call.focus = Some(Focus::Stream(bob.into()));
    super::change(&mut app, |state| {
        state.voice.watching.retain(|watching| watching.user != bob);
    });
    assert_eq!(app.call.focus, None, "the grid, with Cy's in it");
}

/// Someone with their camera on, Bob, beside this account in the
/// preview's call, which shows on a 1400 by 760 window.
fn with_bob(app: &mut App) -> yapfast_core::picture::Feed {
    let feed = yapfast_core::picture::Feed::new();
    let camera = feed.clone();
    super::change(app, move |state| {
        let mut bob = state.voice.participants[0].clone();
        bob.id = "preview-bob".into();
        bob.person = "bob".into();
        bob.user = "Bob".into();
        bob.local = false;
        bob.streaming = false;
        bob.video = Some(camera);
        state.voice.participants.push(bob);
    });
    app.shell.frame = Size::new(1400.0, 760.0);
    crate::window_bar::fit_window(app);
    crate::call::stage::place_videos(app);
    feed
}

/// Discord's tile pop-out: Pop Out Video in a camera's tile menu opens a
/// window showing that one tile, named for them, and the call stays in
/// Yapfast's window without it; Return brings it back, and the window
/// closes as they leave or the call ends.
#[test]
fn a_tile_popped_out_shows_alone_in_its_window_and_returns_to_the_call() {
    use crate::app::Message;
    use crate::call::stage::{Focus, Slot};
    let (mut app, _folder, room) = in_call();
    let feed = with_bob(&mut app);
    let bob = Focus::Person("preview-bob".into());
    let slots = |app: &App| crate::call::stage::stage(app).0;
    assert!(slots(&app).contains(&Slot::Person(1)));
    app.call.focus = Some(bob.clone());

    // His tile's menu has its Pop Out, in Discord's words, before Copy ID.
    let _ = crate::call::update(
        &mut app,
        Event::TileMenu(
            room.clone(),
            "preview-bob".into(),
            bob.clone(),
            Point::new(400.0, 300.0),
        ),
    );
    assert!(shows(&app, "Pop Out Video"));
    let rows = &app.win.menu.as_ref().expect("his menu").rows;
    let row = rows
        .iter()
        .position(|row| row.act == crate::menus::MenuAct::PopOut)
        .expect("Pop Out");
    let _ = app.update(Message::Menu(crate::menus::Event::Choose(row)));
    assert!(app.win.menu.is_none());
    let popout = app.call.popouts.first().expect("his window");
    let id = popout.id;
    assert_eq!(popout.tile, bob);
    assert!(!popout.on_top, "not over the others until asked");
    assert_eq!(crate::call::popout::title(&app, id), "Bob");

    // The call keeps everyone else; his tile left it, and isn't large.
    assert_eq!(slots(&app), [Slot::Person(0)]);
    assert_eq!(app.call.focus, None);
    assert_eq!(
        feed.shown_at(),
        Some(app.call.popouts[0].pixels(app.device_scale()),),
        "his camera's frames are made for the window"
    );
    // Its tile's own menu opens in it, without a Pop Out.
    let _ = crate::call::update(
        &mut app,
        Event::PopoutMenu(id, room, "preview-bob".into(), Point::new(40.0, 40.0)),
    );
    let menu = app.win.menu.as_ref().expect("his menu");
    assert_eq!(menu.window.map(|(window, _)| window), Some(id));
    assert!(
        menu.rows
            .iter()
            .all(|row| row.act != crate::menus::MenuAct::PopOut)
    );
    assert!(!shows(&app, "User volume"), "not in Yapfast's window");
    let _ = crate::call::update(&mut app, Event::PopoutOnTop(id));
    assert!(app.call.popouts[0].on_top);

    // Return closes it, the menu in it too, and his tile is back.
    let _ = crate::call::update(&mut app, Event::PopoutReturn(id));
    assert!(app.call.popouts.is_empty());
    assert!(app.win.menu.is_none());
    assert!(slots(&app).contains(&Slot::Person(1)));

    // Everyone out says so on the stage.
    let me = app.client.state().voice.participants[0].id.clone();
    let _ = crate::call::update(&mut app, Event::PopOut(bob));
    let _ = crate::call::update(&mut app, Event::PopOut(Focus::Person(me)));
    assert_eq!(app.call.popouts.len(), 2);
    assert!(slots(&app).is_empty());
    assert!(shows(&app, "All Participants Are Popped Out"));

    // His window closes as he leaves; the rest as the call ends.
    super::change(&mut app, |state| {
        state
            .voice
            .participants
            .retain(|person| person.id != "preview-bob");
    });
    assert_eq!(app.call.popouts.len(), 1);
    let _ = app.update(Message::Call(Event::Leave));
    assert!(app.call.popouts.is_empty());
}

/// A stream popped out goes with its frames and its own zoom; its
/// streamer's tile stays in the call with their picture, and the window
#[test]
fn a_live_streams_menu_mutes_its_sound_and_keeps_its_volume() {
    use crate::call::stage::Focus;
    let (mut app, _folder, room) = in_call();
    super::change(&mut app, move |state| {
        let mut ana = state.voice.participants[0].clone();
        ana.id = "preview-ana".into();
        ana.person = "ana".into();
        ana.user = "Ana".into();
        ana.local = false;
        ana.streaming = true;
        ana.video = None;
        state.voice.participants.push(ana);
    });
    let volume = yapfast_core::volume::get(yapfast_core::volume::Kind::Stream, "ana");
    let _ = crate::call::update(
        &mut app,
        Event::TileMenu(
            room.clone(),
            "preview-ana".into(),
            Focus::Stream("preview-ana".into()),
            Point::new(400.0, 300.0),
        ),
    );
    assert!(shows(&app, "Mute Stream"));
    let _ = crate::call::popups::person::choose_voice(
        &mut app,
        room,
        "ana".into(),
        yapfast_core::application::MenuChoice::StreamMute,
        Some(true),
    );
    assert!(yapfast_core::volume::stream_muted("ana"));
    assert_eq!(
        yapfast_core::volume::heard(yapfast_core::volume::Kind::Stream, "ana"),
        0.0
    );
    assert!(app.layout.voice.stream_muted_people.contains("ana"), "kept");
    yapfast_core::volume::mute_stream("ana", false);
    assert_eq!(
        yapfast_core::volume::get(yapfast_core::volume::Kind::Stream, "ana"),
        volume,
        "its volume waits for it"
    );
}

/// closes as the stream ends.
#[test]
fn a_stream_popped_out_takes_its_frames_and_zooms_on_its_own() {
    use crate::call::stage::{Focus, Slot, stream_key};
    let (mut app, _folder, room) = in_call();
    let watched = std::sync::Arc::new(yapfast_core::frames::Frames::create(16, 16).unwrap());
    super::change(&mut app, move |state| {
        let mut ana = state.voice.participants[0].clone();
        ana.id = "preview-ana".into();
        ana.person = "ana".into();
        ana.user = "Ana".into();
        ana.local = false;
        ana.streaming = true;
        ana.video = None;
        state.voice.participants.push(ana);
        state.voice.watching = vec![voice::Watching {
            user: "preview-ana".into(),
            name: "Ana".into(),
            opening: false,
            frames: Some(watched),
            viewers: vec![],
        }];
    });
    app.shell.frame = Size::new(1400.0, 760.0);
    crate::window_bar::fit_window(&mut app);
    let stream = Focus::Stream("preview-ana".into());
    let ana = |app: &App| {
        let voice = &app.client.state().voice;
        crate::call::stage::Stage::of(voice)
            .without(&crate::call::stage::popped(app))
            .slot(&stream)
    };
    assert!(ana(&app).is_some(), "her stream shows in her tile");

    let _ = crate::call::update(
        &mut app,
        Event::TileMenu(
            room,
            "preview-ana".into(),
            stream.clone(),
            Point::new(400.0, 300.0),
        ),
    );
    assert!(shows(&app, "Pop Out Stream"));
    let _ = crate::call::update(&mut app, Event::Close);
    let _ = crate::call::update(&mut app, Event::PopOut(stream.clone()));
    let id = app.call.popouts[0].id;
    assert_eq!(crate::call::popout::title(&app, id), "Ana's Stream");
    assert_eq!(ana(&app), None, "no tile in the call shows it");
    assert!(
        crate::call::stage::stage(&app).0.contains(&Slot::Person(1)),
        "her tile stays, with her picture"
    );
    assert!(
        app.video.looks_at(&stream_key("preview-ana")),
        "the window's"
    );

    // Its zoom is its own: the wheel and the magnifiers' steps.
    let _ = crate::call::update(&mut app, Event::PopoutZoom(id, 1.0, iced::Vector::ZERO));
    assert!((app.call.popouts[0].zoom.scale() - 1.1).abs() < 1e-5);
    let _ = crate::call::update(&mut app, Event::ZoomTo(Some(id), 2.0));
    assert_eq!(app.call.popouts[0].zoom.scale(), 2.0);
    assert!(!app.call.stream_zoom.zoomed(), "the stage's is left alone");
    let _ = crate::call::update(&mut app, Event::ZoomTo(None, 1.25));
    assert_eq!(app.call.stream_zoom.scale(), 1.25);

    // Her stream ends: the window closes.
    super::change(&mut app, |state| {
        state.voice.participants[1].streaming = false;
        state.voice.watching.clear();
    });
    assert!(app.call.popouts.is_empty());
}

/// A DM not open rings: its card over the window, by its name.
fn ringing_card(app: &mut App) -> String {
    let mut name = String::new();
    super::change(app, |state| {
        let open = state.selected.clone();
        let room = state
            .rooms
            .iter_mut()
            .find(|room| Some(&room.id) != open.as_ref() && room.person.is_some())
            .expect("a DM");
        let room = std::sync::Arc::make_mut(room);
        room.incoming = true;
        name = room.name.clone();
    });
    assert!(crate::call::dm::incoming_view(app).is_some(), "it rings");
    name
}

#[test]
fn a_press_on_the_incoming_calls_card_drags_it() {
    use crate::app::Message;
    use iced::mouse;
    let (mut app, folder) = preview();
    let name = ringing_card(&mut app);
    let before = crate::call::dm::incoming_corner(&app);
    // Pressed as a person presses it, through the card's widgets: the
    // card swallowed the press before the drag saw it.
    interact(&mut app, |ui| {
        let card = ui.find(name.as_str()).expect("the card");
        ui.point_at(card.visible_bounds().expect("in view").center());
        ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
    });
    assert!(app.call.incoming_drag.is_some(), "the press grabs it");
    let from = app.pressed.get();
    let _ = app.update(Message::Call(Event::DragTo(Point::new(from.x - 100.0, from.y + 40.0))));
    let _ = app.update(Message::Call(Event::Drop));
    let after = crate::call::dm::incoming_corner(&app);
    assert_eq!((after.x, after.y), (before.x - 100.0, before.y + 40.0), "moved with it");
    assert!(
        crate::layout::Layout::read(folder.path()).incoming_at.is_some(),
        "kept"
    );
}

/// Toggle Screen Share's keybind goes live at once, without Share's picker
/// the call's own button opens.
#[test]
fn the_screen_share_keybind_goes_live_without_the_picker() {
    use crate::app::Message;
    use crate::keybinds::Told;
    use yapfast_core::keybinds::Action as Keybind;
    let (mut app, _folder, _room) = in_call();
    let press = |app: &mut App| {
        let count = app.keybinds.count;
        let _ = app.update(Message::Keybinds(count, Told::Toggled(Keybind::ToggleScreenShare)));
        let _ = app.sync();
    };
    press(&mut app);
    assert_eq!(app.call.popup, None, "no picker");
    assert!(
        app.call.share.is_none() && app.call.share_listing.is_none(),
        "nothing listed to pick from"
    );
}

/// A setting's choices close as the pointer leaves both them and the
/// menu, but not on its way across from the menu to them.
#[test]
fn the_share_menus_choices_close_as_the_pointer_leaves() {
    use crate::call::popups::share::Setting;
    let spot = Point::new(300.0, 640.0);
    let (mut app, _folder) = share_menu(Size::new(1200.0, 720.0), spot, sources(3), false);
    point_at(&mut app, "Audio");
    assert_eq!(side(&app), Some(Setting::Audio));
    // The pointer through `points`, one move at a time.
    type Spot = dyn Fn(&mut iced_test::Simulator<'_, crate::app::Message>) -> Point;
    let through = |app: &mut App, points: &[&Spot]| {
        interact(app, |ui| {
            for point in points {
                let at = point(ui);
                ui.point_at(at);
                ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position: at,
                })]);
            }
        });
    };
    let row = |ui: &mut iced_test::Simulator<'_, crate::app::Message>| last(ui, "Audio");
    let choice = |ui: &mut iced_test::Simulator<'_, crate::app::Message>| last(ui, "No audio");
    let away = |_: &mut iced_test::Simulator<'_, crate::app::Message>| Point::new(1190.0, 10.0);
    // Onto the row, across to the choices: they stay.
    through(&mut app, &[&row, &choice]);
    assert_eq!(side(&app), Some(Setting::Audio), "on its choices");
    // Then off them, onto neither: they close.
    through(&mut app, &[&row, &choice, &away]);
    assert_eq!(side(&app), None, "closed");
    // Off the menu with them open, away from them: closed too.
    point_at(&mut app, "Audio");
    assert_eq!(side(&app), Some(Setting::Audio));
    through(&mut app, &[&row, &away]);
    assert_eq!(side(&app), None);
    assert!(app.call.share.is_some(), "the menu stays");
}

/// The quality and frame rate are sliders in the menu too, stopping on
/// the rows' choices.
#[test]
fn the_share_menu_has_quality_and_frame_rate_sliders() {
    use crate::call::ShareEvent;
    let spot = Point::new(300.0, 640.0);
    let (mut app, _folder) = share_menu(Size::new(1200.0, 720.0), spot, sources(3), false);
    assert!(shows(&app, "Stream quality") && shows(&app, "FPS"));
    let _ = crate::call::update(&mut app, Event::Share(ShareEvent::Fps(60)));
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Resolution(voice::Resolution::P720)),
    );
    let share = app.call.share.as_ref().unwrap();
    assert_eq!((share.quality.fps, share.quality.resolution), (60, voice::Resolution::P720));
    assert!(shows(&app, "720p"), "the slider and the row name it");
    // Clicked along each track, it stops on every mark: 30 fps and 720p
    // too, not only the ends.
    let along = |app: &mut App, label: &str, length: f32| {
        let at = places(app, &[label])[0];
        let mut seen = Vec::new();
        // From the label's middle, either way along its track.
        let mut x = -length / 2.0;
        while x <= length / 2.0 {
            interact(app, |ui| {
                ui.point_at(Point::new(at.x + x, at.y + 24.0));
                ui.simulate(iced_test::simulator::click());
            });
            x += 3.0;
            let share = app.call.share.as_ref().expect("the menu stays");
            let now = (share.quality.fps, share.quality.resolution);
            if !seen.contains(&now) {
                seen.push(now);
            }
        }
        seen
    };
    let fps: Vec<u32> = along(&mut app, "FPS", 120.0).into_iter().map(|(fps, _)| fps).collect();
    for wanted in [15, 30, 60] {
        assert!(fps.contains(&wanted), "{wanted} fps among {fps:?}");
    }
    let resolutions: Vec<voice::Resolution> =
        along(&mut app, "Stream quality", 200.0).into_iter().map(|(_, resolution)| resolution).collect();
    for wanted in [voice::Resolution::P480, voice::Resolution::P720, voice::Resolution::P1080] {
        assert!(resolutions.contains(&wanted), "{wanted:?} among {resolutions:?}");
    }
    // A 720p screen's slider stops at what it fills: 480, 720 and its own.
    let count = app.call.share.as_ref().unwrap().count();
    let _ = crate::call::update(
        &mut app,
        Event::Share(ShareEvent::Picture(
            count,
            Source::Display(1),
            crate::call::popups::share::SourcePreview {
                handle: iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
                width: 1280,
                height: 720,
            },
        )),
    );
    let _ = crate::call::update(&mut app, Event::Share(ShareEvent::Pick(0)));
    assert!(shows(&app, "720") && shows(&app, "Max"));
    assert!(!shows(&app, "1080") && !shows(&app, "1440"), "past what it fills");
}

/// Where the DM call panel's grip shows, down the window at `x`: the rows
/// whose pointer is the vertical resizing one, as drawn, between the
/// header and the window's foot, whose edges resize the window.
fn grip_rows(app: &App, x: f32) -> Option<(f32, f32)> {
    use iced::advanced::renderer::Headless as _;
    use iced_test::runtime::UserInterface;
    let mut renderer = iced_test::futures::futures::executor::block_on(iced::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        None,
    ))
    .expect("a headless renderer");
    let mut ui = UserInterface::build(app.view(), app.shell.frame, Default::default(), &mut renderer);
    let mut rows = None::<(f32, f32)>;
    let mut y = 120.0;
    while y < app.shell.frame.height - 20.0 {
        let at = Point::new(x, y);
        let mut messages = Vec::new();
        let (state, _) = ui.update(
            &[iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at })],
            iced::mouse::Cursor::Available(at),
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        let interaction = match state {
            iced_test::runtime::user_interface::State::Updated { mouse_interaction, .. } => {
                mouse_interaction
            }
            iced_test::runtime::user_interface::State::Outdated => iced::mouse::Interaction::None,
        };
        if interaction == iced::mouse::Interaction::ResizingVertically {
            rows = Some(rows.map_or((y, y), |(top, _)| (top, y)));
        }
        y += 0.5;
    }
    rows
}

/// The DM call panel's grip, held, stays under the pointer where it was
/// taken, and follows it by as much as it moves, with Yapfast's own title
/// bar over the window as without: the press is seen under the bar, while
/// the drag's pointer comes from the whole window, and it jumped by the
/// bar's height. Out of the call, its box offering to join drags the same.
#[test]
fn the_dm_call_panels_grip_stays_under_the_pointer() {
    for (own_bar, in_it) in [(false, true), (true, true), (true, false)] {
        let (mut app, _folder, _) = in_call();
        app.shell.own_title_bar = own_bar;
        super::change(&mut app, |state| {
            let riley = state.rooms.iter_mut().find(|room| room.id == "riley").expect("Riley's DM");
            let riley = std::sync::Arc::make_mut(riley);
            riley.capabilities.dm_calls = true;
            riley.people = vec![yapfast_core::chat::VoicePerson {
                id: "riley".into(),
                name: "Riley".into(),
                ..Default::default()
            }];
            if in_it {
                state.voice.room = Some("riley".into());
            }
        });
        app.client.dispatch(Action::Open("riley".into()));
        let _ = app.sync();
        assert_eq!(crate::call::stage::voice_here(&app), in_it);
        let bar = crate::window_bar::bar_height(&app);
        assert_eq!(bar > 0.0, own_bar);
        let x = crate::conversation::chat_left(&app) + 200.0;
        // Each in the window's terms, as the pointer is.
        let grip = |app: &App| grip_rows(app, x).map(|(top, _)| top + bar);
        let top = grip(&app).expect("the grip");
        // The press, as the content under the bar sees it.
        let taken = Point::new(x, top + 1.0);
        app.pressed.set(Point::new(taken.x, taken.y - bar));
        let _ = crate::call::update(&mut app, Event::PanelGrab);
        let _ = crate::call::update(&mut app, Event::DragTo(taken));
        assert_eq!(grip(&app), Some(top), "unmoved, it stays put (own bar {own_bar})");
        let _ = crate::call::update(&mut app, Event::DragTo(Point::new(x, taken.y + 30.0)));
        assert_eq!(grip(&app), Some(top + 30.0), "it follows the pointer");
        let _ = crate::call::update(&mut app, Event::Drop);
        assert_eq!(grip(&app), Some(top + 30.0), "and stays where it was let go");
    }
}

/// What presses across the strip at the window's foot, where the call's
/// controls are, send.
fn controls_presses(app: &App) -> Vec<crate::app::Message> {
    let frame = app.shell.frame;
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), frame, app.view());
    let mut all = Vec::new();
    let mut y = frame.height - 70.0;
    while y < frame.height - 10.0 {
        let mut x = 4.0;
        while x < frame.width {
            ui.point_at(Point::new(x, y));
            ui.simulate([
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)),
            ]);
            x += 8.0;
        }
        y += 8.0;
    }
    all.extend(ui.into_messages());
    all
}

/// Watching someone's stream, the call's controls stop watching it
/// without leaving the call, by a button apart from leaving's.
#[test]
fn the_calls_controls_stop_watching_a_stream_without_leaving() {
    let (mut app, _folder, _) = in_call();
    let stops = |messages: &[crate::app::Message]| {
        messages
            .iter()
            .filter_map(|message| match message {
                crate::app::Message::Call(Event::StopWatching(user)) => Some(user.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(stops(&controls_presses(&app)).is_empty(), "nothing to stop");
    let streamer = "sam".to_owned();
    super::change(&mut app, |state| {
        state.voice.participants.push(voice::Participant {
            id: streamer.clone(),
            user: "Sam".into(),
            person: streamer.clone(),
            local: false,
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            speaking: false,
            connected: true,
            problem: None,
            streaming: true,
            video: None,
            avatar: None,
        });
        state.voice.watching = vec![voice::Watching {
            user: streamer.clone(),
            name: "Them".into(),
            opening: false,
            frames: None,
            viewers: Vec::new(),
        }];
    });
    let presses = controls_presses(&app);
    let stopped = stops(&presses);
    assert!(!stopped.is_empty(), "a control stops watching");
    assert!(stopped.iter().all(|user| *user == streamer));
}

/// The preview's call with Sam in it, streaming, and their stream watched.
fn watching_sam(app: &mut App) {
    super::change(app, |state| {
        state.voice.participants.push(voice::Participant {
            id: "sam".into(),
            user: "Sam".into(),
            person: "sam".into(),
            local: false,
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            speaking: false,
            connected: true,
            problem: None,
            streaming: true,
            video: None,
            avatar: None,
        });
        state.voice.watching = vec![voice::Watching {
            user: "sam".into(),
            name: "Sam".into(),
            opening: false,
            frames: Some(std::sync::Arc::new(
                yapfast_core::frames::Frames::create(64, 36).expect("frames"),
            )),
            viewers: Vec::new(),
        }];
    });
}

/// Where the window's pointer is a hand, in `area`: the last such spot,
/// down then across.
fn pointer_spot(app: &App, area: Rectangle) -> Option<Point> {
    use iced::advanced::renderer::Headless as _;
    use iced_test::runtime::UserInterface;
    let mut renderer = iced_test::futures::futures::executor::block_on(iced::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        None,
    ))
    .expect("a headless renderer");
    let mut ui = UserInterface::build(app.view(), app.shell.frame, Default::default(), &mut renderer);
    let mut found = None;
    let mut y = area.y;
    while y < area.y + area.height {
        let mut x = area.x;
        while x < area.x + area.width {
            let at = Point::new(x, y);
            let mut messages = Vec::new();
            let (state, _) = ui.update(
                &[iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at })],
                iced::mouse::Cursor::Available(at),
                &mut renderer,
                &mut iced::advanced::clipboard::Null,
                &mut messages,
            );
            if let iced_test::runtime::user_interface::State::Updated { mouse_interaction, .. } = state
                && mouse_interaction == iced::mouse::Interaction::Pointer
            {
                found = Some(at);
            }
            x += 4.0;
        }
        y += 4.0;
    }
    found
}

/// A click as the window gets it: the pointer there, then pressed and let
/// go, each a frame of the same widgets.
fn live_click(live: &mut super::editor::Live, app: &mut App, at: Point) {
    live_click_while(live, app, at, |_| {});
}

/// [`live_click`], with `meanwhile` changing the call between the press and
/// its release, as a call does while it's held.
fn live_click_while(
    live: &mut super::editor::Live,
    app: &mut App,
    at: Point,
    meanwhile: impl Fn(&mut App),
) {
    use iced::mouse::{Button, Event as Mouse};
    live.frame(app, &[], at);
    live.frame(app, &[], at);
    live.frame(app, &[iced::Event::Mouse(Mouse::ButtonPressed(Button::Left))], at);
    meanwhile(app);
    live.frame(app, &[], at);
    live.frame(app, &[iced::Event::Mouse(Mouse::ButtonReleased(Button::Left))], at);
}

/// A stream shown large: its full screen button, under the pointer at the
/// tile's foot, works with a click, and so does leaving full screen.
#[test]
fn a_large_streams_full_screen_buttons_work_with_a_click() {
    let (mut app, _folder, _) = in_call();
    watching_sam(&mut app);
    let (slots, _, tiles, _) = crate::call::stage::stage(&app);
    // Without a camera, Sam's stream shows in their own tile.
    let sam = app.client.state().voice.participants.iter().position(|person| person.id == "sam");
    let place = slots
        .iter()
        .position(|slot| {
            matches!(slot, crate::call::stage::Slot::Stream(_))
                || matches!(slot, crate::call::stage::Slot::Person(index) if Some(*index) == sam)
        })
        .expect("Sam's stream");
    let _ = crate::call::update(&mut app, Event::Focus(Some(place)));
    let mut live = super::editor::Live::new();
    let frame = app.shell.frame;
    // The pointer onto the large tile, which shows its buttons.
    let middle = Point::new(frame.width / 2.0, frame.height / 2.0 - 40.0);
    live.frame(&mut app, &[], middle);
    live.frame(&mut app, &[], middle);
    assert_eq!(app.call.pointed, Some(place), "the tile under the pointer {tiles:?}");
    // The lowest hand above the call's controls is its full screen button.
    // The large tile's corner, in the window: the stage starts under the
    // header and the line over the call, right of the sidebar.
    let (_, _, tiles, _) = crate::call::stage::stage(&app);
    let tile = tiles[place];
    let origin = Point::new(
        crate::conversation::chat_left(&app),
        crate::header::HEIGHT + 1.0 + crate::call::stage::CONTROLS - 56.0 - 8.0,
    );
    let above_controls = Rectangle::new(
        Point::new(origin.x + tile.x + tile.width - 70.0, origin.y + tile.y + tile.height - 90.0),
        Size::new(70.0, 110.0),
    );
    let button = pointer_spot(&app, above_controls).expect("the full screen button");
    // Sam starts speaking as it's held: their tile's ring shows.
    live_click_while(&mut live, &mut app, button, |app| {
        super::change(app, |state| {
            for person in &mut state.voice.participants {
                person.speaking |= person.id == "sam";
            }
        });
    });
    assert!(app.call.full, "full screen");
    // Full screen, its button leaves it.
    live.frame(&mut app, &[], middle);
    live.frame(&mut app, &[], middle);
    let whole = Rectangle::new(Point::new(frame.width / 2.0, 0.0), Size::new(frame.width / 2.0 - 8.0, frame.height - 8.0));
    let exit = pointer_spot(&app, whole).expect("the exit button");
    live_click(&mut live, &mut app, exit);
    assert!(!app.call.full, "out of full screen");
}

/// A stream shown large with the members hidden: Show Members, under it,
/// works with a click as the window gets one, pointer onto it first.
#[test]
fn show_members_under_a_large_stream_works_with_a_click() {
    for dm in [false, true] {
        show_members_works_with_a_click(dm);
    }
}

fn show_members_works_with_a_click(dm: bool) {
    use crate::call::stage::MEMBERS_TOGGLE;
    let (mut app, _folder, _) = in_call();
    if dm {
        super::change(&mut app, |state| {
            let riley = state.rooms.iter_mut().find(|room| room.id == "riley").expect("Riley's DM");
            std::sync::Arc::make_mut(riley).capabilities.dm_calls = true;
            state.voice.room = Some("riley".into());
        });
        app.client.dispatch(Action::Open("riley".into()));
        let _ = app.sync();
        assert!(crate::call::stage::dm_stage(&app));
    }
    watching_sam(&mut app);
    let (slots, _, _, _) = crate::call::stage::stage(&app);
    let sam = app.client.state().voice.participants.iter().position(|person| person.id == "sam");
    let place = slots
        .iter()
        .position(|slot| matches!(slot, crate::call::stage::Slot::Person(index) if Some(*index) == sam))
        .expect("Sam's stream");
    let _ = crate::call::update(&mut app, Event::Focus(Some(place)));
    let _ = crate::call::update(&mut app, Event::ToggleMembers);
    assert!(crate::call::members_hidden(&app));
    let pill = {
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.shell.frame, app.view());
        ui.find(iced::widget::Id::new(MEMBERS_TOGGLE)).expect("Show Members").bounds().center()
    };
    let mut live = super::editor::Live::new();
    let frame = app.shell.frame;
    let middle = Point::new(frame.width / 2.0, frame.height / 2.0 - 40.0);
    live.frame(&mut app, &[], middle);
    live.frame(&mut app, &[], middle);
    live_click(&mut live, &mut app, pill);
    assert!(!crate::call::members_hidden(&app), "the members show (in a DM {dm})");
}

/// Out of a DM's call, the button to join it is at the panel's foot where
/// the controls are once in it, however tall the panel is dragged.
#[test]
fn a_dm_calls_join_button_is_where_its_controls_are() {
    let (mut app, _folder, _) = in_call();
    super::change(&mut app, |state| {
        let riley = state.rooms.iter_mut().find(|room| room.id == "riley").expect("Riley's DM");
        let riley = std::sync::Arc::make_mut(riley);
        riley.capabilities.dm_calls = true;
        riley.people = vec![yapfast_core::chat::VoicePerson {
            id: "riley".into(),
            name: "Riley".into(),
            ..Default::default()
        }];
    });
    app.client.dispatch(Action::Open("riley".into()));
    let _ = app.sync();
    let left = crate::conversation::chat_left(&app);
    let middle = (left + crate::conversation::chat_right(&app)) / 2.0;
    for height in [None, Some(160.0), Some(420.0)] {
        app.layout.dm_call_height = height;
        let (grip, _) = grip_rows(&app, left + 200.0).expect("the grip");
        let frame = app.shell.frame;
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), frame, app.view());
        // The controls' buttons are 52 px tall, 16 px over the grip.
        ui.point_at(Point::new(middle, grip - 16.0 - 26.0));
        ui.simulate(iced_test::simulator::click());
        let joins = ui.into_messages().any(|message| {
            matches!(message, crate::app::Message::Call(Event::Answer(room, true)) if &*room == "riley")
        });
        assert!(joins, "{height:?}");
    }
}
