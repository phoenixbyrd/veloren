use crate::{
    Direction, GlobalState, PlayState, PlayStateResult, app, menu::main::MainMenuState,
    settings::get_fps, touch, ui,
    window::{Event, EventLoop},
};
use common_base::{prof_span, span};
use std::{mem, time::Duration};
use tracing::debug;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::ActiveEventLoop,
    window::WindowId,
};

struct App {
    global_state: Option<GlobalState>,
    states: Vec<Box<dyn PlayState>>,
    polled_twice: bool,
    touch: touch::TouchState,
    suspended: bool,
}

pub fn run(event_loop: EventLoop) {
    let mut app = App {
        global_state: None,
        states: Vec::new(),
        polled_twice: false,
        touch: touch::TouchState::default(),
        suspended: false,
    };
    event_loop.run_app(&mut app).unwrap();
}

impl App {
    fn feed_window_event(&mut self, event: WindowEvent) {
        let Some(global_state) = &mut self.global_state else { return };
        if !matches!(event, WindowEvent::Resized(_)) {
            let window = &mut global_state.window;
            let winit_event = winit::event::Event::WindowEvent {
                window_id: window.window().id(),
                event: event.clone(),
            };
            if let Some(ev) = ui::Event::try_from(&winit_event, window.window(), window.modifiers()) {
                window.send_event(Event::Ui(ev));
            }
            if let Some(ev) = ui::ice::window_event(&event, window.scale_factor(), window.modifiers()) {
                window.send_event(Event::IcedUi(ev));
            }
        }
        if let WindowEvent::Focused(focused) = event {
            global_state.audio.set_master_volume(if focused {
                global_state.settings.audio.master_volume.get_checked()
            } else {
                global_state.settings.audio.inactive_master_volume_perc.get_checked()
                    * global_state.settings.audio.master_volume.get_checked()
            });
            if focused {
                global_state.clock.reset_after_pause();
            }
        }
        global_state.window.handle_window_event(event, &mut global_state.settings);
    }

    fn feed_touch_out(&mut self, outs: Vec<touch::Out>) {
        for out in outs {
            match out {
                touch::Out::Game(ev) => {
                    if let Some(gs) = &mut self.global_state {
                        gs.window.send_event(ev);
                    }
                },
                touch::Out::Mouse(x, y, pressed) => {
                    self.feed_window_event(WindowEvent::CursorMoved {
                        device_id: winit::event::DeviceId::dummy(),
                        position: winit::dpi::PhysicalPosition::new(x, y),
                    });
                    if let Some(p) = pressed {
                        self.feed_window_event(WindowEvent::MouseInput {
                            device_id: winit::event::DeviceId::dummy(),
                            state: if p { ElementState::Pressed } else { ElementState::Released },
                            button: MouseButton::Left,
                        });
                    }
                },
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.suspended = false;
        if self.global_state.is_none() {
            let mut gs = app::build_global_state(event_loop);
            let mut states: Vec<Box<dyn PlayState>> =
                vec![Box::new(MainMenuState::new(&mut gs))];
            states.last_mut().map(|s| {
                s.enter(&mut gs, Direction::Forwards);
                debug!(state = s.name(), "Started game");
            });
            self.states = states;
            self.global_state = Some(gs);
        } else if let Some(gs) = &mut self.global_state {
            gs.clock.reset_after_pause();
            gs.window.needs_refresh_resize();
            tracing::info!("resumed: surface/insets refreshed, clock reset");
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.suspended = true;
        if let Some(gs) = &mut self.global_state {
            gs.clock.reset_after_pause();
            gs.settings.save_to_file_warn(&gs.config_dir);
            gs.profile.save_to_file_warn(&gs.config_dir);
        }
        tracing::info!("suspended");
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.global_state.is_none() || self.suspended {
            return;
        }
        // Touch interception (Android): gestures + synthetic mouse for menus.
        if let WindowEvent::Touch(t) = event {
            if let Some(gs) = &self.global_state {
                let size = gs.window.window().inner_size();
                self.touch.set_view(size.width as f64, size.height as f64);
            }
            let (x, y) = (t.location.x, t.location.y);
            let outs = match t.phase {
                TouchPhase::Started => self.touch.down(t.id, x, y),
                TouchPhase::Moved => self.touch.moved(t.id, x, y),
                TouchPhase::Ended => self.touch.up(t.id, x, y, false),
                TouchPhase::Cancelled => self.touch.up(t.id, x, y, true),
            };
            self.feed_touch_out(outs);
            return;
        }
        // IME commits from soft keyboard: feed conrod text/Enter directly
        // (winit KeyEvent cannot be constructed outside winit).
        if let WindowEvent::Ime(ime) = &event {
            if let winit::event::Ime::Commit(text) = ime {
                if let Some(gs) = &mut self.global_state {
                    for ch in text.chars() {
                        if ch == '\n' || ch == '\r' {
                            gs.window.send_event(Event::Ui(ui::Event(
                                conrod_core::event::Input::Press(
                                    conrod_core::input::Button::Keyboard(
                                        conrod_core::input::keyboard::Key::Return,
                                    ),
                                ),
                            )));
                            gs.window.send_event(Event::Ui(ui::Event(
                                conrod_core::event::Input::Release(
                                    conrod_core::input::Button::Keyboard(
                                        conrod_core::input::keyboard::Key::Return,
                                    ),
                                ),
                            )));
                        } else if !ch.is_control() {
                            gs.window.send_event(Event::Ui(ui::Event(
                                conrod_core::event::Input::Text(ch.to_string()),
                            )));
                        }
                    }
                }
            }
            return;
        }
        self.feed_window_event(event);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if let Some(gs) = &mut self.global_state {
            gs.window.handle_device_event(event);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
        if self.global_state.is_none() || self.suspended {
            return;
        }
        if self.polled_twice {
            let outs = self.touch.tick();
            self.feed_touch_out(outs);
            if let Some(gs) = &mut self.global_state {
                handle_main_events_cleared(&mut self.states, event_loop, gs);
            }
        }
        self.polled_twice = !self.polled_twice;
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gs) = &mut self.global_state {
            gs.settings.save_to_file_warn(&gs.config_dir);
            gs.profile.save_to_file_warn(&gs.config_dir);
        }
    }
}

fn handle_main_events_cleared(
    states: &mut Vec<Box<dyn PlayState>>,
    event_loop: &ActiveEventLoop,
    global_state: &mut GlobalState,
) {
    span!(guard, "Handle MainEventsCleared");
    global_state
        .window
        .resolve_deduplicated_events(&mut global_state.settings, &global_state.config_dir);
    let mut exit = true;
    while let Some(state_result) = states.last_mut().map(|last| {
        let events = global_state.window.fetch_events(&mut global_state.settings);
        last.tick(global_state, events)
    }) {
        match state_result {
            PlayStateResult::Continue => {
                exit = false;
                break;
            },
            PlayStateResult::Shutdown => {
                #[cfg(feature = "discord")]
                global_state.discord.clear_activity();
                while states.last().is_some() {
                    states.pop().map(|_| global_state.on_play_state_changed());
                }
            },
            PlayStateResult::Pop => {
                states.pop().map(|_| global_state.on_play_state_changed());
                states.last_mut().map(|s| s.enter(global_state, Direction::Backwards));
            },
            PlayStateResult::Push(mut new_state) => {
                new_state.enter(global_state, Direction::Forwards);
                states.push(new_state);
                global_state.on_play_state_changed();
            },
            PlayStateResult::Switch(mut new_state) => {
                new_state.enter(global_state, Direction::Forwards);
                states.last_mut().map(|old| {
                    mem::swap(old, &mut new_state);
                    global_state.on_play_state_changed();
                });
            },
        }
    }
    if exit {
        event_loop.exit();
    }
    let mut capped_fps = false;
    drop(guard);
    #[cfg(feature = "egui-ui")]
    let scale_factor = global_state.window.scale_factor() as f32;
    if let Some(last) = states.last_mut() {
        capped_fps = last.capped_fps();
        span!(guard, "Render");
        #[cfg(feature = "egui-ui")]
        let mut platform_output = None;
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
        span!(guard, "Main thread sleep");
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
        drop(guard);
        global_state.maintain();
    }
}
