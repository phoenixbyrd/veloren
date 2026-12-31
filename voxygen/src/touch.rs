//! Native touch controls for Android (also compiled on desktop so the state
//! machine is type-checked everywhere; only fed events on Android).
//!
//! Gesture -> original-event mapping (one owner per pointer id, assigned on
//! finger-down and never reassigned until release/cancel):
//!   left-zone drag        -> AnalogGameInput::MovementX/Y (controller path)
//!   right-zone drag       -> Event::CursorPan (mouse-look path)
//!   action button hold    -> Event::InputUpdate(GameInput, true/false)
//!   utility button tap    -> Event::InputUpdate(GameInput, true/false)
//!   any touch, menu open  -> synthetic mouse (handled in run.rs, not here)

use crate::{
    game_input::GameInput,
    window::{AnalogGameInput, Event},
};
use hashbrown::HashMap;
use vek::Vec2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchRole {
    Joystick,
    Look,
    Button(GameInput),
    /// The conrod Tutorial prompt button, tappable directly on touch
    /// (desktop frees the cursor with a key and clicks it; there is
    /// no cursor to free on Android).
    Tutorial,
}

/// What a layout control does when tapped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchAction {
    Input(GameInput),
    Tutorial,
    /// Toggle the secondary-controls drawer.
    Drawer,
    /// Advance to the next page in the secondary-controls drawer.
    DrawerNext,
}

/// Action-bar contents: every remaining GameInput that is
/// usable alive (see VELOREN-ANDROID-PORT.md mapping table).
/// GiveUp is deliberately absent: it only acts while downed, and
/// James's rule is Respawn-only on death. Fullscreen/ZoomLock are
/// absent (meaningless/unbound on Android).
pub const DRAWER_ITEMS: &[(GameInput, &str)] = &[
    (GameInput::Command, "Cmd"),
    (GameInput::Crafting, "Craft"),
    (GameInput::Diary, "Diary"),
    (GameInput::Social, "Social"),
    (GameInput::Settings, "Settings"),
    (GameInput::Controls, "Controls"),
    (GameInput::Sit, "Sit"),
    (GameInput::Crawl, "Crawl"),
    (GameInput::Sneak, "Sneak"),
    (GameInput::Glide, "Glide"),
    (GameInput::Dance, "Dance"),
    (GameInput::Greet, "Greet"),
    (GameInput::ToggleLantern, "Lantern"),
    (GameInput::Mount, "Mount"),
    (GameInput::StayFollow, "Stay"),
    (GameInput::SwapLoadout, "Swap"),
    (GameInput::Select, "Select"),
    (GameInput::AcceptGroupInvite, "Accept"),
    (GameInput::DeclineGroupInvite, "Decline"),
    (GameInput::ToggleWalk, "Walk"),
    (GameInput::AutoWalk, "AutoWalk"),
    (GameInput::FreeLook, "FreeLook"),
    (GameInput::CameraClamp, "CamClamp"),
    (GameInput::CycleCamera, "Camera"),
    (GameInput::Fly, "Fly"),
    (GameInput::SpectateViewpoint, "Spectate"),
    (GameInput::ZoomIn, "Zoom+"),
    (GameInput::ZoomOut, "Zoom-"),
    (GameInput::MapZoomIn, "Map+"),
    (GameInput::MapZoomOut, "Map-"),
    (GameInput::PreviousSlot, "PrevSlot"),
    (GameInput::NextSlot, "NextSlot"),
    (GameInput::CurrentSlot, "UseSlot"),
    (GameInput::ToggleCursor, "Cursor"),
    (GameInput::ToggleInterface, "UI"),
    (GameInput::ToggleDebug, "Debug"),
    (GameInput::ToggleChat, "ChatUI"),
    (GameInput::ToggleIngameUi, "IngameUI"),
    (GameInput::Screenshot, "Shot"),
    (GameInput::MuteMaster, "Mute"),
    (GameInput::MuteMusic, "Music"),
    (GameInput::MuteSfx, "Sfx"),
    (GameInput::MuteAmbience, "Ambience"),
    (GameInput::MuteInactiveMaster, "MuteIdle"),
];

/// Touch button name for in-world prompts on Android (instead of
/// the desktop key). None = fall back to the key binding text.
pub fn button_label(input: GameInput) -> Option<&'static str> {
    Some(match input {
        GameInput::Interact => "Interact",
        GameInput::Trade => "Trade",
        GameInput::Mount => "Mount",
        GameInput::StayFollow => "Stay",
        GameInput::ToggleWield => "Wield",
        GameInput::Primary => "Attack",
        GameInput::Secondary => "Use",
        GameInput::Block => "Block",
        GameInput::Roll => "Roll",
        GameInput::Jump => "Jump",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug)]
struct Pointer {
    role: TouchRole,
    origin: Vec2<f32>,
    current: Vec2<f32>,
}

/// One on-screen control, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct TouchControl {
    pub action: TouchAction,
    pub label: &'static str,
    pub center: Vec2<f32>,
    pub radius: f32,
    /// Hit-test half extents (physical px); equals (radius, radius)
    /// for round buttons, wider for the Tutorial button.
    pub half: Vec2<f32>,
    pub utility: bool,
}

#[derive(Default)]
pub struct TouchControls {
    pointers: HashMap<u64, Pointer>,
    /// Last joystick origin/knob for rendering (physical px).
    pub joystick: Option<(Vec2<f32>, Vec2<f32>, f32)>,
    pub pressed: Vec<GameInput>,
    /// Joystick pushed to the outer ring: SpectateSpeedBoost held
    /// (freefly boost; in normal play the input is only read by the
    /// freefly camera and the auto-zoom-lock check).
    boost: bool,
    /// Secondary action panel open (closed on death).
    pub drawer_open: bool,
    /// Current secondary-action page (0..4).
    pub drawer_page: u8,
    /// Two-finger camera pinch distance (main view, map closed).
    pinch_dist: Option<f32>,
}

impl TouchControls {
    pub fn new() -> Self { Self::default() }

    /// Layout for a physical surface size. `dp` is the density scale
    /// factor, `inset` the safe-area inset in physical px.
    ///
    /// Compact Android landscape layout:
    /// a small utility row at top-left, floating movement joystick
    /// bottom-left, five high-frequency actions bottom-right, and
    /// a paged 4-column secondary panel opened with More. The panel
    /// presents 11 full-size actions per page rather than squeezing
    /// every action into one tiny grid. Hotbar hit targets remain
    /// invisible overlays on the existing skill bar.
    pub fn layout(
        size: Vec2<f32>,
        dp: f32,
        inset: [f32; 4],
        tutorial: bool,
        dead: bool,
        drawer: bool,
        drawer_page: u8,
    ) -> Vec<TouchControl> {
        let dp = dp.max(1.0);
        let (w, h) = (size.x, size.y);
        let right = w - inset[2];
        let bottom = h - inset[3];
        let top = inset[1];
        let left = inset[0];
        let mut controls = Vec::new();
        macro_rules! push {
            ($action:expr, $label:expr, $center:expr, $radius:expr, $utility:expr $(,)?) => {
                controls.push(TouchControl {
                    action: $action,
                    label: $label,
                    center: $center,
                    radius: $radius,
                    half: Vec2::new($radius, $radius),
                    utility: $utility,
                })
            };
        }
        // Top utility bar, top-left, clear of minimap top-right.
        let util_r = 22.0 * dp; // 44dp utility buttons
        let util_y = top + util_r + 6.0 * dp;
        for (i, (action, label)) in [
            (TouchAction::Input(GameInput::Escape), "Menu"),
            (TouchAction::Input(GameInput::Chat), "Chat"),
            (TouchAction::Input(GameInput::Map), "Map"),
            (TouchAction::Input(GameInput::Inventory), "Bag"),
            (TouchAction::Drawer, if drawer { "Close" } else { "More" }),
        ]
        .into_iter()
        .enumerate()
        {
            push!(
                action,
                label,
                Vec2::new(
                    left + util_r + 8.0 * dp + i as f32 * (util_r * 2.0 + 6.0 * dp),
                    util_y,
                ),
                util_r,
                true,
            );
        }
        // Compact secondary panel: 11 actions per page plus a
        // dedicated next-page cell. This replaces the old 42-button
        // micro-grid and keeps the gameplay area visible.
        if drawer {
            const PAGE_SIZE: usize = 11;
            let page = (drawer_page as usize) % 4;
            let page_start = page * PAGE_SIZE;
            let gap = 6.0 * dp;
            let bw = ((right - left - 16.0 * dp - gap * 3.0) / 4.0)
                .max(44.0 * dp)
                .min(72.0 * dp);
            let bh = 34.0 * dp;
            let x0 = left + 8.0 * dp;
            let y0 = top + 56.0 * dp;
            for (i, (input, label)) in DRAWER_ITEMS
                .iter()
                .skip(page_start)
                .take(PAGE_SIZE)
                .enumerate()
            {
                let col = i % 4;
                let row = i / 4;
                controls.push(TouchControl {
                    action: TouchAction::Input(*input),
                    label,
                    center: Vec2::new(
                        x0 + bw / 2.0 + col as f32 * (bw + gap),
                        y0 + bh / 2.0 + row as f32 * (bh + gap),
                    ),
                    radius: bh / 2.0,
                    half: Vec2::new(bw / 2.0, bh / 2.0),
                    utility: false,
                });
            }
            let page_labels = ["Next 1/4", "Next 2/4", "Next 3/4", "Next 4/4"];
            controls.push(TouchControl {
                action: TouchAction::DrawerNext,
                label: page_labels[page],
                center: Vec2::new(
                    x0 + bw / 2.0 + 3.0 * (bw + gap),
                    y0 + bh / 2.0 + 2.0 * (bh + gap),
                ),
                radius: bh / 2.0,
                half: Vec2::new(bw / 2.0, bh / 2.0),
                utility: false,
            });
        }
        // Five high-frequency actions stay in a compact thumb cluster.
        // Trade, block, wield, movement modifiers and system actions
        // live in the paged secondary panel instead.
        let big = 32.0 * dp;
        let small = 26.0 * dp;
        for (input, label, dx, dy, radius) in [
            (GameInput::Primary, "Attack", 48.0, 48.0, big),
            (GameInput::Jump, "Jump", 116.0, 48.0, small),
            (GameInput::Secondary, "Skill", 48.0, 116.0, small),
            (GameInput::Roll, "Dodge", 116.0, 116.0, small),
            (GameInput::Interact, "Interact", 116.0, 184.0, small),
        ] {
            push!(
                TouchAction::Input(input),
                label,
                Vec2::new(right - dx * dp, bottom - dy * dp),
                radius,
                false,
            );
        }
        // Hotbar tap targets over the drawn slots (skillbar.rs:
        // 40-unit slots, 43-unit pitch, frame 513 wide centred,
        // bottom margin 10; m1/m2 slots sit between 5 and 6).
        // Invisible: label is empty, HUD skips drawing them.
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
            // Large centred Respawn under the death text; the only
            // working control while dead.
            controls.push(TouchControl {
                action: TouchAction::Input(GameInput::Respawn),
                label: "Respawn",
                center: Vec2::new(w / 2.0, h * 0.84),
                radius: 28.0 * dp,
                half: Vec2::new(84.0 * dp, 28.0 * dp),
                utility: false,
            });
        }
        if tutorial {
            controls.push(TouchControl {
                action: TouchAction::Tutorial,
                label: "Tutorial",
                center: Vec2::new(w * 0.20, h * 0.45),
                radius: 30.0 * dp,
                half: Vec2::new(64.0 * dp, 30.0 * dp),
                utility: false,
            });
        }
        controls
    }

    fn joystick_radius(dp: f32) -> f32 { 38.0 * dp.max(1.0) }

    /// Inputs a button emits, mirroring desktop key sharing: Space is
    /// both Jump and SwimUp, so the Jump button rises in freefly
    /// spectate and swims up, exactly as Space does. Roll also emits
    /// SwimDown (the Shift group: SwimDown/Sneak/CancelClimb, whose
    /// representative binding is Roll) so it sinks in freefly; in
    /// normal play SwimDown only sets move_z, which is read solely by
    /// swim/climb/fly states — rolling on land is unaffected, rolling
    /// in water dives.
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

    /// Finger down. Returns events to enqueue.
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
        // Buttons first (utility, then action cluster, then Tutorial).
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
                // While dead Respawn is the ONLY working control
                // (James: "Only respawn should work on death nothing
                // else"): utility bar, action cluster and Tutorial
                // are all inert. The pointer is still owned so its
                // release cannot fall through to look/joystick.
                if dead
                    && control.action != TouchAction::Input(GameInput::Respawn)
                {
                    self.pointers.insert(id, Pointer {
                        role: TouchRole::Tutorial,
                        origin: pos,
                        current: pos,
                    });
                    return events;
                }
                match control.action {
                    TouchAction::Input(input) => {
                        self.pointers.insert(id, Pointer {
                            role: TouchRole::Button(input),
                            origin: pos,
                            current: pos,
                        });
                        if !self.pressed.contains(&input) {
                            self.pressed.push(input);
                            self.emit_button(input, true, &mut events);
                        }
                        // Drawer taps close the drawer, except
                        // repeatable/hold inputs used in place.
                        if self.drawer_open
                            && DRAWER_ITEMS.iter().any(|(item, _)| *item == input)
                            && !matches!(
                                input,
                                GameInput::FreeLook
                                    | GameInput::ZoomIn
                                    | GameInput::ZoomOut
                                    | GameInput::MapZoomIn
                                    | GameInput::MapZoomOut
                                    | GameInput::PreviousSlot
                                    | GameInput::NextSlot
                            )
                        {
                            self.drawer_open = false;
                        }
                    },
                    TouchAction::Tutorial => {
                        self.pointers.insert(id, Pointer {
                            role: TouchRole::Tutorial,
                            origin: pos,
                            current: pos,
                        });
                        events.push(Event::TutorialButton);
                    },
                    TouchAction::Drawer => {
                        self.pointers.insert(id, Pointer {
                            role: TouchRole::Tutorial,
                            origin: pos,
                            current: pos,
                        });
                        self.drawer_open = !self.drawer_open;
                        if self.drawer_open {
                            self.drawer_page = 0;
                        } else {
                            // Release any drawer input still held.
                            let held: Vec<GameInput> = self
                                .pressed
                                .iter()
                                .copied()
                                .filter(|input| {
                                    DRAWER_ITEMS.iter().any(|(item, _)| item == input)
                                })
                                .collect();
                            for input in held {
                                self.pressed.retain(|i| *i != input);
                                self.emit_button(input, false, &mut events);
                            }
                        }
                    },
                    TouchAction::DrawerNext => {
                        self.pointers.insert(id, Pointer {
                            role: TouchRole::Tutorial,
                            origin: pos,
                            current: pos,
                        });
                        self.drawer_page = (self.drawer_page + 1) % 4;
                    },
                }
                return events;
            }
        }
        if dead {
            // Own the pointer, emit nothing: no joystick or camera
            // look behind the death screen.
            self.pointers.insert(id, Pointer {
                role: TouchRole::Tutorial,
                origin: pos,
                current: pos,
            });
            return events;
        }
        // Left zone: floating joystick (only one at a time).
        let has_joystick = self
            .pointers
            .values()
            .any(|p| p.role == TouchRole::Joystick);
        if !has_joystick && pos.x < size.x * 0.42 && pos.y > size.y * 0.30 {
            self.pointers.insert(id, Pointer {
                role: TouchRole::Joystick,
                origin: pos,
                current: pos,
            });
            self.joystick = Some((pos, pos, Self::joystick_radius(dp)));
            return events;
        }
        // Everything else on the right: camera look.
        self.pointers.insert(id, Pointer {
            role: TouchRole::Look,
            origin: pos,
            current: pos,
        });
        events
    }

    /// Finger moved.
    pub fn moved(&mut self, id: u64, pos: Vec2<f32>, dp: f32, pan_sensitivity: f32) -> Vec<Event> {
        let mut events = Vec::new();
        let Some(pointer) = self.pointers.get_mut(&id) else {
            return events;
        };
        let delta = pos - pointer.current;
        pointer.current = pos;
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
                self.joystick = Some((pointer.origin, pointer.origin + clamped, radius));
                // Analog movement: x right, y forward (screen-up).
                let mut v = Vec2::new(clamped.x / radius, -clamped.y / radius);
                let m = v.magnitude();
                if m < 0.16 {
                    v = Vec2::zero();
                } else if m > 1.0 {
                    v = v / m;
                }
                // Outer ring = full-speed run; inner = walk pace. Veloren has
                // no sprint GameInput: analog magnitude is the speed control,
                // exactly as with a gamepad stick.
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementX(v.x)));
                events.push(Event::AnalogGameInput(AnalogGameInput::MovementY(v.y)));
                // Outer ring also holds SpectateSpeedBoost (Ctrl on
                // desktop): freefly spectate speed x5. In normal play
                // nothing reads it except the auto-zoom-lock check.
                let boost = m >= 0.92;
                if boost != self.boost {
                    self.boost = boost;
                    events.push(Event::InputUpdate(
                        GameInput::SpectateSpeedBoost,
                        boost,
                    ));
                }
            },
            TouchRole::Look => {
                // Two look fingers = camera pinch zoom (same
                // Event::Zoom the mouse wheel emits; spread =
                // zoom in = negative). One finger = look drag.
                let look: Vec<Vec2<f32>> = self
                    .pointers
                    .values()
                    .filter(|p| p.role == TouchRole::Look)
                    .map(|p| p.current)
                    .collect();
                if look.len() >= 2 {
                    let dist = (look[0] - look[1]).magnitude();
                    if let Some(prev) = self.pinch_dist
                        && prev > 1.0
                    {
                        events.push(Event::Zoom(-(dist - prev) * 0.4));
                    }
                    self.pinch_dist = Some(dist);
                } else {
                    self.pinch_dist = None;
                    if delta.magnitude_squared() > 0.0 {
                        events.push(Event::CursorPan(
                            delta * (pan_sensitivity / 100.0) * 1.6,
                        ));
                    }
                }
            },
            TouchRole::Button(_) | TouchRole::Tutorial => {},
        }
        events
    }

    /// Finger up or cancelled: release whatever this pointer owned.
    pub fn ended(&mut self, id: u64) -> Vec<Event> {
        let mut events = Vec::new();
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
                },
                TouchRole::Tutorial => {},
                TouchRole::Button(input) => {
                    // Only release if no other finger still holds it.
                    let still_held = self
                        .pointers
                        .values()
                        .any(|p| p.role == TouchRole::Button(input));
                    if !still_held {
                        self.pressed.retain(|i| *i != input);
                        self.emit_button(input, false, &mut events);
                    }
                },
                TouchRole::Look => {},
            }
        }
        events
    }

    /// Release everything (suspend / menu opens / focus loss).
    pub fn release_all(&mut self) -> Vec<Event> {
        let ids: Vec<u64> = self.pointers.keys().copied().collect();
        let mut events = Vec::new();
        for id in ids {
            events.extend(self.ended(id));
        }
        self.joystick = None;
        self.pressed.clear();
        self.pinch_dist = None;
        events
    }

    pub fn is_active(&self) -> bool { !self.pointers.is_empty() }

    /// Does this pointer id already belong to the touch controls?
    /// Routing uses it so a finger that started on a button keeps
    /// its owner even if the routing mode changes mid-gesture
    /// (e.g. chat opens/closes under it).
    pub fn owns(&self, id: u64) -> bool { self.pointers.contains_key(&id) }
}


#[cfg(test)]
mod layout_tests {
    use super::*;

    fn layout(drawer: bool, page: u8) -> Vec<TouchControl> {
        TouchControls::layout(
            Vec2::new(2400.0, 1080.0),
            3.0,
            [0.0; 4],
            false,
            false,
            drawer,
            page,
        )
    }

    #[test]
    fn primary_controls_are_limited_to_five() {
        let controls = layout(false, 0);
        let primary = [
            GameInput::Primary,
            GameInput::Jump,
            GameInput::Secondary,
            GameInput::Roll,
            GameInput::Interact,
        ];
        for input in primary {
            assert!(controls.iter().any(|control| {
                control.action == TouchAction::Input(input)
            }));
        }
        assert_eq!(
            controls
                .iter()
                .filter(|control| {
                    matches!(
                        control.action,
                        TouchAction::Input(
                            GameInput::Primary
                                | GameInput::Jump
                                | GameInput::Secondary
                                | GameInput::Roll
                                | GameInput::Interact
                        )
                    )
                })
                .count(),
            5
        );
    }

    #[test]
    fn secondary_actions_are_paged_and_stay_inside_the_screen() {
        let mut displayed = 0;
        for page in 0..4 {
            let controls = layout(true, page);
            let page_items: Vec<_> = controls
                .iter()
                .filter(|control| {
                    DRAWER_ITEMS.iter().any(|(input, _)| {
                        control.action == TouchAction::Input(*input)
                    })
                })
                .collect();
            assert_eq!(page_items.len(), 11);
            assert_eq!(
                controls
                    .iter()
                    .filter(|control| control.action == TouchAction::DrawerNext)
                    .count(),
                1
            );
            displayed += page_items.len();
            for control in page_items.iter() {
                assert!(control.center.x - control.half.x >= 0.0);
                assert!(control.center.y - control.half.y >= 0.0);
                assert!(control.center.x + control.half.x <= 2400.0);
                assert!(control.center.y + control.half.y <= 1080.0);
            }
        }
        assert_eq!(displayed, DRAWER_ITEMS.len());
    }

    #[test]
    fn compact_layout_keeps_the_middle_of_the_world_clear() {
        let controls = layout(false, 0);
        assert!(controls
            .iter()
            .filter(|control| !control.label.is_empty())
            .all(|control| {
                let x = control.center.x / 2400.0;
                let y = control.center.y / 1080.0;
                !(0.40..=0.60).contains(&x) || !(0.20..=0.80).contains(&y)
            }));
    }
}
