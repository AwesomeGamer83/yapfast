//! Plugins: Gravecord's plugins, built in, each with its own switch.

use iced::Element;

use super::Pref;
use crate::settings::{Card, Key, Page};
use crate::{app::Message, form};

impl<'a> Page<'a> {
    pub(in crate::settings) fn plugins_page(self) -> Element<'a, Message> {
        let look = self.cx.look;
        let layout = self.cx.layout;
        let plugins = self
            .card(Card::Plugins)
            .push(self.flip(Key::JumpToTop, layout.plugin_jump_to_top, Pref::JumpToTop))
            .push(self.flip(Key::ClearUrls, layout.plugin_clear_urls, Pref::ClearUrls))
            .push(self.flip(
                Key::NoTypingAnimation,
                layout.plugin_no_typing_animation,
                Pref::NoTypingAnimation,
            ))
            .push(self.flip(Key::OpenInApp, layout.plugin_open_in_app, Pref::OpenInApp))
            .push(self.flip(
                Key::NoButtonTooltips,
                layout.plugin_no_button_tooltips,
                Pref::NoButtonTooltips,
            ))
            .push(self.flip(Key::SearchFix, layout.plugin_search_fix, Pref::SearchFix))
            .push(self.flip(Key::TranslatePlugin, layout.plugin_translate, Pref::Translate))
            .push(self.flip(Key::ZipPreview, layout.plugin_zip_preview, Pref::ZipPreview))
            .push(self.flip(Key::ClipUpload, layout.plugin_clip_upload, Pref::ClipUpload))
            .push(self.flip(
                Key::MessageLogger,
                layout.plugin_message_logger,
                Pref::MessageLogger,
            ))
            .push(self.flip(
                Key::BetterMutualServers,
                layout.plugin_better_mutual_servers,
                Pref::BetterMutualServers,
            ))
            .push(self.flip(
                Key::HideActiveNow,
                layout.plugin_hide_active_now,
                Pref::HideActiveNow,
            ))
            .push(self.flip(
                Key::ColorSighted,
                layout.plugin_color_sighted,
                Pref::ColorSighted,
            ));
        form::sections(plugins.view(look))
    }
}
