mod accessibility;
mod chat;
mod controls;
mod gameplay;
mod interface;
mod language;
mod networking;
mod sound;
mod video;

use crate::{
    GlobalState,
    hud::{Show, TEXT_COLOR, UI_HIGHLIGHT_0, UI_MAIN, img_ids::Imgs},
    session::settings_change::SettingsChange,
    ui::fonts::Fonts,
};
use conrod_core::{
    Colorable, Labelable, Positionable, Sizeable, Widget, WidgetCommon, color,
    widget::{self, Button, Image, Rectangle, Text},
    widget_ids,
};
use i18n::Localization;

use strum::{EnumIter, IntoEnumIterator};

widget_ids! {
    struct Ids {
        frame,
        panel_fill,
        panel_top,
        panel_bottom,
        panel_left,
        panel_right,
        panel_tl,
        panel_tr,
        panel_bl,
        panel_br,
        settings_bg,
        tabs_align,
        icon,
        settings_close,
        settings_title,
        settings_content_align,

        tabs[],
        interface,
        gameplay,
        controls,
        video,
        sound,
        language,
        chat,
        networking,
        accessibility,
    }
}

/// Android21 fullscreen settings (James): frame fills the
/// screen inside a safe margin, close X top-right. The HUD
/// publishes the X rect from these constants for the touch
/// layer (same pattern as chat X, android15), so the visual
/// and hit-test cannot drift. Margin is from screen edge.
pub const ANDROID_SETTINGS_CLOSE_MARGIN: f64 = 36.0; // sheet inset 28 + 8
pub const ANDROID_SETTINGS_CLOSE_SIZE: f64 = 64.0;
const ANDROID_SETTINGS_FRAME_MARGIN: f64 = 28.0;

const RESET_BUTTONS_HEIGHT: f64 = 34.0;
const RESET_BUTTONS_WIDTH: f64 = 155.0;

#[derive(Debug, EnumIter, PartialEq, Eq)]
pub enum SettingsTab {
    Interface,
    Chat,
    Video,
    Sound,
    Gameplay,
    Controls,
    Lang,
    Networking,
    Accessibility,
}
impl SettingsTab {
    fn name_key(&self) -> &str {
        match self {
            SettingsTab::Interface => "common-interface",
            SettingsTab::Chat => "common-chat",
            SettingsTab::Gameplay => "common-gameplay",
            SettingsTab::Controls => "common-controls",
            SettingsTab::Video => "common-video",
            SettingsTab::Sound => "common-sound",
            SettingsTab::Lang => "common-languages",
            SettingsTab::Networking => "common-networking",
            SettingsTab::Accessibility => "common-accessibility",
        }
    }

    fn title_key(&self) -> &str {
        match self {
            SettingsTab::Interface => "common-interface_settings",
            SettingsTab::Chat => "common-chat_settings",
            SettingsTab::Gameplay => "common-gameplay_settings",
            SettingsTab::Controls => "common-controls_settings",
            SettingsTab::Video => "common-video_settings",
            SettingsTab::Sound => "common-sound_settings",
            SettingsTab::Lang => "common-language_settings",
            SettingsTab::Networking => "common-networking_settings",
            SettingsTab::Accessibility => "common-accessibility_settings",
        }
    }
}

#[derive(WidgetCommon)]
pub struct SettingsWindow<'a> {
    global_state: &'a GlobalState,
    show: &'a Show,
    imgs: &'a Imgs,
    fonts: &'a Fonts,
    localized_strings: &'a Localization,
    server_view_distance_limit: Option<u32>,
    fps: f32,
    #[conrod(common_builder)]
    common: widget::CommonBuilder,
}

impl<'a> SettingsWindow<'a> {
    pub fn new(
        global_state: &'a GlobalState,
        show: &'a Show,
        imgs: &'a Imgs,
        fonts: &'a Fonts,
        localized_strings: &'a Localization,
        server_view_distance_limit: Option<u32>,
        fps: f32,
    ) -> Self {
        Self {
            global_state,
            show,
            imgs,
            fonts,
            localized_strings,
            server_view_distance_limit,
            fps,
            common: widget::CommonBuilder::default(),
        }
    }
}

pub struct State {
    ids: Ids,
}

pub enum Event {
    ChangeTab(SettingsTab),
    Close,
    SettingsChange(SettingsChange),
    ChangeChatSettingsTab(Option<usize>),
    ResetBindingMode,
}

#[derive(Clone)]
pub enum ScaleChange {
    ToAbsolute,
    ToRelative,
    Adjust(f64),
}

impl Widget for SettingsWindow<'_> {
    type Event = Vec<Event>;
    type State = State;
    type Style = ();

    fn init_state(&self, id_gen: widget::id::Generator) -> Self::State {
        State {
            ids: Ids::new(id_gen),
        }
    }

    fn style(&self) -> Self::Style {}

    fn update(self, args: widget::UpdateArgs<Self>) -> Self::Event {
        common_base::prof_span!("SettingsWindow::update");
        let widget::UpdateArgs { state, ui, .. } = args;

        let mut events = Vec::new();
        let android = cfg!(target_os = "android");
        let tab_font_scale = if android { 20 } else { 18 };

        // Android21: fullscreen frame (safe margin), tabs rail
        // left, content fills the rest below the title row.
        // Content widgets keep their own font sizes (readable,
        // not exploded) and scroll_kids vertically; swipe
        // scroll is injected as wheel by the touch layer.
        let (frame_w, frame_h) = if android {
            (
                (ui.win_w - ANDROID_SETTINGS_FRAME_MARGIN * 2.0).max(400.0),
                (ui.win_h - ANDROID_SETTINGS_FRAME_MARGIN * 2.0).max(300.0),
            )
        } else {
            (1052.0, 886.0)
        };
        // Android22: the frame texture's inner divider sits at
        // ~25% of the stretched frame width; the tab rail must
        // span that divider or content crosses it (James's
        // screenshot). Rail = 25% of frame, content starts
        // 24u right of the rail, entirely in the right area.
        let tabs_w = if android {
            (frame_w * 0.25).clamp(280.0, 400.0)
        } else {
            232.0
        };
        let content_top = if android { 76.0 } else { 46.0 };
        let content_h = (frame_h - content_top - 12.0).max(120.0);

        // Frame
        Image::new(self.imgs.settings_bg)
            .w_h(frame_w, frame_h)
            .mid_top_with_margin_on(
                ui.window,
                if android {
                    ANDROID_SETTINGS_FRAME_MARGIN
                } else {
                    5.0
                },
            )
            .color(Some(UI_MAIN))
            .set(state.ids.settings_bg, ui);

        Image::new(self.imgs.settings_frame)
            .w_h(frame_w, frame_h)
            .middle_of(state.ids.settings_bg)
            .color(Some(UI_HIGHLIGHT_0))
            .set(state.ids.frame, ui);


        // Content Alignment
        Rectangle::fill_with(
            [
                if android {
                    (frame_w - tabs_w - 36.0).max(200.0)
                } else {
                    814.0
                },
                if android { content_h } else { 834.0 },
            ],
            color::TRANSPARENT,
        )
        .top_right_with_margins_on(state.ids.frame, content_top, 12.0)
        .set(state.ids.settings_content_align, ui);

        // Tabs Content Alignment
        Rectangle::fill_with(
            [tabs_w, if android { content_h } else { 814.0 }],
            color::TRANSPARENT,
        )
        .top_left_with_margins_on(
            state.ids.frame,
            if android { content_top } else { 44.0 },
            12.0,
        )
        .scroll_kids()
        .scroll_kids_vertically()
        .set(state.ids.tabs_align, ui);

        // Icon
        Image::new(self.imgs.settings)
            .w_h(29.0 * 1.5, 25.0 * 1.5)
            .top_left_with_margins_on(state.ids.frame, 2.0, 1.0)
            .set(state.ids.icon, ui);
        // Title
        Text::new(
            &self
                .localized_strings
                .get_msg(self.show.settings_tab.title_key()),
        )
        .mid_top_with_margin_on(state.ids.frame, 3.0)
        .font_id(self.fonts.cyri.conrod_id)
        .font_size(self.fonts.cyri.scale(29))
        .color(TEXT_COLOR)
        .set(state.ids.settings_title, ui);

        // X-Button
        if Button::image(self.imgs.close_btn)
            .w_h(
                if android {
                    ANDROID_SETTINGS_CLOSE_SIZE
                } else {
                    24.0
                },
                if android {
                    ANDROID_SETTINGS_CLOSE_SIZE
                } else {
                    25.0
                },
            )
            .hover_image(self.imgs.close_btn_hover)
            .press_image(self.imgs.close_btn_press)
            .top_right_with_margins_on(
                state.ids.frame,
                if android {
                    ANDROID_SETTINGS_CLOSE_MARGIN
                        - ANDROID_SETTINGS_FRAME_MARGIN
                } else {
                    0.0
                },
                if android {
                    ANDROID_SETTINGS_CLOSE_MARGIN
                        - ANDROID_SETTINGS_FRAME_MARGIN
                } else {
                    0.0
                },
            )
            .set(state.ids.settings_close, ui)
            .was_clicked()
        {
            events.push(Event::Close);
            events.push(Event::ResetBindingMode); // stop input mapping if window closed
        }

        // Tabs
        if state.ids.tabs.len() < SettingsTab::iter().len() {
            state.update(|s| {
                s.ids
                    .tabs
                    .resize(SettingsTab::iter().len(), &mut ui.widget_id_generator())
            });
        }
        for (i, settings_tab) in SettingsTab::iter().enumerate() {
            let tab_name = self.localized_strings.get_msg(settings_tab.name_key());
            let mut button = Button::image(if self.show.settings_tab == settings_tab {
                self.imgs.selection
            } else {
                self.imgs.nothing
            })
            .w_h(
                if android { tabs_w - 32.0 } else { 230.0 },
                if android { 56.0 } else { 48.0 },
            )
            .hover_image(self.imgs.selection_hover)
            .press_image(self.imgs.selection_press)
            .image_color(color::rgba(1.0, 0.82, 0.27, 1.0))
            .label(&tab_name)
            .label_font_size(self.fonts.cyri.scale(tab_font_scale))
            .label_font_id(self.fonts.cyri.conrod_id)
            .label_color(TEXT_COLOR);

            button = if i == 0 {
                button.mid_top_with_margin_on(
                    state.ids.tabs_align,
                    if android { 4.0 } else { 28.0 },
                )
            } else {
                button.down_from(state.ids.tabs[i - 1], 0.0)
            };

            if button.set(state.ids.tabs[i], ui).was_clicked() {
                events.push(Event::ChangeTab(settings_tab));
                events.push(Event::ResetBindingMode); // stop input mapping if tab changed
            }
        }

        // Content Area
        let global_state = self.global_state;
        let imgs = self.imgs;
        let fonts = self.fonts;
        let localized_strings = self.localized_strings;
        match self.show.settings_tab {
            SettingsTab::Interface => {
                for change in
                    interface::Interface::new(global_state, imgs, fonts, localized_strings)
                        .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                        .wh_of(state.ids.settings_content_align)
                        .set(state.ids.interface, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Chat => {
                for event in
                    chat::Chat::new(global_state, self.show, imgs, fonts, localized_strings)
                        .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                        .wh_of(state.ids.settings_content_align)
                        .set(state.ids.chat, ui)
                {
                    match event {
                        chat::Event::ChatChange(change) => {
                            events.push(Event::SettingsChange(change.into()));
                        },
                        chat::Event::ChangeChatSettingsTab(index) => {
                            events.push(Event::ChangeChatSettingsTab(index));
                        },
                    }
                }
            },
            SettingsTab::Gameplay => {
                for change in gameplay::Gameplay::new(global_state, imgs, fonts, localized_strings)
                    .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                    .wh_of(state.ids.settings_content_align)
                    .set(state.ids.gameplay, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Controls => {
                for change in controls::Controls::new(global_state, imgs, fonts, localized_strings)
                    .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                    .wh_of(state.ids.settings_content_align)
                    .set(state.ids.controls, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Video => {
                for change in video::Video::new(
                    global_state,
                    imgs,
                    fonts,
                    localized_strings,
                    self.server_view_distance_limit,
                    self.fps,
                )
                .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                .wh_of(state.ids.settings_content_align)
                .set(state.ids.video, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Sound => {
                for change in sound::Sound::new(global_state, imgs, fonts, localized_strings)
                    .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                    .wh_of(state.ids.settings_content_align)
                    .set(state.ids.sound, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Lang => {
                for change in language::Language::new(global_state, imgs, fonts, localized_strings)
                    .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                    .wh_of(state.ids.settings_content_align)
                    .set(state.ids.language, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Networking => {
                for change in networking::Networking::new(
                    global_state,
                    imgs,
                    fonts,
                    localized_strings,
                    self.server_view_distance_limit,
                )
                .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                .wh_of(state.ids.settings_content_align)
                .set(state.ids.networking, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
            SettingsTab::Accessibility => {
                for change in
                    accessibility::Accessibility::new(global_state, imgs, fonts, localized_strings)
                        .top_left_with_margins_on(state.ids.settings_content_align, 0.0, 0.0)
                        .wh_of(state.ids.settings_content_align)
                        .set(state.ids.accessibility, ui)
                {
                    events.push(Event::SettingsChange(change.into()));
                }
            },
        }

        events
    }
}
