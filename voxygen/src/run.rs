use crate::{
    Direction, GlobalState, PlayState, PlayStateResult,
    menu::main::MainMenuState,
    settings::get_fps,
    ui,
    window::{Event, EventLoop},
};
use common_base::{prof_span, span};
use std::{mem, time::Duration};
use tracing::debug;
use winit::event_loop::ActiveEventLoop;


/// Android performance logging: every ~10s log average FPS and
/// p95 frame time so phone sessions give tuning data.
#[cfg(target_os = "android")]
fn note_frame_android() {
    use std::sync::Mutex;
    static STATE: Mutex<Option<(std::time::Instant, Vec<f32>)>> = Mutex::new(None);
    let now = std::time::Instant::now();
    let mut guard = STATE.lock().unwrap();
    let (last, frames) = guard.get_or_insert_with(|| (now, Vec::new()));
    let dt = now.duration_since(*last).as_secs_f32();
    *last = now;
    if dt > 0.0 && dt < 1.0 {
        frames.push(dt);
    }
    if frames.len() >= 600 {
        let total: f32 = frames.iter().sum();
        let avg_fps = frames.len() as f32 / total.max(f32::EPSILON);
        let mut sorted = frames.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p95 = sorted[(sorted.len() as f32 * 0.95) as usize] * 1000.0;
        tracing::info!(
            "fps: avg={avg_fps:.1} p95_frame_ms={p95:.1} frames={} window_s={total:.1}",
            frames.len()
        );
        frames.clear();
        crate::render::save_pipeline_cache();
    }
}

pub fn run(
    global_state: GlobalState,
    event_loop: EventLoop,
) -> Result<(), winit::error::EventLoopError> {
    let mut runner = Runner::new(global_state);
    #[expect(deprecated)]
    event_loop.run(move |event, event_loop| runner.handle(event, event_loop))
}

/// Android: `GlobalState` (window + wgpu surface) can only be created
/// once a native window exists, i.e. on the first `Resumed` event.
/// Between `Suspended` and `Resumed` the surface is invalid, so ticking
/// and rendering pause and the surface is recreated on resume.
#[cfg(target_os = "android")]
pub fn run_android<F>(
    event_loop: EventLoop,
    init: F,
) -> Result<(), winit::error::EventLoopError>
where
    F: FnOnce(&ActiveEventLoop) -> GlobalState,
{
    let mut runner: Option<Runner> = None;
    let mut init = Some(init);
    #[expect(deprecated)]
    event_loop.run(move |event, event_loop| {
        match &event {
            winit::event::Event::Resumed if runner.is_none() => {
                let global_state = init.take().expect("init called once")(event_loop);
                runner = Some(Runner::new(global_state));
                return;
            },
            winit::event::Event::Suspended => {
                if let Some(runner) = &mut runner {
                    runner.on_suspended();
                }
                return;
            },
            winit::event::Event::Resumed => {
                if let Some(runner) = &mut runner {
                    runner.on_resumed();
                }
                return;
            },
            _ => {},
        }
        if let Some(runner) = &mut runner {
            runner.handle(event, event_loop);
        }
    })
}

struct Runner {
    global_state: GlobalState,
    states: Vec<Box<dyn PlayState>>,
    /// Android map pinch: active pointers while the full map is open
    /// (id -> physical px). One finger is the synthetic mouse (drag
    /// pan / buttons); two fingers pinch-zoom.
    #[cfg(target_os = "android")]
    map_pointers: Vec<(u64, vek::Vec2<f32>)>,
    #[cfg(target_os = "android")]
    map_pinch_dist: Option<f32>,
    /// Android bag long-press: (pointer id, start pos, current pos,
    /// press time, right-click already fired).
    #[cfg(target_os = "android")]
    menu_press: Option<(
        u64,
        winit::dpi::PhysicalPosition<f64>,
        winit::dpi::PhysicalPosition<f64>,
        std::time::Instant,
        bool,
    )>,
    /// Android: last touch routing mode, logged on transitions so a
    /// phone log shows exactly when/why cluster routing changed.
    #[cfg(target_os = "android")]
    last_touch_mode: &'static str,
    /// Android chat X: pointer that went down inside the X rect
    /// (touch-layer hit test, android15); release inside closes.
    #[cfg(target_os = "android")]
    chat_close_touch: Option<u64>,
    /// Android chat input row: pointer down inside the input
    /// rect (touch-layer hit test, android24); release inside
    /// requests field focus + keyboard.
    #[cfg(target_os = "android")]
    chat_input_touch: Option<u64>,
    /// Android settings X: pointer down inside the X rect
    /// (touch-layer hit test, android21); release inside
    /// closes via Escape (toggle_windows path).
    #[cfg(target_os = "android")]
    settings_close_touch: Option<u64>,
    /// Android25: generic window X (map/diary/social/bag/
    /// crafting/trade): pointer down inside a published X
    /// rect + window name; release inside closes via Escape.
    #[cfg(target_os = "android")]
    window_close_touch: Option<(u64, &'static str)>,
    /// Android chat touch logging throttle for Moved events.
    #[cfg(target_os = "android")]
    chat_touch_log_count: u32,
    // Used to ignore every other `MainEventsCleared`
    // This is a workaround for a bug on macos in which mouse motion events are only
    // reported every other cycle of the event loop
    // See: https://github.com/rust-windowing/winit/issues/1418
    polled_twice: bool,
    poll_span: Option<common_base::ProfSpan>,
    event_span: Option<common_base::ProfSpan>,
    suspended: bool,
}

impl Runner {
    fn new(mut global_state: GlobalState) -> Self {
        // Set up the initial play state.
        let mut states: Vec<Box<dyn PlayState>> =
            vec![Box::new(MainMenuState::new(&mut global_state))];
        states.last_mut().map(|current_state| {
            current_state.enter(&mut global_state, Direction::Forwards);
            let current_state = current_state.name();
            debug!(?current_state, "Started game with state");
        });
        Self {
            global_state,
            states,
            polled_twice: false,
            poll_span: None,
            event_span: None,
            suspended: false,
            #[cfg(target_os = "android")]
            map_pointers: Vec::new(),
            #[cfg(target_os = "android")]
            map_pinch_dist: None,
            #[cfg(target_os = "android")]
            menu_press: None,
            #[cfg(target_os = "android")]
            last_touch_mode: "",
            #[cfg(target_os = "android")]
            chat_close_touch: None,
            #[cfg(target_os = "android")]
            chat_input_touch: None,
            #[cfg(target_os = "android")]
            settings_close_touch: None,
            #[cfg(target_os = "android")]
            window_close_touch: None,
            #[cfg(target_os = "android")]
            chat_touch_log_count: 0,
        }
    }

    fn on_suspended(&mut self) {
        self.suspended = true;
        // Android23: no catch-up burst on return.
        self.global_state.clock.reset_after_pause();
        #[cfg(target_os = "android")]
        {
            crate::android::note_ime_hidden_by_user();
            crate::render::save_pipeline_cache();
        }
        self.global_state.window.on_suspended();
        self.global_state.audio.set_master_volume(0.0);
    }

    fn on_resumed(&mut self) {
        self.suspended = false;
        self.global_state.clock.reset_after_pause();
        self.global_state.window.on_resumed();
        let volume = self.global_state.settings.audio.master_volume.get_checked();
        self.global_state.audio.set_master_volume(volume);
    }

    /// Android touch: gameplay (cursor grabbed) goes to the native touch
    /// controls; menus/windows get a synthetic mouse so every existing
    /// conrod/iced widget works by tap and drag. One pointer owns the
    /// mouse at a time.
    #[cfg(target_os = "android")]
    fn note_touch_mode(&mut self, mode: &'static str) {
        if self.last_touch_mode != mode {
            tracing::info!(from = self.last_touch_mode, to = mode, "touch routing mode");
            self.last_touch_mode = mode;
        }
    }

    #[cfg(target_os = "android")]
    /// Android30: every synthetic touch-mouse button event is
    /// preceded, in the same event-loop turn, by CursorMoved at
    /// the exact touch position. `position` is physical pixels
    /// (winit Touch::location / CursorMoved space); conrod
    /// (ui::event) and iced (ui::ice::winit) each divide by the
    /// window scale_factor to logical coordinates, so hover and
    /// press land on the same widget with no offset. Started ->
    /// Pressed, Ended/Cancelled -> Released, Moved -> CursorMoved
    /// only (see handle_touch / handle_map_touch).
    #[cfg(target_os = "android")]
    fn dispatch_touch_mouse(
        &mut self,
        device_id: winit::event::DeviceId,
        position: winit::dpi::PhysicalPosition<f64>,
        state: winit::event::ElementState,
        button: winit::event::MouseButton,
    ) {
        use winit::event::WindowEvent;
        self.dispatch_window_event(WindowEvent::CursorMoved {
            device_id,
            position,
        });
        self.dispatch_window_event(WindowEvent::MouseInput {
            device_id,
            state,
            button,
        });
    }

    fn handle_touch(&mut self, touch: winit::event::Touch) {
        use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
        // A finger that already belongs to the touch controls keeps
        // its owner to release, whatever mode changes underneath it.
        if self.global_state.window.touch.owns(touch.id) {
            self.global_state.window.handle_touch_controls(touch);
            return;
        }
        // Single dead-state gate: while dead every touch routes to
        // the touch controls, whose dead mode accepts Respawn only.
        // No synthetic mouse, so no window can be opened or used.
        if self.global_state.window.touch_dead {
            self.note_touch_mode("dead-respawn-only");
            self.menu_press = None;
            self.map_pointers.clear();
            self.map_pinch_dist = None;
            self.global_state.window.handle_touch_controls(touch);
            return;
        }
        // Android25: every window's X handled in the touch
        // layer (rects published by HUD), before map/chat
        // routing can swallow the tap. Release inside the
        // same rect closes via Escape (toggle_windows /
        // trade-decline path), logged by window name.
        {
            let (x, y) = (touch.location.x as f32, touch.location.y as f32);
            let hit = self
                .global_state
                .window
                .touch_window_close_rects
                .iter()
                .find(|(_, [x0, y0, x1, y1])| {
                    x >= *x0 && x <= *x1 && y >= *y0 && y <= *y1
                })
                .map(|(name, _)| *name);
            match touch.phase {
                TouchPhase::Started if hit.is_some() => {
                    self.window_close_touch = Some((touch.id, hit.unwrap()));
                    return;
                },
                TouchPhase::Ended
                    if self.window_close_touch.map(|(id, _)| id)
                        == Some(touch.id) =>
                {
                    let (_, name) = self.window_close_touch.take().unwrap();
                    if hit == Some(name) {
                        tracing::info!(
                            target: "touch_gesture",
                            "window X tap (touch layer) -> closed window={name} x={x:.0} y={y:.0}"
                        );
                        self.global_state
                            .window
                            .touch_window_close_rects
                            .clear();
                        self.global_state.window.touch_map_open = false;
                        self.global_state.window.send_event(
                            Event::InputUpdate(
                                crate::game_input::GameInput::Escape,
                                true,
                            ),
                        );
                        self.global_state.window.send_event(
                            Event::InputUpdate(
                                crate::game_input::GameInput::Escape,
                                false,
                            ),
                        );
                    } else {
                        tracing::info!(
                            target: "touch_gesture",
                            "window X tap released outside rect window={name} x={x:.0} y={y:.0}"
                        );
                    }
                    return;
                },
                TouchPhase::Cancelled
                    if self.window_close_touch.map(|(id, _)| id)
                        == Some(touch.id) =>
                {
                    self.window_close_touch = None;
                    return;
                },
                TouchPhase::Moved
                    if self.window_close_touch.map(|(id, _)| id)
                        == Some(touch.id) =>
                {
                    return;
                },
                _ => {},
            }
        }
        // Full map: one finger = synthetic mouse (existing drag-pan
        // and buttons), two fingers = pinch zoom on the same
        // map_zoom the mouse wheel drives.
        if self.global_state.window.touch_map_open {
            self.note_touch_mode("map");
            self.handle_map_touch(touch);
            return;
        }
        self.map_pointers.clear();
        self.map_pinch_dist = None;
        // Chat/text typing is an explicit modal state (desktop
        // semantics: typing captures GameInputs). Only Chat (toggle
        // off) and Menu (Escape) utility buttons stay live; every
        // other touch is synthetic mouse for the chat widget, and
        // the overlay hides the cluster so nothing looks tappable
        // but dead. Sending, Chat again, Menu, or system Back all
        // close it and restore gameplay routing immediately.
        // Android21 fullscreen settings: close X handled in
        // the touch layer (rect published by HUD from the
        // visual's constants, like chat X). Other touches
        // fall through to synthetic mouse below; vertical
        // drags there become wheel scroll (see Moved).
        if self.global_state.window.touch_settings_open {
            self.note_touch_mode("settings");
            let (x, y) = (touch.location.x as f32, touch.location.y as f32);
            let rect = self.global_state.window.touch_settings_close_rect;
            let in_x = rect.is_some_and(|[x0, y0, x1, y1]| {
                x >= x0 && x <= x1 && y >= y0 && y <= y1
            });
            match touch.phase {
                TouchPhase::Started if in_x => {
                    self.settings_close_touch = Some(touch.id);
                    return;
                },
                TouchPhase::Ended
                    if self.settings_close_touch == Some(touch.id) =>
                {
                    self.settings_close_touch = None;
                    if in_x {
                        tracing::info!(
                            target: "touch_gesture",
                            "settings X tap (touch layer) -> closed x={x:.0} y={y:.0}"
                        );
                        self.global_state.window.touch_settings_open =
                            false;
                        self.global_state.window.touch_settings_close_rect =
                            None;
                        self.global_state.window.send_event(
                            Event::InputUpdate(
                                crate::game_input::GameInput::Escape,
                                true,
                            ),
                        );
                        self.global_state.window.send_event(
                            Event::InputUpdate(
                                crate::game_input::GameInput::Escape,
                                false,
                            ),
                        );
                    } else {
                        tracing::info!(
                            target: "touch_gesture",
                            "settings X tap released outside rect, not closing x={x:.0} y={y:.0}"
                        );
                    }
                    return;
                },
                TouchPhase::Cancelled | TouchPhase::Moved
                    if self.settings_close_touch == Some(touch.id) =>
                {
                    if touch.phase == TouchPhase::Cancelled {
                        self.settings_close_touch = None;
                    }
                    return;
                },
                _ => {},
            }
        }
        if self.global_state.window.touch_typing
            || self.global_state.window.touch_chat_open
        {
            // Fullscreen chat window (android12): touches are
            // synthetic mouse for the chat widgets — tabs,
            // history scroll, text field (tap field = keyboard,
            // opening the window alone never summons it).
            self.note_touch_mode("chat-window");
            // Android15: the close X is handled HERE, in the
            // touch layer, not via conrod synthetic mouse. That
            // path failed android11-14: HUD dropped Ui mouse
            // events while cursor_grabbed && !typing, so the X
            // (and tabs/field) never received taps. The rect is
            // published by the HUD each frame from the same
            // layout constants as the visual. Every chat touch
            // is logged with coordinates + routing decision so
            // a phone log proves where taps land.
            if self.global_state.window.touch_chat_open {
                let (x, y) = (touch.location.x as f32, touch.location.y as f32);
                let rect = self.global_state.window.touch_chat_close_rect;
                let in_x = rect.is_some_and(|[x0, y0, x1, y1]| {
                    x >= x0 && x <= x1 && y >= y0 && y <= y1
                });
                let log_it = match touch.phase {
                    TouchPhase::Moved => {
                        self.chat_touch_log_count =
                            self.chat_touch_log_count.wrapping_add(1);
                        self.chat_touch_log_count % 30 == 0
                    },
                    _ => true,
                };
                if log_it {
                    tracing::info!(
                        target: "touch_gesture",
                        "chat touch phase={:?} id={} x={:.0} y={:.0} in_x={} x_rect={:?} typing={}",
                        touch.phase,
                        touch.id,
                        x,
                        y,
                        in_x,
                        rect,
                        self.global_state.window.touch_typing,
                    );
                }
                match touch.phase {
                    TouchPhase::Started if in_x => {
                        self.chat_close_touch = Some(touch.id);
                        return;
                    },
                    TouchPhase::Ended
                        if self.chat_close_touch == Some(touch.id) =>
                    {
                        self.chat_close_touch = None;
                        if in_x {
                            tracing::info!(
                                target: "touch_gesture",
                                "chat X tap (touch layer) -> closed x={x:.0} y={y:.0}"
                            );
                            crate::android::note_ime_hidden_by_user();
                            self.global_state.window.touch_chat_open = false;
                            self.global_state.window.touch_chat_close_rect =
                                None;
                            // Same close path Back uses: Escape
                            // InputUpdate; HUD unfocuses and
                            // clears force_chat.
                            self.global_state.window.send_event(
                                Event::InputUpdate(
                                    crate::game_input::GameInput::Escape,
                                    true,
                                ),
                            );
                            self.global_state.window.send_event(
                                Event::InputUpdate(
                                    crate::game_input::GameInput::Escape,
                                    false,
                                ),
                            );
                        } else {
                            tracing::info!(
                                target: "touch_gesture",
                                "chat X tap released outside rect, not closing x={x:.0} y={y:.0}"
                            );
                        }
                        return;
                    },
                    TouchPhase::Cancelled
                        if self.chat_close_touch == Some(touch.id) =>
                    {
                        self.chat_close_touch = None;
                        return;
                    },
                    TouchPhase::Moved
                        if self.chat_close_touch == Some(touch.id) =>
                    {
                        return;
                    },
                    // Android24 input-row tap-to-focus: the
                    // conrod TextEdit rect is only the text line
                    // at the top of the row, so row taps below it
                    // never focused (James log veloren_247:
                    // repeated row taps, typing stayed false).
                    // Whole row (minus Send) hit-tested here;
                    // release inside requests focus, keyboard
                    // follows the focus sync. Consumed so the
                    // synthetic click cannot unfocus the field.
                    TouchPhase::Started
                        if self
                            .global_state
                            .window
                            .touch_chat_input_rect
                            .is_some_and(|[x0, y0, x1, y1]| {
                                x >= x0 && x <= x1 && y >= y0 && y <= y1
                            }) =>
                    {
                        self.chat_input_touch = Some(touch.id);
                        return;
                    },
                    TouchPhase::Ended
                        if self.chat_input_touch == Some(touch.id) =>
                    {
                        self.chat_input_touch = None;
                        let in_input = self
                            .global_state
                            .window
                            .touch_chat_input_rect
                            .is_some_and(|[x0, y0, x1, y1]| {
                                x >= x0 && x <= x1 && y >= y0 && y <= y1
                            });
                        if in_input {
                            tracing::info!(
                                target: "touch_gesture",
                                "chat input row tap (touch layer) -> focus request x={x:.0} y={y:.0}"
                            );
                            self.global_state
                                .window
                                .touch_chat_focus_request = true;
                            crate::android::request_ime_reassert();
                        } else {
                            tracing::info!(
                                target: "touch_gesture",
                                "chat input row tap released outside rect x={x:.0} y={y:.0}"
                            );
                        }
                        return;
                    },
                    TouchPhase::Cancelled | TouchPhase::Moved
                        if self.chat_input_touch == Some(touch.id) =>
                    {
                        if touch.phase == TouchPhase::Cancelled {
                            self.chat_input_touch = None;
                        }
                        return;
                    },
                    _ => {},
                }
            }
            // fall through to synthetic mouse below
        } else if self.global_state.window.is_cursor_grabbed()
            && self.global_state.window.touch_want_grab
        {
            self.note_touch_mode("gameplay");
            self.global_state.window.handle_touch_controls(touch);
            return;
        } else {
            self.note_touch_mode("menu-mouse");
        }
        let window = &mut self.global_state.window;
        match touch.phase {
            TouchPhase::Started => {
                if window.touch_mouse_id.is_none() {
                    window.touch_mouse_id = Some(touch.id);
                    self.menu_press = Some((
                        touch.id,
                        touch.location,
                        touch.location,
                        std::time::Instant::now(),
                        false,
                    ));
                    let pos = touch.location;
                    self.dispatch_touch_mouse(
                        touch.device_id,
                        pos,
                        ElementState::Pressed,
                        MouseButton::Left,
                    );
                }
            },
            TouchPhase::Moved => {
                // Android21 settings swipe-scroll: a vertical
                // drag in the fullscreen settings window is
                // injected as mouse wheel (conrod scroll_kids
                // areas scroll on wheel; finger dy sign maps
                // swipe-up -> wheel-down -> reveal below).
                // Horizontal drags stay synthetic mouse so
                // sliders still drag.
                if self.global_state.window.touch_settings_open
                    && self.global_state.window.touch_mouse_id
                        == Some(touch.id)
                    && let Some(press) = &self.menu_press
                    && press.0 == touch.id
                {
                    let total_dy = touch.location.y - press.1.y;
                    let total_dx = touch.location.x - press.1.x;
                    let dy = touch.location.y - press.2.y;
                    if total_dy.abs() > 24.0
                        && total_dy.abs() > total_dx.abs()
                        && dy != 0.0
                    {
                        self.dispatch_window_event(
                            WindowEvent::MouseWheel {
                                device_id: touch.device_id,
                                delta: winit::event::MouseScrollDelta::PixelDelta(
                                    winit::dpi::PhysicalPosition::new(0.0, dy),
                                ),
                                phase: winit::event::TouchPhase::Moved,
                            },
                        );
                    }
                }
                if let Some(press) = &mut self.menu_press
                    && press.0 == touch.id
                {
                    press.2 = touch.location;
                }
                if self.global_state.window.touch_mouse_id == Some(touch.id) {
                    self.dispatch_window_event(WindowEvent::CursorMoved {
                        device_id: touch.device_id,
                        position: touch.location,
                    });
                }
            },
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.menu_press.is_some_and(|press| press.0 == touch.id) {
                    self.menu_press = None;
                }
                if self.global_state.window.touch_mouse_id == Some(touch.id) {
                    // Android24: log every synthetic-mouse tap
                    // release (coords only, never typed content)
                    // so a phone log proves where field taps land
                    // in menus/windows; focus + keyboard transitions
                    // are logged by the focus sync.
                    tracing::info!(
                        target: "touch_gesture",
                        "menu/window tap release x={:.0} y={:.0} typing={} chat_open={} settings_open={}",
                        touch.location.x,
                        touch.location.y,
                        self.global_state.window.touch_typing,
                        self.global_state.window.touch_chat_open,
                        self.global_state.window.touch_settings_open,
                    );
                    // If this tap focused (or re-tapped) a text field,
                    // the post-tick sync shows/re-shows the keyboard.
                    crate::android::request_ime_reassert();
                    self.global_state.window.touch_mouse_id = None;
                    self.dispatch_touch_mouse(
                        touch.device_id,
                        touch.location,
                        ElementState::Released,
                        MouseButton::Left,
                    );
                }
            },
        }
    }

    /// Android full-map touch. Pointer ownership: the first finger
    /// owns the synthetic mouse (drag-pan/buttons, exactly as
    /// desktop); a second finger cancels that mouse press and the
    /// pair owns pinch-zoom until both lift — the remaining finger
    /// never resumes panning mid-gesture, so no jump.
    #[cfg(target_os = "android")]
    fn handle_map_touch(&mut self, touch: winit::event::Touch) {
        use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
        let pos = vek::Vec2::new(touch.location.x as f32, touch.location.y as f32);
        match touch.phase {
            TouchPhase::Started => {
                if self.map_pointers.iter().any(|(id, _)| *id == touch.id) {
                    return;
                }
                self.map_pointers.push((touch.id, pos));
                if self.map_pointers.len() == 1 {
                    // Synthetic mouse down (drag-pan / map buttons).
                    let window = &mut self.global_state.window;
                    window.touch_mouse_id = Some(touch.id);
                    self.dispatch_touch_mouse(
                        touch.device_id,
                        touch.location,
                        ElementState::Pressed,
                        MouseButton::Left,
                    );
                } else if self.map_pointers.len() == 2 {
                    // Pinch begins: end the mouse press so the drag
                    // does not fight the zoom.
                    if self.global_state.window.touch_mouse_id.is_some() {
                        self.global_state.window.touch_mouse_id = None;
                        self.dispatch_touch_mouse(
                            touch.device_id,
                            touch.location,
                            ElementState::Released,
                            MouseButton::Left,
                        );
                    }
                    let (a, b) = (self.map_pointers[0].1, self.map_pointers[1].1);
                    self.map_pinch_dist = Some((a - b).magnitude());
                    tracing::info!(target: "touch_gesture", "map pinch start dist={:.0}", (a - b).magnitude());
                }
            },
            TouchPhase::Moved => {
                if let Some(entry) = self.map_pointers.iter_mut().find(|(id, _)| *id == touch.id)
                {
                    entry.1 = pos;
                } else {
                    return;
                }
                if self.map_pointers.len() >= 2 {
                    let (a, b) = (self.map_pointers[0].1, self.map_pointers[1].1);
                    let dist = (a - b).magnitude();
                    if let Some(prev) = self.map_pinch_dist
                        && prev > 1.0
                        && dist > 1.0
                    {
                        let factor = f64::from(dist / prev);
                        if (factor - 1.0).abs() > 0.001 {
                            tracing::info!(target: "touch_gesture", "map pinch scale factor={factor:.4} dist={dist:.0}");
                            self.global_state
                                .window
                                .send_event(Event::MapPinchZoom(factor, (a + b) / 2.0));
                        }
                    }
                    self.map_pinch_dist = Some(dist);
                } else if self.global_state.window.touch_mouse_id == Some(touch.id) {
                    self.dispatch_window_event(WindowEvent::CursorMoved {
                        device_id: touch.device_id,
                        position: touch.location,
                    });
                }
            },
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.map_pointers.retain(|(id, _)| *id != touch.id);
                if self.map_pointers.len() < 2 && self.map_pinch_dist.take().is_some() {
                    tracing::info!(target: "touch_gesture", "map pinch end (zoom stays)");
                }
                if self.global_state.window.touch_mouse_id == Some(touch.id) {
                    self.global_state.window.touch_mouse_id = None;
                    self.dispatch_touch_mouse(
                        touch.device_id,
                        touch.location,
                        ElementState::Released,
                        MouseButton::Left,
                    );
                }
            },
        }
    }

    /// Android bag long-press = desktop right-click (use/consume/
    /// equip item, slot.rs clicks().right()). Fires once per press
    /// after 450ms held within a small radius, only while the bag
    /// is open so it cannot right-click anything else.
    #[cfg(target_os = "android")]
    fn check_menu_long_press(&mut self) {
        use winit::event::{ElementState, MouseButton};
        let Some((_, start, current, since, fired)) = self.menu_press else {
            return;
        };
        if fired || !self.global_state.window.touch_bag_open {
            return;
        }
        let moved = ((current.x - start.x).powi(2) + (current.y - start.y).powi(2)).sqrt();
        if moved > 24.0 || since.elapsed() < std::time::Duration::from_millis(450) {
            return;
        }
        if let Some(press) = &mut self.menu_press {
            press.4 = true;
        }
        let device_id = winit::event::DeviceId::dummy();
        self.dispatch_touch_mouse(
            device_id,
            current,
            ElementState::Pressed,
            MouseButton::Right,
        );
        self.dispatch_touch_mouse(
            device_id,
            current,
            ElementState::Released,
            MouseButton::Right,
        );
    }

    /// Feed a (possibly synthetic) window event through the same UI
    /// conversion + window handling as a real one.
    fn dispatch_window_event(&mut self, event: winit::event::WindowEvent) {
        let winit_event = winit::event::Event::WindowEvent {
            window_id: self.global_state.window.window().id(),
            event: event.clone(),
        };
        let window = &mut self.global_state.window;
        if let Some(ui_event) = ui::Event::try_from(&winit_event, window.window(), window.modifiers())
        {
            window.send_event(Event::Ui(ui_event));
        }
        for iced_event in ui::ice::window_events(&event, window.scale_factor(), window.modifiers())
        {
            window.send_event(Event::IcedUi(iced_event));
        }
        self.global_state.window.synthetic_touch_mouse = true;
        self.global_state
            .window
            .handle_window_event(event, &mut self.global_state.settings);
        self.global_state.window.synthetic_touch_mouse = false;
    }

    fn handle(
        &mut self,
        event: winit::event::Event<()>,
        event_loop: &ActiveEventLoop,
    ) {
        #[cfg(target_os = "android")]
        if !self.suspended
            && let winit::event::Event::WindowEvent {
                event: winit::event::WindowEvent::Touch(touch),
                ..
            } = &event
        {
            let touch = *touch;
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            self.handle_touch(touch);
            return;
        }
        #[cfg(target_os = "android")]
        if !self.suspended {
            self.check_menu_long_press();
        }
        let Runner {
            global_state,
            states,
            polled_twice,
            poll_span,
            event_span,
            suspended,
            ..
        } = self;
        // Continuously run loop since we handle sleeping; wait while
        // suspended so a backgrounded app does not spin.
        event_loop.set_control_flow(if *suspended {
            winit::event_loop::ControlFlow::Wait
        } else {
            winit::event_loop::ControlFlow::Poll
        });
        if *suspended {
            return;
        }

        // Android: system Back (KEYCODE_BACK -> BrowserBack) dismisses
        // the soft keyboard; it must not fall through to the game as
        // an unmapped key. In conrod chat/search typing it also
        // closes the field (Escape), restoring gameplay touch —
        // before android5 Back hid the keyboard but left typing
        // capture on, so the cluster stayed silently dead. In iced
        // menu fields focus stays — re-tapping reopens the keyboard
        // via the reassert path. (When the IME itself consumes Back
        // to hide, this never fires; Chat/Menu taps still close.)
        #[cfg(target_os = "android")]
        if let winit::event::Event::WindowEvent {
            event:
                winit::event::WindowEvent::KeyboardInput {
                    event: key_event, ..
                },
            ..
        } = &event
            && key_event.logical_key
                == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack)
        {
            if key_event.state == winit::event::ElementState::Pressed {
                crate::android::note_ime_hidden_by_user();
                if self.global_state.window.touch_typing
                    || self.global_state.window.touch_chat_open
                {
                    tracing::info!("Back pressed while chat open: closing chat");
                    self.global_state.window.send_event(Event::InputUpdate(
                        crate::game_input::GameInput::Escape,
                        true,
                    ));
                    self.global_state.window.send_event(Event::InputUpdate(
                        crate::game_input::GameInput::Escape,
                        false,
                    ));
                }
            }
            return;
        }

        // Log IME lifecycle (never the typed content) so a phone log
        // shows whether the keyboard delivered commits at all.
        #[cfg(target_os = "android")]
        if let winit::event::Event::WindowEvent {
            event: winit::event::WindowEvent::Ime(ime),
            ..
        } = &event
        {
            match ime {
                winit::event::Ime::Enabled => debug!("IME enabled"),
                winit::event::Ime::Disabled => debug!("IME disabled"),
                winit::event::Ime::Commit(text) => {
                    debug!(chars = text.chars().count(), "IME commit received")
                },
                winit::event::Ime::Preedit(text, _) => {
                    debug!(chars = text.chars().count(), "IME preedit received")
                },
            }
        }

        #[cfg(feature = "egui-ui")]
        if let winit::event::Event::WindowEvent { event, .. } = &event {
            let enabled_for_current_state = states.last().is_some_and(|state| state.egui_enabled());

            // Only send events to the egui UI when it is being displayed.
            if enabled_for_current_state && global_state.settings.interface.egui_enabled() {
                let response = global_state
                    .egui_state
                    .winit_state
                    .on_window_event(global_state.window.window(), event);
                if response.consumed {
                    return;
                }
            }
        }

        // Don't pass resize events to the ui, `Window` is responsible for:
        // - deduplicating them
        // - generating resize events for the ui
        // - ensuring consistent sizes are passed to the ui and to the renderer
        if !matches!(&event, winit::event::Event::WindowEvent {
            event: winit::event::WindowEvent::Resized(_),
            ..
        }) {
            let window = &mut global_state.window;
            // Get events for the ui.
            if let Some(event) = ui::Event::try_from(&event, window.window(), window.modifiers()) {
                window.send_event(Event::Ui(event));
            }
            // iced ui events
            if let winit::event::Event::WindowEvent { event, .. } = &event {
                for event in ui::ice::window_events(event, window.scale_factor(), window.modifiers())
                {
                    window.send_event(Event::IcedUi(event));
                }
            }
        }

        match event {
            winit::event::Event::NewEvents(_) => {
                event_span.take();
                prof_span!(span, "Process Events");
                *event_span = Some(span);
            },
            winit::event::Event::AboutToWait => {
                event_span.take();
                poll_span.take();
                if *polled_twice {
                    handle_main_events_cleared(states, event_loop, global_state);
                }
                prof_span!(span, "Poll Winit");
                *poll_span = Some(span);
                *polled_twice = !*polled_twice;
            },
            winit::event::Event::WindowEvent { event, .. } => {
                span!(_guard, "Handle WindowEvent");

                if let winit::event::WindowEvent::Focused(focused) = event {
                    // Android23: focus loss/gain must not speed the
                    // game up on return; reset frame pacing.
                    global_state.clock.reset_after_pause();
                    global_state.audio.set_master_volume(if focused {
                        global_state.settings.audio.master_volume.get_checked()
                    } else {
                        global_state
                            .settings
                            .audio
                            .inactive_master_volume_perc
                            .get_checked()
                            * global_state.settings.audio.master_volume.get_checked()
                    });
                }

                global_state
                    .window
                    .handle_window_event(event, &mut global_state.settings)
            },
            winit::event::Event::DeviceEvent { event, .. } => {
                span!(_guard, "Handle DeviceEvent");
                global_state.window.handle_device_event(event)
            },
            winit::event::Event::LoopExiting => {
                // Save any unsaved changes to settings and profile
                global_state
                    .settings
                    .save_to_file_warn(&global_state.config_dir);
                global_state
                    .profile
                    .save_to_file_warn(&global_state.config_dir);
            },
            _ => {},
        }
    }
}

fn handle_main_events_cleared(
    states: &mut Vec<Box<dyn PlayState>>,
    event_loop: &ActiveEventLoop,
    global_state: &mut GlobalState,
) {
    span!(guard, "Handle MainEventsCleared");
    // Screenshot / Fullscreen toggle
    global_state
        .window
        .resolve_deduplicated_events(&mut global_state.settings, &global_state.config_dir);
    // Run tick here

    // What's going on here?
    // ---------------------
    // The state system used by Voxygen allows for the easy development of
    // stack-based menus. For example, you may want a "title" state
    // that can push a "main menu" state on top of it, which can in
    // turn push a "settings" state or a "game session" state on top of it.
    // The code below manages the state transfer logic automatically so that we
    // don't have to re-engineer it for each menu we decide to add
    // to the game.
    let mut exit = true;
    while let Some(state_result) = states.last_mut().map(|last| {
        let events = global_state.window.fetch_events(&mut global_state.settings);
        last.tick(global_state, events)
    }) {
        // Implement state transfer logic.
        match state_result {
            PlayStateResult::Continue => {
                exit = false;
                break;
            },
            PlayStateResult::Shutdown => {
                // Clear the Discord activity before shutting down
                #[cfg(feature = "discord")]
                global_state.discord.clear_activity();

                debug!("Shutting down all states...");
                while states.last().is_some() {
                    states.pop().map(|old_state| {
                        debug!("Popped state '{}'.", old_state.name());
                        global_state.on_play_state_changed();
                    });
                }
            },
            PlayStateResult::Pop => {
                states.pop().map(|old_state| {
                    debug!("Popped state '{}'.", old_state.name());
                    global_state.on_play_state_changed();
                });
                states.last_mut().map(|new_state| {
                    new_state.enter(global_state, Direction::Backwards);
                });
            },
            PlayStateResult::Push(mut new_state) => {
                new_state.enter(global_state, Direction::Forwards);
                debug!("Pushed state '{}'.", new_state.name());
                states.push(new_state);
                global_state.on_play_state_changed();
            },
            PlayStateResult::Switch(mut new_state) => {
                new_state.enter(global_state, Direction::Forwards);
                states.last_mut().map(|old_state| {
                    debug!(
                        "Switching to state '{}' from state '{}'.",
                        new_state.name(),
                        old_state.name()
                    );
                    mem::swap(old_state, &mut new_state);
                    global_state.on_play_state_changed();
                });
            },
        }
    }

    if exit {
        event_loop.exit();
    }

    // Soft keyboard follows real text-field focus, published during
    // the tick above (iced menus / conrod HUD).
    #[cfg(target_os = "android")]
    crate::android::sync_soft_input();

    let mut capped_fps = false;

    drop(guard);

    #[cfg(feature = "egui-ui")]
    let scale_factor = global_state.window.scale_factor() as f32;

    if let Some(last) = states.last_mut() {
        capped_fps = last.capped_fps();

        span!(guard, "Render");

        #[cfg(feature = "egui-ui")]
        let mut platform_output = None;

        // Render the screen using the global renderer
        if let Some(mut drawer) = global_state
            .window
            .renderer_mut()
            .start_recording_frame(last.globals_bind_group())
            .expect("Unrecoverable render error when starting a new frame!")
        {
            if global_state.clear_shadows_next_frame {
                drawer.clear_shadows();
            }

            last.render(&mut drawer, &global_state.settings);

            #[cfg(feature = "egui-ui")]
            if last.egui_enabled() && global_state.settings.interface.egui_enabled() {
                platform_output =
                    Some(drawer.draw_egui(&mut global_state.egui_state.winit_state, scale_factor));
            }
        };

        #[cfg(feature = "egui-ui")]
        if let Some(output) = platform_output {
            global_state
                .egui_state
                .winit_state
                .handle_platform_output(global_state.window.window(), output);
        }

        if global_state.clear_shadows_next_frame {
            global_state.clear_shadows_next_frame = false;
        }

        drop(guard);
    }

    if !exit {
        // Wait for the next tick.
        span!(guard, "Main thread sleep");

        // Enforce an FPS cap for the non-game session play states to prevent them
        // running at hundreds/thousands of FPS resulting in high GPU usage for
        // effectively doing nothing.
        let max_fps = get_fps(global_state.settings.graphics.max_fps);
        let max_background_fps = u32::min(
            max_fps,
            get_fps(global_state.settings.graphics.max_background_fps),
        );
        let max_fps_focus_adjusted = if global_state.window.focused {
            max_fps
        } else {
            max_background_fps
        };

        const TITLE_SCREEN_FPS_CAP: u32 = 60;

        let target_fps = if capped_fps {
            u32::min(TITLE_SCREEN_FPS_CAP, max_fps_focus_adjusted)
        } else {
            max_fps_focus_adjusted
        };

        global_state
            .clock
            .set_target_dt(Duration::from_secs_f64(1.0 / target_fps as f64));
        global_state.clock.tick();
        #[cfg(target_os = "android")]
        note_frame_android();
        drop(guard);
        #[cfg(feature = "tracy")]
        common_base::tracy_client::frame_mark();

        // Maintain global state.
        global_state.maintain();
    }
}
