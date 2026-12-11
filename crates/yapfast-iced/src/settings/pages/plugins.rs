//! Plugins: Gravecord's plugins, built in, each with its own switch.

use iced::{Element, widget::container};
use serde_json::Value;

use super::{Pref, pref};
use crate::plugin_options::{self, Kind};
use crate::settings::{Card, Drop, Event, Key, Page};
use crate::{app::Message, controls, form, pictures::Icon};

impl<'a> Page<'a> {
    pub(in crate::settings) fn plugins_page(self) -> Element<'a, Message> {
        let look = self.cx.look;
        let layout = self.cx.layout;
        let mut plugins = self.card(Card::Plugins);
        plugins = plugins.push(self.flip(Key::JumpToTop, layout.plugin_jump_to_top, Pref::JumpToTop));
        plugins = plugins.push(self.flip(Key::ClearUrls, layout.plugin_clear_urls, Pref::ClearUrls));
        plugins = plugins.push(self.flip(Key::NoTypingAnimation, layout.plugin_no_typing_animation, Pref::NoTypingAnimation));
        plugins = plugins.push(self.flip(Key::OpenInApp, layout.plugin_open_in_app, Pref::OpenInApp));
        plugins = plugins.extend(self.plugin_options("OpenInApp"));
        plugins = plugins.push(self.flip(Key::NoButtonTooltips, layout.plugin_no_button_tooltips, Pref::NoButtonTooltips));
        plugins = plugins.push(self.flip(Key::SearchFix, layout.plugin_search_fix, Pref::SearchFix));
        plugins = plugins.push(self.flip(Key::TranslatePlugin, layout.plugin_translate, Pref::Translate));
        plugins = plugins.extend(self.plugin_options("Translate"));
        plugins = plugins.push(self.flip(Key::ZipPreview, layout.plugin_zip_preview, Pref::ZipPreview));
        plugins = plugins.push(self.flip(Key::ClipUpload, layout.plugin_clip_upload, Pref::ClipUpload));
        plugins = plugins.extend(self.plugin_options("ClipUpload"));
        plugins = plugins.push(self.flip(Key::MessageLogger, layout.plugin_message_logger, Pref::MessageLogger));
        plugins = plugins.extend(self.plugin_options("MessageLoggerEnhanced"));
        plugins = plugins.push(self.flip(Key::BetterMutualServers, layout.plugin_better_mutual_servers, Pref::BetterMutualServers));
        plugins = plugins.extend(self.plugin_options("BetterMutualServers"));
        plugins = plugins.push(self.flip(Key::HideActiveNow, layout.plugin_hide_active_now, Pref::HideActiveNow));
        plugins = plugins.push(self.flip(Key::ColorSighted, layout.plugin_color_sighted, Pref::ColorSighted));
        form::sections(plugins.view(look))
    }

    /// A plugin's options, by its Gravecord name: a row that shows them or
    /// hides them, then, while shown, a row each, drawn by its kind.
    fn plugin_options(self, name: &'static str) -> Vec<Element<'a, Message>> {
        let Some(plugin) = plugin_options::plugin(name) else {
            return Vec::new();
        };
        let look = self.cx.look;
        let theme = look.theme;
        let layout = self.cx.layout;
        let open = self.s.plugin_open == Some(name);
        let mut rows = vec![
            form::setting(if open { "Hide options" } else { "Options" })
                .end(look.glyph(
                    if open { Icon::ChevronUp } else { Icon::ChevronDown },
                    16,
                    theme.secondary,
                ))
                .press(crate::app::settings(Event::PluginOpen(name)))
                .view(look),
        ];
        if !open {
            return rows;
        }
        let set = move |key: &'static str, value: Value| pref(Pref::PluginOption(name, key, value));
        for opt in plugin.options {
            let key = opt.key;
            let row = form::setting(opt.label).hint(opt.hint);
            let row = match opt.kind {
                Kind::Toggle(_) => {
                    let on = plugin_options::on(layout, name, key);
                    row.switch(theme, on, Some(set(key, Value::Bool(!on))))
                }
                Kind::Slider {
                    least, most, step, ..
                } => {
                    let value = plugin_options::number(layout, name, key);
                    row.end(self.end_slider(
                        controls::slider(opt.label, value - least, most - least, move |at| {
                            set(key, Value::from(at + least))
                        })
                        .step(step),
                    ))
                }
                Kind::Text { placeholder, .. } => {
                    let value = plugin_options::words(layout, name, key);
                    let field = form::field(theme, key, placeholder, value)
                        .on_input(move |text| set(key, Value::String(text)));
                    // The field borrows the saved text, which lives in the layout.
                    let field: Element<'a, Message> = field.into();
                    row.end(container(field).width(form::ROW_END))
                }
                Kind::Choice { .. } => {
                    let choices = plugin_options::choices(name, opt);
                    let chosen = plugin_options::words(layout, name, key);
                    let current = choices
                        .iter()
                        .position(|(code, _)| *code == chosen)
                        .unwrap_or(0);
                    let names: Vec<&str> = choices.iter().map(|(_, label)| *label).collect();
                    row.end(self.end_choice(
                        Drop::PluginOption(name, key),
                        &names,
                        current,
                        form::ROW_END,
                        true,
                        move |at| set(key, Value::from(choices[at].0)),
                    ))
                }
            };
            rows.push(row.view(look));
        }
        rows
    }
}
