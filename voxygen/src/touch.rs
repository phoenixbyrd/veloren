//! Native touch controls for Android (also compiled on desktop so the
//! state machine is type-checked everywhere; only fed events on Android).
//!
//! Android7: James's marked-up screenshot spec. Guessable
//! gestures (rationale in ANDROID.md):
//!   left drag             -> floating joystick, spawns at touch
//!                            point on left side (base clamped
//!                            above the Sneak/Glide button row)
//!   joystick full push    -> run; spectate boost (glide is
//!                            button-only, no glide gesture)
//!   double-tap joystick   -> Crawl toggle
//!   right drag            -> look (drag the world around)
//!   tap right side        -> Jump (James android17; same
//!                            Jump/SwimUp/WallJump inputs the old
//!                            Jump button emitted), UNLESS the
//!                            tap lands on a prompted
//!                            interactable itself (android20:
//!                            talk/sit/rest/open/collect only
//!                            when tapping the object/character;
//!                            tap elsewhere near a prompt still
//!                            jumps; riding/sitting tap anywhere
//!                            deactivates). Screen tap never
//!                            swings.
//!   double-tap right      -> Roll/dodge (direction from joystick;
//!                            first tap jumps/interacts)
//!   long hold right       -> Block held ONLY if sword drawn
//!                            (Block auto-draws via handle_wield;
//!                            sheathed long-hold does nothing), release
//!                            or drag ends it; drag looks. Sword
//!                            activates ONLY from the Sword button:
//!                            look drags never attack/draw.
//!   pinch anywhere        -> camera zoom (android29, James:
//!                            exactly like Zeetures, whole
//!                            screen, not one side; two
//!                            non-button fingers, smooth
//!                            finger-distance ratio, first/
//!                            last touches inert, joystick
//!                            cancels cleanly)
//!   tap chat feed         -> open chat window
//!   swipe across hotbar   -> prev/next slot
//!   long-press hotbar     -> use slot
//!   swipe in from left    -> open action bar
//!   tap hotbar slot       -> select slot
//! Sword button (bottom-right, replaces Attack): tap swings
//! every press (James android11) — sheathed+tap draws and
//! swings, drawn+tap swings, rapid taps all swing. Long hold
//! on the button (500ms still) sheathes (James android16,
//! replacing double-tap sheath); sheathed long hold does
//! nothing. Tap fires on release, hold fires from tick, so a
//! look swipe starting on it is ignored. Swing is Sword
//! button only; screen tap jumps (android17).
//! Labelled buttons: Sword only bottom-right, Sneak/Glide
//! bottom-left, one-row action bar (Menu Chat Map Bag Craft
//! Diary Social Settings Trade Lantern). Removed from touch UI:
//! Controls, Cmd, Mount, Stay, Swap, Select, Sit, Dance, Greet,
//! Walk, AutoWalk, FreeLook, Camera, Skill (Secondary), plus
//! android6's keyboard-only removals.

use crate::{
    game_input::GameInput,
    window::{AnalogGameInput, Event},
};
use hashbrown::HashMap;
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::Instant,
};

/// Persisted Android touch settings (android28), published by the
/// HUD from InterfaceSettings each frame. Defaults preserve the
/// settled android27 layout exactly: scale 1, solid, right-handed.
static TOUCH_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static TOUCH_OPACITY_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static TOUCH_OFFSET_DP_BITS: AtomicU32 = AtomicU32::new(0.0f32.to_bits());
static LEFT_HANDED: AtomicBool = AtomicBool::new(false);

pub fn set_touch_settings(scale: f32, opacity: f32, offset_dp: f32, left_handed: bool) {
    TOUCH_SCALE_BITS.store(scale.clamp(0.8, 1.4).to_bits(), Ordering::Relaxed);
    TOUCH_OPACITY_BITS.store(opacity.clamp(0.3, 1.0).to_bits(), Ordering::Relaxed);
    TOUCH_OFFSET_DP_BITS.store(offset_dp.clamp(0.0, 48.0).to_bits(), Ordering::Relaxed);
    LEFT_HANDED.store(left_handed, Ordering::Relaxed);
}
pub fn touch_opacity() -> f32 {
    f32::from_bits(TOUCH_OPACITY_BITS.load(Ordering::Relaxed)).clamp(0.3, 1.0)
}
fn touch_scale() -> f32 {
    f32::from_bits(TOUCH_SCALE_BITS.load(Ordering::Relaxed)).clamp(0.8, 1.4)
}
fn touch_offset_dp() -> f32 {
    f32::from_bits(TOUCH_OFFSET_DP_BITS.load(Ordering::Relaxed)).clamp(0.0, 48.0)
}
pub fn left_handed() -> bool { LEFT_HANDED.load(Ordering::Relaxed) }
use vek::Vec2;

/// Sword-button long hold (still, <20dp travel) sheathes.
const SWORD_HOLD_MS: u128 = 500;
/// Screen tap disambiguation, James android18/19: one tap
/// jumps, a quick double tap rolls WITHOUT jumping. First
/// tap (no prompt in range) waits TAP_JUMP_DELAY_MS; a
/// second tap starting inside that window cancels the jump
/// and rolls on release; no second tap, jump fires after
/// the delay. Prompt taps are immediate (no delay).
/// Tap forgiveness: tap<450ms, travel<24dp, no distance
/// limit between taps (whole right side). Trade-off: jump
/// latency is the delay; android18's 300ms felt too slow
/// on his phone, android19's 150ms still did, so
/// android20 used 125ms; android21 cuts to 100ms (James's
/// call). Immediate jump + cancel-on-double-tap was
/// investigated and rejected: jump is a server-side
/// physics impulse (handle_jump emits LocalEvent::Jump),
/// so zeroing upward velocity client-side would desync
/// from the server. His double-tap gaps run 60-122ms,
/// typical ~100; a held second tap still rolls. Gap vs
/// window is logged.
const TAP_MAX_MS: u128 = 450;
const TAP_MAX_TRAVEL_DP: f32 = 24.0;
const TAP_JUMP_DELAY_MS: u64 = 100;
/// Roll held longer than other pulses so a second tap made
/// while airborne from the first tap's jump still registers
/// on landing (Idle handles Roll with no grounded gate, but
/// the press must survive until a tick samples it).
const ROLL_HOLD_MS: u64 = 350;
/// Minimum tap-target radius for a prompted interactable
/// (James android20: interact only when the tap lands on
/// the object/character itself). Larger entities project
/// a larger radius; this floor keeps small objects
/// tappable.
const PROMPT_TAP_MIN_RADIUS_DP: f32 = 80.0;

/// A prompted interactable projected to screen space by
/// the session each tick. Centre is a fraction of screen
/// size (x right, y down); radius is a fraction of screen
/// height from the entity/block's projected size.
#[derive(Clone, Copy, Debug)]
pub struct PromptTarget {
    pub input: GameInput,
    pub center: Vec2<f32>,
    pub radius_frac_h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchRole {
    Joystick,
    Look,
    Button(GameInput),
    Sword,
    Tutorial,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchAction {
    Input(GameInput),
    Sword,
    Tutorial,
    /// Toggle the action bar.
    Drawer,
    /// Kept for API compatibility; the bar is no longer paged.
    DrawerNext,
}

/// Action-bar contents (android7, James red-X markup): one row.
pub const DRAWER_ITEMS: &[(GameInput, &str)] = &[
    (GameInput::Escape, "Menu"),
    (GameInput::Chat, "Chat"),
    (GameInput::Map, "Map"),
    (GameInput::Inventory, "Bag"),
    (GameInput::Crafting, "Craft"),
    (GameInput::Diary, "Diary"),
    (GameInput::Social, "Social"),
    (GameInput::Settings, "Settings"),
    (GameInput::Trade, "Trade"),
    (GameInput::ToggleLantern, "Lantern"),
];

/// Touch button name for in-world prompts on Android.
pub fn button_label(input: GameInput) -> Option<&'static str> {
    Some(match input {
        GameInput::Interact => "Tap",
        GameInput::Mount => "Tap",
        GameInput::Sit => "Tap",
        GameInput::Trade => "Trade (Bar)",
        GameInput::ToggleWield => "Sword",
        GameInput::Primary => "Sword",
        GameInput::Block => "Hold",
        GameInput::Roll => "Double-tap",
        GameInput::Jump => "Tap",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug)]
struct Pointer {
    role: TouchRole,
    origin: Vec2<f32>,
    current: Vec2<f32>,
    started: Instant,
    max_dist: f32,
    /// Gesture already fired for this pointer (swipe/hold/edge).
    fired: bool,
    /// Input currently held by this pointer (Block via hold-still,
    /// Primary via held Sword button).
    held_input: Option<GameInput>,
    /// Joystick draw base (clamped above Sneak/Glide row); movement
    /// math uses the real touch origin so spawning never walks.
    joy_base: Vec2<f32>,
    dp: f32,
    frac: Vec2<f32>,
    size: Vec2<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct TouchControl {
    pub action: TouchAction,
    pub label: &'static str,
    pub center: Vec2<f32>,
    pub radius: f32,
    pub half: Vec2<f32>,
    pub utility: bool,
}

#[derive(Clone, Copy, Debug)]
struct PinchCandidate {
    ids: (u64, u64),
    pos0: (Vec2<f32>, Vec2<f32>),
    dist0: f32,
    mid0: Vec2<f32>,
}

pub struct TouchControls {
    pointers: HashMap<u64, Pointer>,
    pub joystick: Option<(Vec2<f32>, Vec2<f32>, f32)>,
    pub pressed: Vec<GameInput>,
    boost: bool,
    /// Sword drawn state, republished by HUD from the client each
    /// frame; also toggled locally on draw/sheath taps.
    pub sword_drawn: bool,
    pub drawer_open: bool,
    pub drawer_page: u8,
    pinch_dist: Option<f32>,
    /// Active whole-screen pinch pair (android29).
    pinch_ids: Option<(u64, u64)>,
    /// Two non-button fingers down, not yet a pinch: baseline
    /// positions/distance/midpoint when the second landed.
    /// Becomes a pinch when both fingers move and the distance
    /// change dominates midpoint movement (spread/pinch, not
    /// twin-stick joystick + look drag, where the midpoint
    /// travels with the look finger).
    pinch_candidate: Option<PinchCandidate>,
    /// Riding/sitting: tap anywhere deactivates (unmount/
    /// stand), republished by the session each tick.
    pub prompt_deactivate: bool,
    /// Prompted interactables projected to screen space,
    /// republished by the session each tick (same input_map
    /// tap resolution uses). A tap triggers the interact
    /// ONLY if it lands on the object/character itself
    /// (James android20); a tap elsewhere is a normal
    /// jump/roll tap even when a prompt is in range.
    pub prompt_targets: Vec<PromptTarget>,
    /// Pending single-tap jump: (fire time, first tap end).
    /// Cancelled by a second tap (roll) or modal/death.
    pending_jump: Option<(Instant, Instant)>,
    /// Second tap currently down while a jump is pending:
    /// holds the jump past its fire time until release
    /// decides roll (tap) vs cancel (drag/hold).
    second_tap_down: Option<u64>,
    last_joystick_tap: Option<Instant>,
    /// Primary held briefly after a Sword-button tap so the
    /// swing registers even when the tap also drew the sword.
    primary_until: Option<Instant>,
    /// Sheath attempt time after a Sword-button long hold.
    sheath_at: Option<Instant>,
    /// ToggleWield held briefly so the game samples the press.
    /// A same-frame press+release pulse never registered
    /// (android12 log: sheath fired, sword stayed out; draw
    /// only worked via Primary auto-wield).
    wield_until: Option<Instant>,
    /// Sheath retry deadline: Unwield is a no-op outside the
    /// Wielding state (common states/behavior.rs default), so a
    /// ToggleWield landing mid-swing (BasicMelee) is dropped.
    /// Retry every 400ms until the republished drawn state is
    /// false or this deadline passes.
    sheath_retry_until: Option<Instant>,
    sheath_next_try: Option<Instant>,
    /// Held pulses (Roll/Crawl): same-frame press+release is
    /// queued then cancelled before the character tick samples
    /// it, so double-tap roll never fired. Hold 200ms.
    held_pulses: Vec<(GameInput, Instant)>,
    first_seen: Option<Instant>,
}

impl Default for TouchControls {
    fn default() -> Self {
        Self {
            pointers: HashMap::new(),
            joystick: None,
            pressed: Vec::new(),
            boost: false,
            sword_drawn: false,
            drawer_open: false,
            drawer_page: 0,
            pinch_dist: None,
            pinch_ids: None,
            pinch_candidate: None,
            prompt_deactivate: false,
            prompt_targets: Vec::new(),
            pending_jump: None,
            second_tap_down: None,
            last_joystick_tap: None,
            primary_until: None,
            sheath_at: None,
            wield_until: None,
            sheath_retry_until: None,
            sheath_next_try: None,
            held_pulses: Vec::new(),
            first_seen: None,
        }
    }
}

impl TouchControls {
    pub fn new() -> Self { Self::default() }

    /// First-session gesture hint visibility (45s from first touch
    /// layout draw each session; HUD renders the text).
    pub fn hint_visible(&mut self) -> bool {
        let start = *self.first_seen.get_or_insert_with(Instant::now);
        start.elapsed().as_secs() < 45
    }

    /// Layout: one small Bar toggle top-left, compact two-row action
    /// bar when open, 5-button instant cluster bottom-right, invisible
    /// hotbar targets. Top-left utility row is gone (in the bar).
    pub fn layout(
        size: Vec2<f32>,
        dp: f32,
        inset: [f32; 4],
        tutorial: bool,
        dead: bool,
        drawer: bool,
        _drawer_page: u8,
    ) -> Vec<TouchControl> {
        // Persisted touch scale/offset (android28); defaults are
        // the settled layout. Hotbar targets below use screen
        // units, not dp, so they stay glued to the drawn slots.
        let dp = dp.max(1.0) * touch_scale();
        let offset = touch_offset_dp() * dp.max(1.0);
        let (w, h) = (size.x, size.y);
        let right = w - inset[2] - offset;
        let bottom = h - inset[3] - offset;
        let top = inset[1] + offset;
        let left = inset[0] + offset;
        let mut controls = Vec::new();
        // Bar toggle, top-left corner. Icon-only square buttons
        // everywhere (James android12: remove all text from
        // buttons); labels stay as internal ids for tests/help.
        controls.push(TouchControl {
            action: TouchAction::Drawer,
            label: if drawer { "Close" } else { "Actions" },
            center: Vec2::new(left + 32.0 * dp, top + 32.0 * dp),
            radius: 24.0 * dp,
            half: Vec2::new(24.0 * dp, 24.0 * dp),
            utility: true,
        });
        if drawer {
            // One compact row below the toggle (10 items).
            let cols = DRAWER_ITEMS.len();
            let gap = 4.0 * dp;
            let bw = (((right - left) - 16.0 * dp - gap * (cols as f32 - 1.0))
                / cols as f32)
                .min(56.0 * dp);
            let bh = bw;
            let x0 = left + 8.0 * dp;
            let y0 = top + 64.0 * dp;
            for (i, (input, label)) in DRAWER_ITEMS.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                controls.push(TouchControl {
                    action: TouchAction::Input(*input),
                    label,
                    center: Vec2::new(
                        x0 + bw / 2.0 + col as f32 * (bw + gap),
                        y0 + bh / 2.0 + row as f32 * (bh + gap),
                    ),
                    radius: bh / 2.0,
                    half: Vec2::new(bw / 2.0, bh / 2.0),
                    utility: true,
                });
            }
        }
        // Cluster bottom-right: Sword only (James android17:
        // Jump = single screen tap, Roll = double-tap screen,
        // so Jump/Dodge buttons removed). Interact is tap near
        // a prompt, Block is hold-still, Skill removed.
        let big = 30.0 * dp; // 60dp Sword
        controls.push(TouchControl {
            action: TouchAction::Sword,
            label: "Sword",
            center: Vec2::new(right - 44.0 * dp, bottom - 44.0 * dp),
            radius: big,
            half: Vec2::new(big, big),
            utility: false,
        });
        // Sneak/Glide bottom-left; joystick spawns above this row.
        for (input, label, dx) in [
            (GameInput::Sneak, "Sneak", 32.0),
            (GameInput::Glide, "Glide", 88.0),
        ] {
            controls.push(TouchControl {
                action: TouchAction::Input(input),
                label,
                center: Vec2::new(left + dx * dp, bottom - 32.0 * dp),
                radius: 24.0 * dp,
                half: Vec2::new(24.0 * dp, 24.0 * dp),
                utility: false,
            });
        }
        // Hotbar tap targets (invisible, over drawn slots).
        let unit = h / 720.0;
        let slot_inputs = [
            GameInput::Slot1,
            GameInput::Slot2,
            GameInput::Slot3,
            GameInput::Slot4,
            GameInput::Slot5,
            GameInput::Slot6,
            GameInput::Slot7,
            GameInput::Slot8,
            GameInput::Slot9,
            GameInput::Slot10,
        ];
        for (i, input) in slot_inputs.into_iter().enumerate() {
            let offset = if i < 5 {
                i as f32 * 43.0
            } else {
                301.0 + (i - 5) as f32 * 43.0
            };
            controls.push(TouchControl {
                action: TouchAction::Input(input),
                label: "",
                center: Vec2::new(
                    w / 2.0 + (offset + 20.0 - 256.5) * unit,
                    h - 30.0 * unit,
                ),
                radius: 20.0 * unit,
                half: Vec2::new(21.5 * unit, 30.0 * unit),
                utility: false,
            });
        }
        if dead {
            controls.push(TouchControl {
                action: TouchAction::Input(GameInput::Respawn),
                label: "Respawn",
                center: Vec2::new(w / 2.0, h * 0.84),
                radius: 32.0 * dp,
                half: Vec2::new(32.0 * dp, 32.0 * dp),
                utility: false,
            });
        }
        if left_handed() {
            // Mirror gameplay controls only; hotbar/Respawn stay
            // centred. Joystick side is handled in started().
            for c in controls.iter_mut() {
                if !c.label.is_empty() && c.label != "Respawn" {
                    c.center.x = w - c.center.x;
                }
            }
        }
        if tutorial {
            controls.push(TouchControl {
                action: TouchAction::Tutorial,
                label: "Tutorial",
                center: Vec2::new(w * 0.20, h * 0.45),
                radius: 36.0 * dp,
                half: Vec2::new(36.0 * dp, 36.0 * dp),
                utility: false,
            });
        }
        controls
    }

    fn joystick_radius(dp: f32) -> f32 { 38.0 * dp.max(1.0) }

    fn aliased_inputs(input: GameInput) -> &'static [GameInput] {
        match input {
            GameInput::Jump => &[GameInput::Jump, GameInput::SwimUp, GameInput::WallJump],
            GameInput::Roll => &[GameInput::Roll, GameInput::SwimDown, GameInput::CancelClimb],
            _ => &[],
        }
    }

    fn emit_button(&mut self, input: GameInput, state: bool, events: &mut Vec<Event>) {
        let aliased = Self::aliased_inputs(input);
        if aliased.is_empty() {
            events.push(Event::InputUpdate(input, state));
        } else {
            for input in aliased {
                events.push(Event::InputUpdate(*input, state));
            }
        }
    }

    fn pulse(&mut self, input: GameInput, events: &mut Vec<Event>) {
        self.emit_button(input, true, events);
        self.emit_button(input, false, events);
    }

    /// Press and hold 200ms (tick releases) so the character
    /// tick samples it. Roll/Crawl go through the client input
    /// queue: StartInput + CancelInput in the same frame cancel
    /// out before Idle/Wielding ever sees Roll pressed
    /// (double-tap roll, James android13). Dodge button holds
    /// until finger release, which is why it worked.
    fn held_pulse(&mut self, input: GameInput, events: &mut Vec<Event>) {
        self.held_pulse_ms(input, 200, events);
    }

    fn held_pulse_ms(&mut self, input: GameInput, ms: u64, events: &mut Vec<Event>) {
        tracing::info!(target: "touch_gesture", "held pulse {:?} {}ms", input, ms);
        if !self.pressed.contains(&input) {
            self.pressed.push(input);
            self.emit_button(input, true, events);
        }
        self.held_pulses
            .push((input, Instant::now() + std::time::Duration::from_millis(ms)));
    }

    /// Begin sheathing after a Sword-button long hold: release
    /// Primary first (a queued swing re-wields via
    /// handle_wield, and Unwield is a no-op mid-BasicMelee),
    /// attempt on the next tick, retry until the republished
    /// drawn state is false (android14 logic).
    fn begin_sheath(&mut self, now: Instant, events: &mut Vec<Event>) {
        tracing::info!(target: "touch_gesture", "sword long hold -> sheath");
        self.primary_until = None;
        if self.pressed.contains(&GameInput::Primary) {
            self.pressed.retain(|i| *i != GameInput::Primary);
            events.push(Event::InputUpdate(GameInput::Primary, false));
        }
        self.sheath_at = Some(now);
        self.sheath_retry_until =
            Some(now + std::time::Duration::from_millis(3000));
    }

    /// Press ToggleWield and hold it 150ms (tick releases) so
    /// the game actually samples the toggle.
    fn press_toggle_wield(&mut self, events: &mut Vec<Event>) {
        if !self.pressed.contains(&GameInput::ToggleWield) {
            self.pressed.push(GameInput::ToggleWield);
            events.push(Event::InputUpdate(GameInput::ToggleWield, true));
        }
        self.wield_until =
            Some(Instant::now() + std::time::Duration::from_millis(150));
    }

    /// Record a pinch candidate when exactly two non-button
    /// fingers (joystick/look, anywhere on screen) are down.
    fn note_pinch_candidate(&mut self) {
        if self.pinch_ids.is_some() {
            return;
        }
        let fingers: Vec<(u64, Vec2<f32>)> = self
            .pointers
            .iter()
            .filter(|(_, p)| matches!(p.role, TouchRole::Joystick | TouchRole::Look))
            .map(|(id, p)| (*id, p.current))
            .collect();
        if fingers.len() == 2 {
            let (a, b) = (fingers[0], fingers[1]);
            self.pinch_candidate = Some(PinchCandidate {
                ids: (a.0, b.0),
                pos0: (a.1, b.1),
                dist0: (a.1 - b.1).magnitude(),
                mid0: (a.1 + b.1) / 2.0,
            });
        }
    }

    /// Activate whole-screen pinch: cancel joystick/look/tap
    /// cleanly, both touches inert, zoom by the full ratio
    /// from the candidate baseline (Zeetures smooth ratio).
    fn activate_pinch(
        &mut self,
        cand: PinchCandidate,
        dist: f32,
        events: &mut Vec<Event>,
    ) {
        self.pinch_candidate = None;
        self.pinch_ids = Some(cand.ids);
        self.pinch_dist = Some(dist);
        self.pending_jump = None;
        self.second_tap_down = None;
        if self.joystick.take().is_some() {
            events.push(Event::AnalogGameInput(AnalogGameInput::MovementX(0.0)));
            events.push(Event::AnalogGameInput(AnalogGameInput::MovementY(0.0)));
        }
        if self.boost {
            self.boost = false;
            events.push(Event::InputUpdate(GameInput::SpectateSpeedBoost, false));
        }
        for id in [cand.ids.0, cand.ids.1] {
            if let Some(p) = self.pointers.get_mut(&id) {
                p.fired = true;
                if let Some(input) = p.held_input.take() {
                    self.pressed.retain(|i| *i != input);
                    events.push(Event::InputUpdate(input, false));
                }
            }
        }
        tracing::info!(
            target: "touch_gesture",
            "camera pinch start whole-screen dist0={:.0} dist={dist:.0}",
            cand.dist0
        );
        if cand.dist0 > 1.0 && dist > 1.0 {
            let ratio = dist / cand.dist0;
            if (ratio - 1.0).abs() > 0.0005 {
                events.push(Event::Zoom(100.0 * (1.0 / ratio - 1.0)));
            }
        }
    }

    pub fn started(
        &mut self,
        id: u64,
        pos: Vec2<f32>,
        size: Vec2<f32>,
        dp: f32,
        inset: [f32; 4],
        tutorial: bool,
        dead: bool,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if self.pointers.contains_key(&id) {
            return events;
        }
        if self.pinch_ids.is_some() {
            // Third finger during a pinch is inert.
            self.insert(id, TouchRole::Tutorial, pos, size, dp);
            return events;
        }
        for control in Self::layout(
            size,
            dp,
            inset,
            tutorial,
            dead,
            self.drawer_open,
            self.drawer_page,
        ) {
            let d = pos - control.center;
            if d.x.abs() <= control.half.x * 1.05 && d.y.abs() <= control.half.y * 1.05 {
                if dead && control.action != TouchAction::Input(GameInput::Respawn) {
                    self.insert(id, TouchRole::Tutorial, pos, size, dp);
                    return events;
                }
                match control.action {
                    TouchAction::Input(input) => {
                        self.insert(id, TouchRole::Button(input), pos, size, dp);
                        if !self.pressed.contains(&input) {
                            self.pressed.push(input);
                            self.emit_button(input, true, &mut events);
                        }
                        // Bar selection closes the bar (window opens /
                        // action fires); FreeLook is a hold, keep open
                        // until release handled by toggle close.
                        if self.drawer_open
                            && DRAWER_ITEMS.iter().any(|(item, _)| *item == input)
                        {
                            self.drawer_open = false;
                        }
                    },
                    TouchAction::Sword => {
                        // Fire on release (tap) or held threshold
                        // (tick), never on touch-down: a look swipe
                        // that starts on the Sword button and drags
                        // away must not draw/attack (James android8).
                        self.insert(id, TouchRole::Sword, pos, size, dp);
                    },
                    TouchAction::Tutorial => {
                        self.insert(id, TouchRole::Tutorial, pos, size, dp);
                        events.push(Event::TutorialButton);
                    },
                    TouchAction::Drawer | TouchAction::DrawerNext => {
                        self.insert(id, TouchRole::Tutorial, pos, size, dp);
                        self.drawer_open = !self.drawer_open;
                        if !self.drawer_open {
                            self.release_bar_held(&mut events);
                        }
                    },
                }
                return events;
            }
        }
        if dead {
            self.insert(id, TouchRole::Tutorial, pos, size, dp);
            return events;
        }
        // Tap on an open bar's empty area closes it? No: look drag
        // must keep working; Bar toggle / edge swipe closes.
        let has_joystick = self
            .pointers
            .values()
            .any(|p| p.role == TouchRole::Joystick);
        let joy_side = if left_handed() {
            pos.x > size.x * 0.58
        } else {
            pos.x < size.x * 0.42
        };
        if !has_joystick && joy_side && pos.y > size.y * 0.30 {
            self.insert(id, TouchRole::Joystick, pos, size, dp);
            // Base spawns at the touch point, clamped above the
            // Sneak/Glide row (row top = bottom-48dp) and inside
            // the left safe inset; movement math keeps the real
            // origin so a low touch never walks backwards.
            let base = Vec2::new(
                if left_handed() {
                    pos.x.min(size.x - inset[2] - 42.0 * dp)
                } else {
                    pos.x.max(inset[0] + 42.0 * dp)
                },
                pos.y.min(size.y - inset[3] - 100.0 * dp),
            );
            if let Some(p) = self.pointers.get_mut(&id) {
                p.joy_base = base;
            }
            self.joystick = Some((base, base, Self::joystick_radius(dp)));
            self.note_pinch_candidate();
            return events;
        }
        self.insert(id, TouchRole::Look, pos, size, dp);
        self.note_pinch_candidate();
        // Second tap starting while a jump is pending holds
        // the jump until release decides roll vs cancel.
        if self.pending_jump.is_some() && self.second_tap_down.is_none() {
            self.second_tap_down = Some(id);
            tracing::info!(target: "touch_gesture", "second tap down, pending jump held");
        }
        events
    }

    fn insert(&mut self, id: u64, role: TouchRole, pos: Vec2<f32>, size: Vec2<f32>, dp: f32) {
        self.pointers.insert(id, Pointer {
            role,
            origin: pos,
            current: pos,
            started: Instant::now(),
            max_dist: 0.0,
            fired: false,
            held_input: None,
            joy_base: pos,
            dp: dp.max(1.0),
            frac: Vec2::new(pos.x / size.x.max(1.0), pos.y / size.y.max(1.0)),
            size,
        });
    }

    fn release_bar_held(&mut self, events: &mut Vec<Event>) {
        let held: Vec<GameInput> = self
            .pressed
            .iter()
            .copied()
            .filter(|input| DRAWER_ITEMS.iter().any(|(item, _)| item == input))
            .collect();
        for input in held {
            self.pressed.retain(|i| *i != input);
            self.emit_button(input, false, events);
        }
    }

    pub fn moved(
        &mut self,
        id: u64,
        pos: Vec2<f32>,
        dp: f32,
        pan_sensitivity: f32,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let dp = dp.max(1.0);
        // Edge swipe opens the bar (from left edge, moving right).
        // Checked before role handling; owner stays the same pointer.
        let (role, origin, fired) = match self.pointers.get(&id) {
            Some(p) => (p.role, p.origin, p.fired),
            None => return events,
        };
        if !fired
            && self.pinch_ids.is_none()
            && origin.x < 28.0 * dp
            && pos.x - origin.x > 64.0 * dp
            && (pos.y - origin.y).abs() < 48.0 * dp
        {
            self.drawer_open = true;
            if let Some(p) = self.pointers.get_mut(&id) {
                p.fired = true;
                p.current = pos;
            }
            // Cancel any joystick movement this finger started.
            if role == TouchRole::Joystick {
                self.joystick = None;
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementX(0.0)));
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementY(0.0)));
            }
            return events;
        }
        let delta = {
            let Some(pointer) = self.pointers.get_mut(&id) else {
                return events;
            };
            let delta = pos - pointer.current;
            pointer.current = pos;
            pointer.max_dist = pointer.max_dist.max((pos - pointer.origin).magnitude());
            delta
        };
        // Whole-screen pinch (android29, Zeetures-style): an
        // active pinch pair owns both fingers wherever they
        // are; zoom follows the finger-distance ratio exactly.
        if let Some((a, b)) = self.pinch_ids
            && (id == a || id == b)
        {
            let (pa, pb) = match (self.pointers.get(&a), self.pointers.get(&b)) {
                (Some(pa), Some(pb)) => (pa.current, pb.current),
                _ => return events,
            };
            let dist = (pa - pb).magnitude();
            if let Some(prev) = self.pinch_dist
                && prev > 1.0
                && dist > 1.0
            {
                let ratio = dist / prev;
                if (ratio - 1.0).abs() > 0.0005 {
                    tracing::info!(target: "touch_gesture", "camera pinch scale ratio={ratio:.4} dist={dist:.0}");
                    events.push(Event::Zoom(100.0 * (1.0 / ratio - 1.0)));
                }
            }
            self.pinch_dist = Some(dist);
            return events;
        }
        // Pinch candidate: two non-button fingers anywhere.
        // Look+Look pinches immediately (android25 behaviour);
        // with a joystick finger, both fingers must move and
        // the distance change must dominate midpoint travel,
        // so twin-stick move+look never becomes a pinch.
        if let Some(cand) = self.pinch_candidate
            && (id == cand.ids.0 || id == cand.ids.1)
        {
            let pair = (
                self.pointers.get(&cand.ids.0).map(|p| (p.role, p.current)),
                self.pointers.get(&cand.ids.1).map(|p| (p.role, p.current)),
            );
            if let (Some((role_a, pa)), Some((role_b, pb))) = pair {
                let dist = (pa - pb).magnitude();
                let has_joystick = role_a == TouchRole::Joystick
                    || role_b == TouchRole::Joystick;
                let d_dist = (dist - cand.dist0).abs();
                let d_mid = ((pa + pb) / 2.0 - cand.mid0).magnitude();
                let both_moved = (pa - cand.pos0.0).magnitude() > 10.0 * dp
                    && (pb - cand.pos0.1).magnitude() > 10.0 * dp;
                if !has_joystick
                    || (both_moved && d_dist > 24.0 * dp && d_dist > 2.0 * d_mid)
                {
                    self.activate_pinch(cand, dist, &mut events);
                    return events;
                }
            }
        }
        let Some(pointer) = self.pointers.get_mut(&id) else {
            return events;
        };
        match pointer.role {
            TouchRole::Joystick => {
                let radius = Self::joystick_radius(dp);
                let offset = pos - pointer.origin;
                let mag = offset.magnitude();
                let clamped = if mag > radius {
                    offset * (radius / mag)
                } else {
                    offset
                };
                self.joystick = Some((pointer.joy_base, pointer.joy_base + clamped, radius));
                let mut v = Vec2::new(clamped.x / radius, -clamped.y / radius);
                let m = v.magnitude();
                if m < 0.16 {
                    v = Vec2::zero();
                } else if m > 1.0 {
                    v = v / m;
                }
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementX(v.x)));
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementY(v.y)));
                // Full push: run + spectate boost. Glide is
                // button-only (James android7), no glide gesture.
                let full = m >= 0.92;
                if full != self.boost {
                    self.boost = full;
                    events.push(Event::InputUpdate(
                        GameInput::SpectateSpeedBoost,
                        full,
                    ));
                }
            },
            TouchRole::Look => {
                {
                    // Swipe-up jump removed (android17): single
                    // tap jumps; swipe is look only.
                    // Hold still = Block held until release
                    // (tick() also fires this with no move events).
                    if !pointer.fired
                        && pointer.started.elapsed().as_millis() >= 550
                        && pointer.max_dist < 14.0 * dp
                    {
                        pointer.fired = true;
                        // Block is an ability input: emitting it
                        // while sheathed auto-draws the sword
                        // (handle_wield). James: sword only from
                        // its button, so long-hold blocks ONLY
                        // when already drawn; sheathed long-hold
                        // does nothing and drag still looks.
                        if self.sword_drawn {
                            pointer.held_input = Some(GameInput::Block);
                            if !self.pressed.contains(&GameInput::Block) {
                                self.pressed.push(GameInput::Block);
                            }
                            tracing::info!(target: "touch_gesture", "long hold -> block (sword drawn)");
                            events.push(Event::InputUpdate(GameInput::Block, true));
                        } else {
                            tracing::info!(target: "touch_gesture", "long hold sheathed -> block suppressed, sword stays sheathed");
                        }
                        return events;
                    }
                    // Dragging after Block fired cancels Block and
                    // becomes look: a swipe that paused first must
                    // not stay blocking (or keep the sword drawn
                    // by the guard) once it is clearly a look drag.
                    if pointer.held_input == Some(GameInput::Block)
                        && pointer.max_dist >= 20.0 * dp
                    {
                        pointer.held_input = None;
                        self.pressed.retain(|i| *i != GameInput::Block);
                        events.push(Event::InputUpdate(GameInput::Block, false));
                        tracing::info!(target: "touch_gesture", "block cancelled by look drag");
                    }
                    if pointer.held_input.is_none() && delta.magnitude_squared() > 0.0 {
                        events.push(Event::CursorPan(
                            delta * (pan_sensitivity / 100.0) * 1.6,
                        ));
                    }
                }
            },
            TouchRole::Button(input) => {
                // Hotbar swipe = cycle slots (once per pointer).
                let is_slot = matches!(
                    input,
                    GameInput::Slot1
                        | GameInput::Slot2
                        | GameInput::Slot3
                        | GameInput::Slot4
                        | GameInput::Slot5
                        | GameInput::Slot6
                        | GameInput::Slot7
                        | GameInput::Slot8
                        | GameInput::Slot9
                        | GameInput::Slot10
                );
                if is_slot && !pointer.fired {
                    let total = pos - origin;
                    if total.x > 48.0 * dp {
                        pointer.fired = true;
                        self.pulse(GameInput::NextSlot, &mut events);
                    } else if total.x < -48.0 * dp {
                        pointer.fired = true;
                        self.pulse(GameInput::PreviousSlot, &mut events);
                    }
                }
            },
            TouchRole::Sword | TouchRole::Tutorial => {},
        }
        events
    }

    pub fn ended(&mut self, id: u64) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(cand) = self.pinch_candidate
            && (id == cand.ids.0 || id == cand.ids.1)
        {
            self.pinch_candidate = None;
        }
        if let Some((a, b)) = self.pinch_ids
            && (id == a || id == b)
        {
            // Pinch ends, zoom stays. The remaining finger is
            // inert (Zeetures last touch): it cannot tap, jump,
            // roll, look, or resume the joystick mid-gesture.
            self.pinch_ids = None;
            self.pinch_dist = None;
            tracing::info!(target: "touch_gesture", "camera pinch end (zoom stays)");
            let other = if id == a { b } else { a };
            if let Some(p) = self.pointers.get_mut(&other) {
                p.role = TouchRole::Tutorial;
                p.fired = true;
            }
        }
        if let Some(pointer) = self.pointers.remove(&id) {
            match pointer.role {
                TouchRole::Joystick => {
                    self.joystick = None;
                    events.push(Event::AnalogGameInput(AnalogGameInput::MovementX(0.0)));
                    events.push(Event::AnalogGameInput(AnalogGameInput::MovementY(0.0)));
                    if self.boost {
                        self.boost = false;
                        events.push(Event::InputUpdate(
                            GameInput::SpectateSpeedBoost,
                            false,
                        ));
                    }
                    // Double-tap joystick (two quick taps, no
                    // drag) = Crawl toggle.
                    if pointer.started.elapsed().as_millis() < 300
                        && pointer.max_dist < 14.0 * pointer.dp
                    {
                        let now = Instant::now();
                        if self.last_joystick_tap.is_some_and(|t| {
                            now.duration_since(t).as_millis() < 380
                        }) {
                            self.last_joystick_tap = None;
                            self.held_pulse(GameInput::Crawl, &mut events);
                        } else {
                            self.last_joystick_tap = Some(now);
                        }
                    }
                },
                TouchRole::Tutorial => {},
                TouchRole::Button(input) => {
                    let still_held = self
                        .pointers
                        .values()
                        .any(|p| p.role == TouchRole::Button(input));
                    if !still_held {
                        self.pressed.retain(|i| *i != input);
                        self.emit_button(input, false, &mut events);
                    }
                    // Long-press hotbar slot = use it (same long-press
                    // = use vocabulary as the bag).
                    let is_slot = matches!(
                        input,
                        GameInput::Slot1
                            | GameInput::Slot2
                            | GameInput::Slot3
                            | GameInput::Slot4
                            | GameInput::Slot5
                            | GameInput::Slot6
                            | GameInput::Slot7
                            | GameInput::Slot8
                            | GameInput::Slot9
                            | GameInput::Slot10
                    );
                    if is_slot
                        && !pointer.fired
                        && pointer.started.elapsed().as_millis() >= 450
                        && pointer.max_dist < 16.0 * pointer.dp
                    {
                        self.pulse(GameInput::CurrentSlot, &mut events);
                    }
                },
                TouchRole::Sword => {
                    // Tap swings every press (James android11),
                    // rapid taps included; long hold sheathes
                    // (James android16, no double-tap sheath).
                    if pointer.fired {
                        // Long hold already fired from tick
                        // (sheath, or sheathed no-op); release
                        // does nothing.
                        tracing::info!(target: "touch_gesture", "sword hold release");
                    } else if pointer.max_dist >= 20.0 * pointer.dp {
                        // Look swipe that started on the button:
                        // never draw/swing/sheath.
                        tracing::info!(target: "touch_gesture", "sword swipe-away ignored");
                    } else if pointer.started.elapsed().as_millis() >= SWORD_HOLD_MS {
                        // Hold released before a tick saw it.
                        if self.sword_drawn {
                            self.begin_sheath(Instant::now(), &mut events);
                        } else {
                            tracing::info!(target: "touch_gesture", "sword long hold sheathed -> nothing, sword stays sheathed");
                        }
                    } else {
                        let now = Instant::now();
                        tracing::info!(
                            target: "touch_gesture",
                            "sword tap drawn={}",
                            self.sword_drawn
                        );
                        if !self.sword_drawn {
                            self.sword_drawn = true;
                            tracing::info!(target: "touch_gesture", "sword tap draw+swing");
                            self.press_toggle_wield(&mut events);
                        } else {
                            tracing::info!(target: "touch_gesture", "sword tap swing");
                        }
                        self.sheath_retry_until = None;
                        self.sheath_at = None;
                        // Swing now; hold Primary briefly so
                        // it registers after a same-tap draw.
                        if !self.pressed.contains(&GameInput::Primary) {
                            self.pressed.push(GameInput::Primary);
                            events.push(Event::InputUpdate(GameInput::Primary, true));
                        }
                        self.primary_until =
                            Some(now + std::time::Duration::from_millis(200));
                    }
                },
                TouchRole::Look => {
                    let is_second = self.second_tap_down == Some(id);
                    if is_second {
                        self.second_tap_down = None;
                    }
                    if let Some(input) = pointer.held_input {
                        let still = self.pointers.values().any(|p| {
                            p.role == TouchRole::Button(input)
                                || p.held_input == Some(input)
                        });
                        if !still {
                            self.pressed.retain(|i| *i != input);
                            events.push(Event::InputUpdate(input, false));
                        }
                        if is_second && self.pending_jump.take().is_some() {
                            tracing::info!(target: "touch_gesture", "second gesture hold -> pending jump cancelled");
                        }
                    } else if !pointer.fired
                        && pointer.started.elapsed().as_millis() < TAP_MAX_MS
                        && pointer.max_dist < TAP_MAX_TRAVEL_DP * pointer.dp
                    {
                        // Tap (android18 disambiguation): prompt
                        // tap immediate; else first tap queues a
                        // jump after TAP_JUMP_DELAY_MS, second
                        // tap starting in the window rolls with
                        // NO jump.
                        let now = Instant::now();
                        if is_second {
                            if let Some((_, first_end)) = self.pending_jump.take() {
                                let gap_ms = pointer
                                    .started
                                    .duration_since(first_end)
                                    .as_millis();
                                tracing::info!(
                                    target: "touch_gesture",
                                    "double tap gap_ms={} window_ms={} -> roll, jump cancelled",
                                    gap_ms,
                                    TAP_JUMP_DELAY_MS
                                );
                                self.held_pulse_ms(
                                    GameInput::Roll,
                                    ROLL_HOLD_MS,
                                    &mut events,
                                );
                            }
                        } else if pointer.frac.y < 0.24 && pointer.frac.x < 0.42 {
                            // Chat feed top-left opens chat,
                            // immediate, never a roll candidate.
                            tracing::info!(target: "touch_gesture", "tap chat feed -> chat");
                            self.pulse(GameInput::Chat, &mut events);
                        } else if self.prompt_deactivate {
                            // Riding/sitting: tap anywhere
                            // stands/unmounts, immediate.
                            tracing::info!(target: "touch_gesture", "tap deactivate -> stand/unmount immediate");
                            events.push(Event::TouchTapPreferred(None));
                        } else if let Some(input) =
                            self.prompt_tap_hit(&pointer)
                        {
                            // Tap landed on the prompted
                            // object/character itself:
                            // interact, immediate.
                            events.push(Event::TouchTapPreferred(Some(input)));
                        } else {
                            tracing::info!(
                                target: "touch_gesture",
                                "tap -> jump pending {}ms (double tap rolls)",
                                TAP_JUMP_DELAY_MS
                            );
                            self.pending_jump = Some((
                                now + std::time::Duration::from_millis(
                                    TAP_JUMP_DELAY_MS,
                                ),
                                now,
                            ));
                        }
                    } else if is_second && self.pending_jump.take().is_some() {
                        // Second gesture was a drag/hold, not a
                        // tap: it supersedes the queued jump.
                        tracing::info!(target: "touch_gesture", "second gesture not tap -> pending jump cancelled");
                    }
                },
            }
        }
        events
    }

    /// Hit-test a tap against the session-published prompt
    /// targets. Nearest centre wins when targets overlap.
    /// Logs tap vs target coords/distance, hit or miss, so
    /// his phone log proves where taps land.
    fn prompt_tap_hit(&self, pointer: &Pointer) -> Option<GameInput> {
        if self.prompt_targets.is_empty() {
            return None;
        }
        let tap = pointer.origin;
        let mut best: Option<(f32, &PromptTarget, f32)> = None;
        for target in &self.prompt_targets {
            let center = Vec2::new(
                target.center.x * pointer.size.x,
                target.center.y * pointer.size.y,
            );
            let radius = (target.radius_frac_h * pointer.size.y)
                .max(PROMPT_TAP_MIN_RADIUS_DP * pointer.dp);
            let dist = (tap - center).magnitude();
            if best.is_none_or(|(d, _, _)| dist < d) {
                best = Some((dist, target, radius));
            }
        }
        let (dist, target, radius) = best?;
        let center = Vec2::new(
            target.center.x * pointer.size.x,
            target.center.y * pointer.size.y,
        );
        if dist <= radius {
            tracing::info!(
                target: "touch_gesture",
                "tap prompt HIT input={:?} tap=({:.0},{:.0}) target=({:.0},{:.0}) dist_px={:.0} radius_px={:.0} -> interact immediate",
                target.input, tap.x, tap.y, center.x, center.y, dist, radius
            );
            Some(target.input)
        } else {
            tracing::info!(
                target: "touch_gesture",
                "tap prompt MISS nearest={:?} tap=({:.0},{:.0}) target=({:.0},{:.0}) dist_px={:.0} radius_px={:.0} -> normal tap",
                target.input, tap.x, tap.y, center.x, center.y, dist, radius
            );
            None
        }
    }

    /// Per-frame tick from HUD: fires hold-still Block even when
    /// the finger produces no move events, and releases held
    /// Block/Primary if typing/death modal takes over.
    pub fn tick(&mut self, modal: bool) -> Vec<Event> {
        let mut events = Vec::new();
        let now = Instant::now();
        // Pending single-tap jump: fires after the
        // disambiguation delay unless a second tap is down
        // (held) or modal/death cancels it.
        if modal {
            if self.pending_jump.take().is_some() {
                tracing::info!(target: "touch_gesture", "pending jump cancelled by modal");
            }
            self.second_tap_down = None;
        } else if self.second_tap_down.is_none()
            && self.pending_jump.is_some_and(|(fire, _)| now >= fire)
        {
            self.pending_jump = None;
            tracing::info!(
                target: "touch_gesture",
                "single tap -> jump ({}ms delay elapsed)",
                TAP_JUMP_DELAY_MS
            );
            events.push(Event::TouchTapPreferred(None));
        }
        if self.primary_until.is_some_and(|t| now >= t) || modal {
            if self.primary_until.take().is_some() {
                self.pressed.retain(|i| *i != GameInput::Primary);
                events.push(Event::InputUpdate(GameInput::Primary, false));
            }
        }
        if self.wield_until.is_some_and(|t| now >= t) {
            self.wield_until = None;
            self.pressed.retain(|i| *i != GameInput::ToggleWield);
            events.push(Event::InputUpdate(GameInput::ToggleWield, false));
            tracing::info!(
                target: "touch_gesture",
                "toggle wield released drawn={}",
                self.sword_drawn
            );
        }
        // Held pulses (Roll/Crawl) release after 200ms.
        let mut i = 0;
        while i < self.held_pulses.len() {
            if now >= self.held_pulses[i].1 || modal {
                let (input, _) = self.held_pulses.remove(i);
                if !self
                    .pointers
                    .values()
                    .any(|p| p.role == TouchRole::Button(input))
                {
                    self.pressed.retain(|x| *x != input);
                    self.emit_button(input, false, &mut events);
                }
            } else {
                i += 1;
            }
        }
        if modal {
            self.sheath_at = None;
            self.sheath_retry_until = None;
            self.sheath_next_try = None;
        } else if self.sheath_at.is_some_and(|t| now >= t) {
            self.sheath_at = None;
            // No pending Primary may re-wield after the sheath.
            self.primary_until = None;
            if self.pressed.contains(&GameInput::Primary) {
                self.pressed.retain(|i| *i != GameInput::Primary);
                events.push(Event::InputUpdate(GameInput::Primary, false));
            }
            tracing::info!(
                target: "touch_gesture",
                "sword sheath attempt drawn={}",
                self.sword_drawn
            );
            if self.sword_drawn {
                self.press_toggle_wield(&mut events);
            }
            self.sheath_next_try =
                Some(now + std::time::Duration::from_millis(400));
        } else if self.sheath_retry_until.is_some() {
            if !self.sword_drawn {
                // Republished drawn state confirms sheathed.
                tracing::info!(target: "touch_gesture", "sword sheathed confirmed drawn=false");
                self.sheath_retry_until = None;
                self.sheath_next_try = None;
            } else if self.sheath_retry_until.is_some_and(|t| now >= t) {
                tracing::info!(target: "touch_gesture", "sword sheath retry timed out drawn=true");
                self.sheath_retry_until = None;
                self.sheath_next_try = None;
            } else if self.sheath_next_try.is_some_and(|t| now >= t) {
                // Previous Unwield landed mid-ability and was
                // dropped; try again now the swing may be done.
                tracing::info!(target: "touch_gesture", "sword sheath retry drawn=true");
                self.press_toggle_wield(&mut events);
                self.sheath_next_try =
                    Some(now + std::time::Duration::from_millis(400));
            }
        }
        if modal {
            let mut released = Vec::new();
            for pointer in self.pointers.values_mut() {
                // A Sword press interrupted by a modal must not
                // swing/sheath on release.
                if pointer.role == TouchRole::Sword {
                    pointer.fired = true;
                }
                if let Some(input) = pointer.held_input.take() {
                    pointer.fired = true;
                    released.push(input);
                }
            }
            for input in released {
                self.pressed.retain(|i| *i != input);
                events.push(Event::InputUpdate(input, false));
            }
            return events;
        }
        // Sword-button long hold = sheath (drawn only), fired
        // here so it triggers while still holding, with no
        // move events needed. Dragging off (>=20dp) cancels.
        let mut sword_sheath = false;
        for pointer in self.pointers.values_mut() {
            if pointer.role == TouchRole::Sword
                && !pointer.fired
                && pointer.started.elapsed().as_millis() >= SWORD_HOLD_MS
                && pointer.max_dist < 20.0 * pointer.dp
            {
                pointer.fired = true;
                if self.sword_drawn {
                    sword_sheath = true;
                } else {
                    tracing::info!(target: "touch_gesture", "sword long hold sheathed -> nothing, sword stays sheathed");
                }
            }
        }
        if sword_sheath {
            self.begin_sheath(now, &mut events);
        }
        let look_count = self
            .pointers
            .values()
            .filter(|p| p.role == TouchRole::Look)
            .count();
        if look_count == 1 && self.sword_drawn {
            let mut block = false;
            for pointer in self.pointers.values_mut() {
                if pointer.role == TouchRole::Look
                    && !pointer.fired
                    && pointer.started.elapsed().as_millis() >= 550
                    && pointer.max_dist < 14.0 * pointer.dp
                {
                    pointer.fired = true;
                    pointer.held_input = Some(GameInput::Block);
                    block = true;
                }
            }
            if block {
                if !self.pressed.contains(&GameInput::Block) {
                    self.pressed.push(GameInput::Block);
                }
                tracing::info!(target: "touch_gesture", "long hold -> block (sword drawn)");
                events.push(Event::InputUpdate(GameInput::Block, true));
            }
        } else if look_count == 1 {
            // Sheathed long-hold: consume the gesture so it
            // cannot become tap/roll, but emit no Block (it
            // would auto-draw). Drag still looks.
            for pointer in self.pointers.values_mut() {
                if pointer.role == TouchRole::Look
                    && !pointer.fired
                    && pointer.started.elapsed().as_millis() >= 550
                    && pointer.max_dist < 14.0 * pointer.dp
                {
                    pointer.fired = true;
                    tracing::info!(target: "touch_gesture", "long hold sheathed -> block suppressed, sword stays sheathed");
                }
            }
        }
        events
    }

    pub fn release_all(&mut self) -> Vec<Event> {
        // Suspend/modal teardown must not swing/sheath.
        for pointer in self.pointers.values_mut() {
            if pointer.role == TouchRole::Sword {
                pointer.fired = true;
            }
        }
        let ids: Vec<u64> = self.pointers.keys().copied().collect();
        let mut events = Vec::new();
        for id in ids {
            events.extend(self.ended(id));
        }
        self.joystick = None;
        self.pressed.clear();
        self.pinch_dist = None;
        self.pinch_ids = None;
        self.pinch_candidate = None;
        self.drawer_open = false;
        self.primary_until = None;
        self.sheath_at = None;
        self.sheath_retry_until = None;
        self.sheath_next_try = None;
        self.wield_until = None;
        events
    }

    pub fn is_active(&self) -> bool { !self.pointers.is_empty() }
    pub fn owns(&self, id: u64) -> bool { self.pointers.contains_key(&id) }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn layout(drawer: bool) -> Vec<TouchControl> {
        TouchControls::layout(
            Vec2::new(3120.0, 1440.0),
            3.5,
            [0.0; 4],
            false,
            false,
            drawer,
            0,
        )
    }

    #[test]
    fn visible_cluster_is_sword_sneak_glide_plus_bar() {
        let controls = layout(false);
        let labelled: Vec<_> = controls
            .iter()
            .filter(|c| !c.label.is_empty())
            .collect();
        // Bar toggle + Sword + Sneak/Glide (Jump/Dodge removed
        // android17: tap jumps, double-tap rolls).
        assert_eq!(labelled.len(), 4);
        assert!(controls.iter().any(|c| c.action == TouchAction::Sword));
        for input in [GameInput::Sneak, GameInput::Glide] {
            assert!(controls
                .iter()
                .any(|c| c.action == TouchAction::Input(input)));
        }
        // Removed cluster buttons and no top utility row.
        for input in [GameInput::Primary, GameInput::Secondary, GameInput::Block, GameInput::Jump, GameInput::Roll] {
            assert!(!controls
                .iter()
                .any(|c| c.action == TouchAction::Input(input)));
        }
        for label in ["Menu", "Chat", "Map", "Bag"] {
            assert!(!labelled.iter().any(|c| c.label == label));
        }
        // Sneak/Glide bottom-left, Sword bottom-right.
        let sneak = controls.iter().find(|c| c.label == "Sneak").unwrap();
        let sword = controls.iter().find(|c| c.label == "Sword").unwrap();
        assert!(sneak.center.x < 3120.0 * 0.2 && sneak.center.y > 1440.0 * 0.8);
        assert!(sword.center.x > 3120.0 * 0.8 && sword.center.y > 1440.0 * 0.8);
    }

    #[test]
    fn bar_is_one_row_and_fits() {
        let controls = layout(true);
        let bar: Vec<_> = controls
            .iter()
            .filter(|c| {
                DRAWER_ITEMS
                    .iter()
                    .any(|(input, _)| c.action == TouchAction::Input(*input))
            })
            .collect();
        assert_eq!(bar.len(), DRAWER_ITEMS.len());
        assert_eq!(DRAWER_ITEMS.len(), 10);
        for c in &bar {
            assert!(c.center.x - c.half.x >= 0.0);
            assert!(c.center.y - c.half.y >= 0.0);
            assert!(c.center.x + c.half.x <= 3120.0);
            assert!(c.center.y + c.half.y <= 1440.0);
            // One row only: centres within top 100dp.
            assert!(c.center.y < 100.0 * 3.5);
        }
    }

    #[test]
    fn no_overlap_and_centre_clear() {
        for drawer in [false, true] {
            let controls: Vec<_> = layout(drawer)
                .into_iter()
                .filter(|c| !c.label.is_empty())
                .collect();
            for (i, a) in controls.iter().enumerate() {
                for b in controls.iter().skip(i + 1) {
                    let overlap = (a.center.x - b.center.x).abs()
                        < a.half.x + b.half.x
                        && (a.center.y - b.center.y).abs()
                            < a.half.y + b.half.y;
                    assert!(!overlap, "{} overlaps {}", a.label, b.label);
                }
                let x = a.center.x / 3120.0;
                let y = a.center.y / 1440.0;
                assert!(
                    !(0.40..=0.60).contains(&x) || !(0.25..=0.75).contains(&y),
                    "{} in centre",
                    a.label
                );
            }
        }
    }

    fn pinch_controls() -> TouchControls { TouchControls::new() }
    fn start(c: &mut TouchControls, id: u64, x: f32, y: f32) {
        c.started(id, Vec2::new(x, y), Vec2::new(3120.0, 1440.0), 3.5, [0.0; 4], false, false);
    }
    fn has_zoom(events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::Zoom(_)))
    }

    #[test]
    fn pinch_whole_screen_left_and_right() {
        // Left finger (joystick) + right finger, both spread.
        let mut c = pinch_controls();
        start(&mut c, 1, 600.0, 720.0);
        start(&mut c, 2, 2400.0, 720.0);
        let mut zoomed = false;
        for i in 1..=6 {
            let d = i as f32 * 40.0;
            zoomed |= has_zoom(&c.moved(1, Vec2::new(600.0 - d, 720.0), 3.5, 100.0));
            zoomed |= has_zoom(&c.moved(2, Vec2::new(2400.0 + d, 720.0), 3.5, 100.0));
        }
        assert!(zoomed, "left+right pinch must zoom");
        assert!(c.joystick.is_none(), "joystick cancels cleanly");
        // Remaining finger inert: no tap/jump on release.
        c.ended(1);
        let ev = c.ended(2);
        assert!(!ev.iter().any(|e| matches!(e, Event::TouchTapPreferred(_))));
    }

    #[test]
    fn pinch_both_fingers_left_side() {
        let mut c = pinch_controls();
        start(&mut c, 1, 500.0, 600.0);
        start(&mut c, 2, 900.0, 600.0);
        let mut zoomed = false;
        for i in 1..=6 {
            let d = i as f32 * 40.0;
            zoomed |= has_zoom(&c.moved(1, Vec2::new(500.0 - d, 600.0), 3.5, 100.0));
            zoomed |= has_zoom(&c.moved(2, Vec2::new(900.0 + d, 600.0), 3.5, 100.0));
        }
        assert!(zoomed, "both-left pinch must zoom");
    }

    #[test]
    fn twin_stick_look_drag_is_not_pinch() {
        // Joystick held, look finger drags: look, never zoom.
        let mut c = pinch_controls();
        start(&mut c, 1, 600.0, 720.0);
        c.moved(1, Vec2::new(600.0, 600.0), 3.5, 100.0);
        start(&mut c, 2, 2400.0, 720.0);
        let mut zoomed = false;
        let mut panned = false;
        for i in 1..=8 {
            let ev = c.moved(2, Vec2::new(2400.0 - i as f32 * 40.0, 720.0), 3.5, 100.0);
            zoomed |= has_zoom(&ev);
            panned |= ev.iter().any(|e| matches!(e, Event::CursorPan(_)));
        }
        assert!(!zoomed, "look drag must not pinch");
        assert!(panned, "look drag must pan");
        assert!(c.joystick.is_some(), "joystick keeps moving");
    }

    #[test]
    fn removed_inputs_have_no_button() {
        let controls = layout(true);
        for input in [
            GameInput::ZoomIn,
            GameInput::ToggleDebug,
            GameInput::Screenshot,
            GameInput::MuteMaster,
            GameInput::ToggleCursor,
            GameInput::PreviousSlot,
            GameInput::AcceptGroupInvite,
            GameInput::Controls,
            GameInput::Command,
            GameInput::Mount,
            GameInput::StayFollow,
            GameInput::SwapLoadout,
            GameInput::Select,
            GameInput::Sit,
            GameInput::Crawl,
            GameInput::Dance,
            GameInput::Greet,
            GameInput::ToggleWalk,
            GameInput::AutoWalk,
            GameInput::FreeLook,
            GameInput::CycleCamera,
            GameInput::ToggleWield,
            GameInput::Secondary,
            GameInput::Block,
        ] {
            assert!(!controls
                .iter()
                .any(|c| c.action == TouchAction::Input(input)));
        }
    }
}
