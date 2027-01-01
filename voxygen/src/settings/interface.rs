use crate::{
    hud::{BarNumbers, BuffPosition, CrosshairType, Intro, ShortcutNumbers, XpBar},
    ui::ScaleMode,
};
use common::comp::skillset::SkillGroupKind;
use serde::{Deserialize, Serialize};

/// `InterfaceSettings` contains UI, HUD and Map options.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    pub use_secure_service: bool,
    pub toggle_debug: bool,
    pub toggle_egui_debug: bool,
    pub toggle_hitboxes: bool,
    pub toggle_chat: bool,
    pub slots_use_prefixes: bool,
    pub slots_prefix_switch_point: u32,
    pub sct: bool,
    pub sct_damage_rounding: bool,
    pub sct_dmg_accum_duration: f32,
    pub sct_inc_dmg: bool,
    pub sct_inc_dmg_accum_duration: f32,
    pub speech_bubble_self: bool,
    pub speech_bubble_dark_mode: bool,
    pub speech_bubble_icon: bool,
    pub crosshair_opacity: f32,
    pub crosshair_type: CrosshairType,
    pub intro_show: Intro,
    pub xp_bar: XpBar,
    pub shortcut_numbers: ShortcutNumbers,
    pub buff_position: BuffPosition,
    pub bar_numbers: BarNumbers,
    pub always_show_bars: bool,
    pub enable_poise_bar: bool,
    pub use_health_prefixes: bool,
    pub ui_scale: ScaleMode,
    pub map_zoom: f64,
    pub map_show_topo_map: bool,
    pub map_show_difficulty: bool,
    pub map_show_towns: bool,
    pub map_show_dungeons: bool,
    pub map_show_castles: bool,
    pub map_show_bridges: bool,
    pub map_show_glider_courses: bool,
    pub loading_tips: bool,
    pub map_show_caves: bool,
    pub map_show_trees: bool,
    pub map_show_peaks: bool,
    pub map_show_biomes: bool,
    pub map_show_voxel_map: bool,
    pub map_show_quests: bool,
    pub minimap_show: bool,
    pub minimap_face_north: bool,
    pub minimap_zoom: f64,
    pub minimap_scale: f64,
    pub minimap_colored_player_marker: bool,
    pub accum_experience: bool,
    pub xp_bar_skillgroup: Option<SkillGroupKind>,
    pub row_background_opacity: f32,
    pub toggle_draggable_windows: bool,
    pub toggle_biome_change_popups: bool,
    pub toggle_compact_item_slots: bool,
    pub toggle_hotkey_hints: bool,
    pub pause_menu_overlay_opacity: f32,
    // Android responsive UI (android28). Serde-defaulted so old
    // settings files load unchanged; normalized on load.
    /// Multiplier on the responsive UI scale (0.8..=1.25).
    pub android_ui_scale: f32,
    /// Multiplier on HUD element scale (0.8..=1.25).
    pub android_hud_scale: f32,
    /// Multiplier on text size (0.85..=1.3).
    pub android_text_scale: f32,
    /// Multiplier on touch-control size (0.8..=1.4).
    pub android_touch_scale: f32,
    /// Touch-control opacity (0.3..=1.0). Default solid (James).
    pub android_touch_opacity: f32,
    /// Mirror touch controls (joystick side <-> Sword side).
    pub android_left_handed: bool,
    /// Touch-control inset offset, dp (0..=48).
    pub android_touch_offset_dp: f32,
}

impl InterfaceSettings {
    /// Migration/normalization for existing installations: clamp
    /// new and legacy values into range, replace non-finite ones
    /// with defaults, preserve every other preference.
    /// UI scale with the Android multiplier applied. A larger
    /// multiplier shrinks the reference window, enlarging every
    /// element; desktop returns the stored mode unchanged.
    pub fn effective_ui_scale(&self) -> ScaleMode {
        #[cfg(target_os = "android")]
        {
            let m = f64::from(self.android_ui_scale.clamp(0.8, 1.25));
            match self.ui_scale {
                ScaleMode::RelativeToWindow(dims) => {
                    ScaleMode::RelativeToWindow([dims.x / m, dims.y / m].into())
                },
                ScaleMode::Absolute(scale) => ScaleMode::Absolute(scale * m),
                ScaleMode::DpiFactor => ScaleMode::DpiFactor,
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.ui_scale
        }
    }

    pub fn normalize(&mut self) {
        fn clamp(v: &mut f32, lo: f32, hi: f32, default: f32) {
            if !v.is_finite() {
                *v = default;
            }
            *v = v.clamp(lo, hi);
        }
        clamp(&mut self.android_ui_scale, 0.8, 1.25, 1.0);
        clamp(&mut self.android_hud_scale, 0.8, 1.25, 1.0);
        clamp(&mut self.android_text_scale, 0.85, 1.3, 1.0);
        clamp(&mut self.android_touch_scale, 0.8, 1.4, 1.0);
        clamp(&mut self.android_touch_opacity, 0.3, 1.0, 1.0);
        clamp(&mut self.android_touch_offset_dp, 0.0, 48.0, 0.0);
        if !self.minimap_scale.is_finite() {
            self.minimap_scale = 1.0;
        }
        self.minimap_scale = self.minimap_scale.clamp(0.5, 3.0);
        if !self.map_zoom.is_finite() {
            self.map_zoom = 10.0;
        }
        self.map_zoom = self.map_zoom.clamp(1.0, 40.0);
        if !self.minimap_zoom.is_finite() {
            self.minimap_zoom = 160.0;
        }
        self.minimap_zoom = self.minimap_zoom.clamp(20.0, 640.0);
        // Legacy Android installs saved the old fixed relative
        // scale; it is now the responsive reference, so keep it.
        // Absolute scales outside the slider range are normalized.
        if let ScaleMode::Absolute(scale) = self.ui_scale {
            if !scale.is_finite() {
                self.ui_scale =
                    ScaleMode::RelativeToWindow([1280.0, 720.0].into());
            } else {
                self.ui_scale = ScaleMode::Absolute(scale.clamp(0.5, 2.0));
            }
        }
    }

}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            use_secure_service: false,
            toggle_debug: false,
            toggle_egui_debug: false,
            toggle_hitboxes: false,
            toggle_chat: true,
            slots_use_prefixes: true,
            slots_prefix_switch_point: 5,
            sct: true,
            sct_damage_rounding: false,
            sct_dmg_accum_duration: 0.45,
            sct_inc_dmg: true,
            sct_inc_dmg_accum_duration: 0.45,
            speech_bubble_self: true,
            speech_bubble_dark_mode: false,
            speech_bubble_icon: true,
            crosshair_opacity: 0.6,
            crosshair_type: CrosshairType::Round,
            intro_show: Intro::Show,
            xp_bar: XpBar::Always,
            shortcut_numbers: ShortcutNumbers::On,
            buff_position: BuffPosition::Bar,
            bar_numbers: BarNumbers::Values,
            always_show_bars: false,
            enable_poise_bar: true,
            use_health_prefixes: true,
            #[cfg(not(target_os = "android"))]
            ui_scale: ScaleMode::RelativeToWindow([1920.0, 1080.0].into()),
            #[cfg(target_os = "android")]
            ui_scale: ScaleMode::RelativeToWindow([1280.0, 720.0].into()),
            map_zoom: 10.0,
            map_show_topo_map: true,
            map_show_difficulty: true,
            map_show_towns: true,
            map_show_dungeons: true,
            map_show_castles: false,
            map_show_bridges: false,
            map_show_glider_courses: false,
            loading_tips: true,
            map_show_caves: true,
            map_show_trees: false,
            map_show_peaks: false,
            map_show_biomes: false,
            map_show_voxel_map: true,
            map_show_quests: true,
            minimap_show: true,
            minimap_face_north: true,
            minimap_zoom: 160.0,
            #[cfg(not(target_os = "android"))]
            minimap_scale: 1.5,
            #[cfg(target_os = "android")]
            minimap_scale: 1.0,
            minimap_colored_player_marker: false,
            accum_experience: true,
            xp_bar_skillgroup: Some(SkillGroupKind::General),
            row_background_opacity: 0.025,
            pause_menu_overlay_opacity: 0.6,
            toggle_draggable_windows: true,
            toggle_biome_change_popups: true,
            #[cfg(not(target_os = "android"))]
            toggle_compact_item_slots: false,
            #[cfg(target_os = "android")]
            toggle_compact_item_slots: true,
            #[cfg(not(target_os = "android"))]
            toggle_hotkey_hints: true,
            #[cfg(target_os = "android")]
            toggle_hotkey_hints: false,
            android_ui_scale: 1.0,
            android_hud_scale: 1.0,
            android_text_scale: 1.0,
            android_touch_scale: 1.0,
            android_touch_opacity: 1.0,
            android_left_handed: false,
            android_touch_offset_dp: 0.0,
        }
    }
}

#[cfg(feature = "egui-ui")]
impl InterfaceSettings {
    pub fn egui_enabled(&self) -> bool { self.toggle_egui_debug }
}
