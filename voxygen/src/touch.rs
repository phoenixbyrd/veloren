//! Fresh touch controls for the test branch, implementing James's settled
//! scheme as requirements (not copied from any branch):
//! left floating joystick (double-tap = crawl), Sneak/Glide buttons,
//! right-drag look, whole-screen pinch zoom, single tap jump (100ms
//! disambiguation), quick double tap roll (no jump), long-hold block only
//! when sword drawn, Sword button tap swing / long-hold sheath, action bar,
//! dead = only Respawn. Menu/window touches become synthetic mouse with
//! CursorMoved before press.

use crate::{game_input::GameInput, window::Event};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub static IN_GAME: AtomicBool = AtomicBool::new(false);
pub static WINDOW_OPEN: AtomicBool = AtomicBool::new(false);
pub static DEAD: AtomicBool = AtomicBool::new(false);
pub static TYPING: AtomicBool = AtomicBool::new(false);
pub static SWORD_DRAWN: AtomicBool = AtomicBool::new(false);
pub static BAR_OPEN: AtomicBool = AtomicBool::new(false);
pub static LEFT_HANDED: AtomicBool = AtomicBool::new(false);

pub fn publish(in_game: bool, window: bool, dead: bool, typing: bool, sword: bool) {
    IN_GAME.store(in_game, Ordering::Relaxed);
    WINDOW_OPEN.store(window, Ordering::Relaxed);
    DEAD.store(dead, Ordering::Relaxed);
    TYPING.store(typing, Ordering::Relaxed);
    SWORD_DRAWN.store(sword, Ordering::Relaxed);
}

/// Button rects in physical px, published by HUD each frame:
/// (name, x, y, w, h). Names: sword, sneak, glide, respawn, actions,
/// menu, chat, map, bag, craft, diary, social, settings, trade, lantern.
pub static BUTTONS: std::sync::Mutex<Vec<(&'static str, f64, f64, f64, f64)>> =
    std::sync::Mutex::new(Vec::new());
pub fn publish_buttons(b: Vec<(&'static str, f64, f64, f64, f64)>) {
    if let Ok(mut g) = BUTTONS.lock() {
        *g = b;
    }
}
fn button_at(x: f64, y: f64) -> Option<&'static str> {
    BUTTONS.lock().ok()?.iter().find(|(_, bx, by, bw, bh)| {
        x >= *bx && x < bx + bw && y >= *by && y < by + bh
    }).map(|(n, ..)| *n)
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Joystick,
    Look,
    Button(&'static str),
    MenuMouse,
    Pinch,
    Dead,
}
#[derive(Clone, Copy)]
struct Finger {
    role: Role,
    start: (f64, f64),
    pos: (f64, f64),
    since: Instant,
    moved: f64,
    long_fired: bool,
}

pub struct TouchState {
    fingers: HashMap<u64, Finger>,
    joy_origin: Option<(f64, f64)>,
    joy_vec: (f32, f32),
    pinch_dist: Option<f64>,
    pending_jump: Option<Instant>,
    last_tap_end: Option<Instant>,
    last_joy_tap_end: Option<Instant>,
    held: Vec<(GameInput, Instant)>, // timed pulses to release
    sword_down: Option<Instant>,
    sword_long_fired: bool,
    view: (f64, f64),
}
impl Default for TouchState {
    fn default() -> Self {
        Self {
            fingers: HashMap::new(),
            joy_origin: None,
            joy_vec: (0.0, 0.0),
            pinch_dist: None,
            pending_jump: None,
            last_tap_end: None,
            last_joy_tap_end: None,
            held: Vec::new(),
            sword_down: None,
            sword_long_fired: false,
            view: (3120.0, 1440.0),
        }
    }
}

pub enum Out {
    Game(Event),
    /// synthetic mouse for menus/windows: (x, y, pressed: Option<bool>)
    Mouse(f64, f64, Option<bool>),
}

const TAP_MS: u128 = 350;
const JUMP_DELAY_MS: u128 = 100;
const LONG_MS: u128 = 500;
const BLOCK_MS: u128 = 550;

impl TouchState {
    pub fn set_view(&mut self, w: f64, h: f64) {
        if w > 0.0 && h > 0.0 {
            self.view = (w, h);
        }
    }
    fn pulse(&mut self, out: &mut Vec<Out>, input: GameInput, ms: u64) {
        out.push(Out::Game(Event::InputUpdate(input, true)));
        self.held.push((input, Instant::now() + Duration::from_millis(ms)));
    }
    fn left_side(&self, x: f64) -> bool {
        if LEFT_HANDED.load(Ordering::Relaxed) {
            x > self.view.0 * 0.55
        } else {
            x < self.view.0 * 0.45
        }
    }

    pub fn down(&mut self, id: u64, x: f64, y: f64) -> Vec<Out> {
        let mut out = Vec::new();
        if DEAD.load(Ordering::Relaxed) {
            if button_at(x, y) == Some("respawn") {
                self.pulse(&mut out, GameInput::Respawn, 200);
            }
            self.fingers.insert(id, Finger { role: Role::Dead, start: (x, y), pos: (x, y), since: Instant::now(), moved: 0.0, long_fired: false });
            return out;
        }
        if !IN_GAME.load(Ordering::Relaxed) || WINDOW_OPEN.load(Ordering::Relaxed) || TYPING.load(Ordering::Relaxed) {
            out.push(Out::Mouse(x, y, None));
            out.push(Out::Mouse(x, y, Some(true)));
            self.fingers.insert(id, Finger { role: Role::MenuMouse, start: (x, y), pos: (x, y), since: Instant::now(), moved: 0.0, long_fired: false });
            return out;
        }
        if let Some(name) = button_at(x, y) {
            self.fingers.insert(id, Finger { role: Role::Button(name), start: (x, y), pos: (x, y), since: Instant::now(), moved: 0.0, long_fired: false });
            match name {
                "sword" => {
                    self.sword_down = Some(Instant::now());
                    self.sword_long_fired = false;
                },
                "sneak" => out.push(Out::Game(Event::InputUpdate(GameInput::Sneak, true))),
                "glide" => out.push(Out::Game(Event::InputUpdate(GameInput::Glide, true))),
                "actions" => {
                    let open = !BAR_OPEN.load(Ordering::Relaxed);
                    BAR_OPEN.store(open, Ordering::Relaxed);
                },
                "menu" => self.pulse(&mut out, GameInput::Escape, 120),
                "chat" => self.pulse(&mut out, GameInput::Chat, 120),
                "map" => self.pulse(&mut out, GameInput::Map, 120),
                "bag" => self.pulse(&mut out, GameInput::Inventory, 120),
                "craft" => self.pulse(&mut out, GameInput::Crafting, 120),
                "diary" => self.pulse(&mut out, GameInput::Diary, 120),
                "social" => self.pulse(&mut out, GameInput::Social, 120),
                "settings" => self.pulse(&mut out, GameInput::Settings, 120),
                "trade" => self.pulse(&mut out, GameInput::Trade, 120),
                "lantern" => self.pulse(&mut out, GameInput::ToggleLantern, 120),
                _ => {},
            }
            return out;
        }
        // second non-button finger anywhere -> pinch (whole screen)
        let others: Vec<(f64, f64)> = self.fingers.values()
            .filter(|f| matches!(f.role, Role::Joystick | Role::Look))
            .map(|f| f.pos).collect();
        if let Some(&(ox, oy)) = others.first() {
            // twin-stick guard handled in move(): pinch only if distance
            // change dominates; here mark pinch candidate
            self.pinch_dist = Some(((x - ox).powi(2) + (y - oy).powi(2)).sqrt());
            self.pending_jump = None;
            for f in self.fingers.values_mut() {
                if matches!(f.role, Role::Joystick | Role::Look) {
                    f.role = Role::Pinch;
                }
            }
            self.joy_vec = (0.0, 0.0);
            out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementX(0.0))));
            out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementY(0.0))));
            self.fingers.insert(id, Finger { role: Role::Pinch, start: (x, y), pos: (x, y), since: Instant::now(), moved: 0.0, long_fired: false });
            tracing::info!("camera pinch start whole-screen");
            return out;
        }
        let role = if self.left_side(x) {
            self.joy_origin = Some((x, y));
            Role::Joystick
        } else {
            Role::Look
        };
        self.fingers.insert(id, Finger { role, start: (x, y), pos: (x, y), since: Instant::now(), moved: 0.0, long_fired: false });
        out
    }

    pub fn moved(&mut self, id: u64, x: f64, y: f64) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(f) = self.fingers.get_mut(&id) else { return out };
        let (dx, dy) = (x - f.pos.0, y - f.pos.1);
        f.moved += (dx * dx + dy * dy).sqrt();
        f.pos = (x, y);
        match f.role {
            Role::MenuMouse => out.push(Out::Mouse(x, y, None)),
            Role::Look => {
                if f.moved > 12.0 {
                    out.push(Out::Game(Event::CursorPan(vek::Vec2::new(dx as f32 * 0.35, dy as f32 * 0.35))));
                }
            },
            Role::Joystick => {
                if let Some((ox, oy)) = self.joy_origin {
                    let radius = self.view.1 * 0.16;
                    let mut vx = ((x - ox) / radius) as f32;
                    let mut vy = ((oy - y) / radius) as f32;
                    let mag = (vx * vx + vy * vy).sqrt();
                    if mag > 1.0 {
                        vx /= mag;
                        vy /= mag;
                    }
                    if mag < 0.12 {
                        vx = 0.0;
                        vy = 0.0;
                    }
                    self.joy_vec = (vx, vy);
                    out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementX(vx))));
                    out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementY(vy))));
                }
            },
            Role::Pinch => {
                let pts: Vec<(f64, f64)> = self.fingers.values()
                    .filter(|f| f.role == Role::Pinch).map(|f| f.pos).collect();
                if pts.len() >= 2 {
                    let d = ((pts[0].0 - pts[1].0).powi(2) + (pts[0].1 - pts[1].1).powi(2)).sqrt();
                    if let Some(prev) = self.pinch_dist {
                        if prev > 1.0 && d > 1.0 {
                            let ratio = (d / prev) as f32;
                            // Zoom event: positive = zoom in per session handling;
                            // scale by log ratio for smooth Zeetures feel
                            out.push(Out::Game(Event::Zoom(-ratio.ln() * 18.0)));
                            tracing::info!(ratio, "camera pinch scale");
                        }
                    }
                    self.pinch_dist = Some(d);
                }
            },
            _ => {},
        }
        out
    }

    pub fn up(&mut self, id: u64, x: f64, y: f64, cancelled: bool) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(f) = self.fingers.remove(&id) else { return out };
        match f.role {
            Role::MenuMouse => {
                out.push(Out::Mouse(x, y, None));
                out.push(Out::Mouse(x, y, Some(false)));
            },
            Role::Button(name) => match name {
                "sword" => {
                    if !self.sword_long_fired && !cancelled {
                        // tap: swing every press (draw+swing handled by game)
                        self.pulse(&mut out, GameInput::Primary, 160);
                    }
                    self.sword_down = None;
                },
                "sneak" => out.push(Out::Game(Event::InputUpdate(GameInput::Sneak, false))),
                "glide" => out.push(Out::Game(Event::InputUpdate(GameInput::Glide, false))),
                _ => {},
            },
            Role::Joystick => {
                self.joy_vec = (0.0, 0.0);
                self.joy_origin = None;
                out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementX(0.0))));
                out.push(Out::Game(Event::AnalogGameInput(crate::window::AnalogGameInput::MovementY(0.0))));
                // double-tap joystick = crawl toggle
                if f.since.elapsed().as_millis() < TAP_MS && f.moved < 30.0 {
                    if self.last_joy_tap_end.is_some_and(|t| t.elapsed().as_millis() < 400) {
                        self.pulse(&mut out, GameInput::Crawl, 200);
                        self.last_joy_tap_end = None;
                    } else {
                        self.last_joy_tap_end = Some(Instant::now());
                    }
                }
            },
            Role::Look => {
                if f.long_fired {
                    out.push(Out::Game(Event::InputUpdate(GameInput::Block, false)));
                } else if !cancelled && f.since.elapsed().as_millis() < TAP_MS && f.moved < 36.0 {
                    // tap: jump after delay, or roll on quick double tap
                    if self.last_tap_end.is_some_and(|t| t.elapsed().as_millis() < 400)
                        || self.pending_jump.is_some()
                    {
                        self.pending_jump = None;
                        self.last_tap_end = None;
                        self.pulse(&mut out, GameInput::Roll, 350);
                        tracing::info!("double tap roll (no jump)");
                    } else {
                        self.last_tap_end = Some(Instant::now());
                        self.pending_jump = Some(Instant::now());
                    }
                }
            },
            Role::Pinch => {
                self.pinch_dist = None;
                // remaining pinch finger becomes inert until release
                for f in self.fingers.values_mut() {
                    if f.role == Role::Pinch {
                        f.role = Role::Dead;
                    }
                }
                tracing::info!("camera pinch end");
            },
            Role::Dead => {},
        }
        out
    }

    /// Per-frame: fire pending jump, long-hold block/sheath, release pulses.
    pub fn tick(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        if let Some(t) = self.pending_jump {
            if t.elapsed().as_millis() >= JUMP_DELAY_MS {
                self.pending_jump = None;
                self.pulse(&mut out, GameInput::Jump, 200);
                self.pulse(&mut out, GameInput::SwimUp, 200);
                tracing::info!("tap jump");
            }
        }
        // sword long hold -> sheath
        if let Some(t) = self.sword_down {
            if !self.sword_long_fired && t.elapsed().as_millis() >= LONG_MS {
                self.sword_long_fired = true;
                if SWORD_DRAWN.load(Ordering::Relaxed) {
                    self.pulse(&mut out, GameInput::ToggleWield, 200);
                    tracing::info!("sword long hold -> sheath");
                }
            }
        }
        // look long-hold still -> block only when drawn
        let mut block = false;
        for f in self.fingers.values_mut() {
            if f.role == Role::Look && !f.long_fired && f.moved < 24.0
                && f.since.elapsed().as_millis() >= BLOCK_MS
            {
                f.long_fired = true;
                block = SWORD_DRAWN.load(Ordering::Relaxed);
            }
        }
        if block {
            out.push(Out::Game(Event::InputUpdate(GameInput::Block, true)));
            tracing::info!("long hold block");
        }
        let now = Instant::now();
        self.held.retain(|(input, until)| {
            if now >= *until {
                out.push(Out::Game(Event::InputUpdate(*input, false)));
                false
            } else {
                true
            }
        });
        out
    }
    pub fn joy(&self) -> (Option<(f64, f64)>, (f32, f32)) {
        (self.joy_origin, self.joy_vec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tap_jump_double_roll() {
        IN_GAME.store(true, Ordering::Relaxed);
        WINDOW_OPEN.store(false, Ordering::Relaxed);
        DEAD.store(false, Ordering::Relaxed);
        let mut t = TouchState::default();
        t.set_view(3120.0, 1440.0);
        t.down(1, 2400.0, 700.0);
        t.up(1, 2400.0, 700.0, false);
        std::thread::sleep(Duration::from_millis(120));
        let out = t.tick();
        assert!(out.iter().any(|o| matches!(o, Out::Game(Event::InputUpdate(GameInput::Jump, true)))));
    }
}
