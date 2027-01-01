//! Android entrypoint and platform glue (NativeActivity via winit's
//! android-native-activity backend).
//!
//! First run extracts the bundled `veloren-assets.tar.gz` APK asset into
//! the app's internal data directory and points Veloren's existing
//! `VELOREN_ASSETS` / `VELOREN_USERDATA` environment overrides at it, so
//! asset loading, settings, profile and singleplayer saves all use the
//! unmodified desktop code paths.

use std::{
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};
use tracing::info;
use winit::platform::android::{
    EventLoopBuilderExtAndroid,
    activity::{AndroidApp, WindowManagerFlags},
};

static APP: OnceLock<AndroidApp> = OnceLock::new();

pub fn app() -> Option<&'static AndroidApp> { APP.get() }

pub fn internal_data_path() -> Option<std::path::PathBuf> {
    APP.get().and_then(|app| app.internal_data_path())
}

pub fn show_soft_input() {
    if let Some(app) = app() {
        // Explicit request (flags = 0), not SHOW_IMPLICIT: implicit
        // shows are for system-initiated requests and may be suppressed
        // when the user has not just tapped a text field.
        app.show_soft_input(false);
    }
}

/// Immersive fullscreen (android30): hide status/nav decorations
/// and lay out in the full screen incl. cutout short edges
/// (manifest windowLayoutInDisplayCutoutMode=shortEdges). Safe-area
/// insets are still applied to UI layout via `safe_insets`, so
/// controls never sit under the cutout/gesture bar. Reapplied on
/// resume because Android restores system bars after app switches.
pub fn apply_immersive_fullscreen() {
    if let Some(app) = app() {
        app.set_window_flags(
            WindowManagerFlags::FULLSCREEN
                | WindowManagerFlags::LAYOUT_IN_SCREEN
                | WindowManagerFlags::LAYOUT_INSET_DECOR
                | WindowManagerFlags::KEEP_SCREEN_ON,
            WindowManagerFlags::FORCE_NOT_FULLSCREEN,
        );
    }
}

pub fn hide_soft_input() {
    if let Some(app) = app() {
        app.hide_soft_input(false);
    }
}

/// Which UI layer currently has a focused text field. The iced menus
/// (character name, login/server, world name/seed) and the conrod HUD
/// (chat, crafting/social/trade search, settings) publish their focus
/// state every frame they maintain; `sync_soft_input` (called once per
/// tick from the runner) turns transitions into soft-keyboard
/// show/hide. Before android3 nothing ever called `show_soft_input`
/// on focus — `set_ime_allowed(true)` fired once at window creation —
/// so tapping a text field focused it with no keyboard.
#[derive(Clone, Copy)]
pub enum TextFocusSource {
    Iced,
    Conrod,
}

const FOCUS_ICED: u8 = 0b01;
const FOCUS_CONROD: u8 = 0b10;
static TEXT_FOCUS: AtomicU8 = AtomicU8::new(0);
static IME_SHOWN: AtomicBool = AtomicBool::new(false);
static IME_REASSERT: AtomicBool = AtomicBool::new(false);

pub fn set_text_focus(source: TextFocusSource, focused: bool) {
    let bit = match source {
        TextFocusSource::Iced => FOCUS_ICED,
        TextFocusSource::Conrod => FOCUS_CONROD,
    };
    let prev = TEXT_FOCUS.load(Ordering::Relaxed);
    let next = if focused { prev | bit } else { prev & !bit };
    if next != prev {
        TEXT_FOCUS.store(next, Ordering::Relaxed);
        info!(
            source = match source {
                TextFocusSource::Iced => "iced",
                TextFocusSource::Conrod => "conrod",
            },
            focused,
            any_focused = next != 0,
            "text field focus changed"
        );
    }
}

/// Play-state transitions: the outgoing state's UI stops publishing,
/// so drop both bits rather than leaving a stale focused flag (and a
/// stuck keyboard) behind.
pub fn clear_text_focus() {
    if TEXT_FOCUS.swap(0, Ordering::Relaxed) != 0 {
        info!("text field focus cleared (state transition)");
    }
}

/// A menu tap just ended. If a text field is (still) focused after the
/// tick processes it, show the keyboard even without a focus
/// transition — this is how re-tapping the field reopens the keyboard
/// after the user dismissed it with the system Back button, which
/// hides the IME without unfocusing the field.
pub fn request_ime_reassert() { IME_REASSERT.store(true, Ordering::Relaxed); }

/// The user dismissed the keyboard (system Back reached the app).
/// Focus is unchanged; the next menu tap reasserts via
/// `request_ime_reassert`.
pub fn note_ime_hidden_by_user() {
    if IME_SHOWN.swap(false, Ordering::Relaxed) {
        info!("soft keyboard hidden by user (Back)");
    }
    hide_soft_input();
}

/// Called once per tick after the play state has processed events and
/// maintained its UI, so focus flags are current for this frame.
pub fn sync_soft_input() {
    let focused = TEXT_FOCUS.load(Ordering::Relaxed) != 0;
    let reassert = IME_REASSERT.swap(false, Ordering::Relaxed);
    let shown = IME_SHOWN.load(Ordering::Relaxed);
    if focused && (!shown || reassert) {
        info!(reassert, "showing soft keyboard for focused text field");
        show_soft_input();
        IME_SHOWN.store(true, Ordering::Relaxed);
    } else if !focused && shown {
        info!("hiding soft keyboard (no text field focused)");
        hide_soft_input();
        IME_SHOWN.store(false, Ordering::Relaxed);
    }
}

/// Safe-area insets in physical pixels: [left, top, right, bottom].
/// Derived from the activity content rect (which excludes display
/// cutouts) versus the full native window size.
pub fn safe_insets() -> [f32; 4] {
    let Some(app) = app() else {
        return [0.0; 4];
    };
    // Bind to the LIVE native window every call (create/resize/
    // rotation/resume all re-derive; never a stale size). A
    // content rect from before a rotation can exceed the new
    // window: clamp it inside and cap each inset at 25% of the
    // live dimension so layout can never clip off-screen.
    let rect = app.content_rect();
    let (win_w, win_h) = app
        .native_window()
        .map(|w| (w.width() as f32, w.height() as f32))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or((rect.right.max(1) as f32, rect.bottom.max(1) as f32));
    let left = (rect.left as f32).clamp(0.0, win_w * 0.25);
    let top = (rect.top as f32).clamp(0.0, win_h * 0.25);
    let right = (win_w - rect.right as f32).clamp(0.0, win_w * 0.25);
    let bottom = (win_h - rect.bottom as f32).clamp(0.0, win_h * 0.25);
    [left, top, right, bottom]
}

fn log_line(path: &Path, msg: &str) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[veloren-android] {msg}");
    }
}

/// Extract the bundled assets tarball if the extracted copy is missing or
/// from a different build. Returns the assets directory.
fn ensure_assets(app: &AndroidApp, internal: &Path, log_path: &Path) -> io::Result<PathBuf> {
    let assets_dir = internal.join("assets");
    let marker = assets_dir.join(".veloren-assets-version");

    let asset_name = CString::new("veloren-assets.tar.gz").unwrap();
    let mut asset = app
        .asset_manager()
        .open(&asset_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "veloren-assets.tar.gz not in APK"))?;
    // The marker records "<pkg-version>:<tarball-length>", but only
    // the tarball length identifies the extracted content. Keying
    // validity on the version string (android1 did) would force a
    // ~399 MB re-extract on every app update that ships the same
    // assets, so compare the length part only; this also accepts
    // markers written by android1.
    // Bump when bundled assets change without a length change
    // being guaranteed (android12: new skill_jump icon). Markers
    // from older builds lack the revision and re-extract once.
    const ASSETS_REVISION: &str = "android12-assets1";
    let expected_marker = format!(
        "{}:{}:{}",
        env!("CARGO_PKG_VERSION"),
        asset.length(),
        ASSETS_REVISION
    );
    let marker_matches = fs::read_to_string(&marker).is_ok_and(|m| {
        let m = m.trim();
        m.rsplit(':').next().is_some_and(|rev| rev == ASSETS_REVISION)
            && m.split(':')
                .nth(1)
                .is_some_and(|len| len == asset.length().to_string())
    });

    if marker_matches && assets_dir.join("common").join("canary.canary").exists() {
        log_line(log_path, "assets already extracted, skipping");
        return Ok(assets_dir);
    }

    log_line(
        log_path,
        &format!("extracting {} bytes of assets (first run, takes a while)", asset.length()),
    );
    // Extract to a temp dir, then rename into place so an interrupted
    // first run never leaves a half-extracted assets tree marked good.
    let tmp_dir = internal.join("assets.tmp");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir)?;
    let decoder = flate2::read::GzDecoder::new(&mut asset);
    let mut archive = tar::Archive::new(decoder);
    archive.unpack(&tmp_dir)?;
    fs::write(tmp_dir.join(".veloren-assets-version"), &expected_marker)?;
    let _ = fs::remove_dir_all(&assets_dir);
    fs::rename(&tmp_dir, &assets_dir)?;
    log_line(log_path, "assets extracted");
    Ok(assets_dir)
}

#[allow(unsafe_code)] // no_mangle entrypoint + env::set_var (edition 2024)
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let _ = APP.set(app.clone());

    // Immersive fullscreen + keep screen on while playing. The manifest
    // theme removes title/status bars; these flags cover the rest.
    // APP is set above, so the shared helper can be used here and
    // again on every resume (window.rs on_resumed).
    apply_immersive_fullscreen();

    let internal = app
        .internal_data_path()
        .expect("Android internal data path unavailable");
    let _ = fs::create_dir_all(&internal);
    eprintln!(
        "veloren android: available_parallelism={:?}",
        std::thread::available_parallelism().map(|n| n.get())
    );

    // Log to Download/veloren.log when writable (scoped storage may deny
    // it on some devices), otherwise internal storage. The tracing file
    // logger in app::init writes to VOXYGEN_LOGS/veloren.log.
    let download_log = PathBuf::from("/sdcard/Download/veloren.log");
    let logs_dir = if fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&download_log)
        .is_ok()
    {
        PathBuf::from("/sdcard/Download")
    } else {
        let dir = internal.join("logs");
        let _ = fs::create_dir_all(&dir);
        dir
    };
    let log_path = logs_dir.join("veloren.log");
    log_line(&log_path, &format!("android_main start, internal={}", internal.display()));

    let assets_dir = match ensure_assets(&app, &internal, &log_path) {
        Ok(dir) => dir,
        Err(e) => {
            log_line(&log_path, &format!("FATAL asset extraction failed: {e}"));
            panic!("Failed to extract Veloren assets: {e}");
        },
    };

    let userdata = internal.join("userdata");
    let screenshots = internal.join("screenshots");
    let _ = fs::create_dir_all(&userdata);
    let _ = fs::create_dir_all(&screenshots);

    // Point the unmodified desktop path logic at internal storage.
    unsafe {
        std::env::set_var("VELOREN_ASSETS", &assets_dir);
        std::env::set_var("VELOREN_USERDATA", &userdata);
        std::env::set_var("VOXYGEN_LOGS", &logs_dir);
        std::env::set_var("VOXYGEN_SCREENSHOT", &screenshots);
        std::env::set_var("HOME", &internal);
        std::env::set_var("RUST_BACKTRACE", "1");
        // Force the Vulkan backend (also forced in the renderer).
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }

    let mut builder = winit::event_loop::EventLoop::builder();
    builder.with_android_app(app);
    let event_loop = builder.build().expect("failed to build Android event loop");

    // GlobalState (window + wgpu surface) is created on first Resumed,
    // when a native window exists; see run::run_android.
    crate::run::run_android(event_loop, |active| crate::app::init(Some(active)).0)
        .expect("Veloren event loop failed");
}
