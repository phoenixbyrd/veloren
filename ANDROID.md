# Veloren Android ARM64 Port — 0.18.0-android2 (candidate; android1 section below, android2 at end)

Status: **candidate build, not phone-verified.** Host checks below prove
packaging, signing, ELF/symbol shape, and that the code compiles for
`aarch64-linux-android` (API 29) and links into a release `.so`. They do
not prove rendering, touch feel, performance, audio, or soft-keyboard
behavior on the Galaxy S24 Ultra — the phone is ground truth.

- APK: `veloren.apk`, 465,769,232 bytes (445 MiB),
  sha256 `5ea06e4520dd6c84f3efa46859aa84b0ba4b2ab7df2918cbcdd6ee2616238af1`
- Package `com.james.veloren`, versionCode 1, versionName `0.18.0-android1`,
  minSdk 29, targetSdk 34. New app; nothing to install over.
- Signing: own keystore `~/workspace/veloren-android-port/android/veloren.keystore`,
  alias `veloren`, RSA 4096, cert SHA-256
  `2F:C5:95:74:0D:B5:FA:4A:5D:1B:EE:52:D8:88:68:9C:77:AD:37:A7:9B:87:74:6F:13:72:CD:23:88:FB:22:08`.
  Passwords in `veloren-keystore.env` (mode 600) — keep both; updates must
  use the same key.
- Source: `~/workspace/veloren-android-port/veloren` (sparse shallow clone,
  commit `584be0cc7c6180f91790554c709414ba4175013d`, 2026-12-30), packaging
  in `~/workspace/veloren-android-port/android/`. Nothing published.
- Drive is disconnected — this delivery is **not mirrored**.

## First run — read before installing

- The APK carries the full game assets as `assets/veloren-assets.tar.gz`
  (398,996,352 bytes). On first launch they extract to internal storage
  (~483 MB), so total footprint is roughly 1 GB class. Extraction happens
  before the first frame and may take a while with a black screen; progress
  and errors go to the log. Do not force-close mid-extraction; if it is
  interrupted, the next launch re-extracts (marker + canary checked).
- Log: `Download/veloren.log` if writable, else internal `logs/veloren.log`.
  Send that file back after any crash/freeze.
- Singleplayer is built in (embedded server + worldgen). Multiplayer
  networking code is compiled in but unproven on phone.

## Compatibility audit (proven by real cargo attempts)

Upstream: Veloren 0.18.0, edition 2024, GPL-3.0-or-later, nightly toolchain
pinned (`nightly-2026-06-13`; hashbrown/specs use nightly features, specs
patched to git rev). Corrections to the initial read-only audit: the main
HUD is **conrod_core** (veloren fork) + iced_native; egui 0.33.3 exists only
behind the optional `egui-ui` debug feature. There is **no rodio** — audio
is kira 0.12 + cpal 0.18.2 (AAudio). winit 0.30.13, wgpu 27.0.1,
shaderc 0.10.1 (glslang/SPIRV C++ cross-compiles with NDK clang++).

Android feature set: `--no-default-features --features singleplayer`.
Dropped for Android: discord, native-dialog, plugins, simd,
hot-reloading, shaderc-from-source, egui-ui. Kept: singleplayer
(server + worldgen), networking, audio.

Compile attempts, in order:

1. `cargo ndk check` failed: `veloren-common-base` requires
   `CARGO_WORKSPACE_DIR` at compile time. Fix: set it in the build command
   (no code change). Runtime userdata uses `VELOREN_USERDATA`.
2. Failed: `android-activity` — "Either `game-activity` or
   `native-activity` must be enabled". winit 0.30 defaults do not enable
   `android-native-activity`. Fix: Android-target winit dep with that
   feature in `voxygen/Cargo.toml`.
3. After the port edits: `cargo ndk -t arm64-v8a --platform 29 check
   -p veloren-voxygen --no-default-features --features singleplayer`
   **passed** (9m16s, warnings only). gilrs, window_clipboard, kira/cpal,
   rusqlite (bundled), ring, zstd, quinn/rustls, directories all compiled
   for Android unmodified. Mumble positional audio (shared memory) is
   cfg-gated out on Android; credentialstore already falls back to a fake
   service off Linux.
4. Release build **passed** (71m43s) producing
   `libveloren_voxygen.so`, 57,431,952 bytes, stripped AArch64 ELF,
   exporting `ANativeActivity_onCreate` and `android_main`.
   Release profile via env only (desktop profile untouched):
   `CARGO_PROFILE_RELEASE_LTO=false`, `OPT_LEVEL=2` (upstream 3; sandbox
   RAM), `CODEGEN_UNITS=16`, `DEBUG=false`, `-C strip=symbols`, `-j3`.
   This is a release build, not debug.
5. `NEEDED`: `libc++_shared.so` (not a system lib — bundled in the APK
   from the NDK, 9,236,352 bytes), `libdl`, `libandroid`, `libaaudio`,
   `liblog`, `libm`, `libc`. Undefined-symbol audit against API 29 sysroot
   stubs + bundled libc++: every symbol resolves except `copy_file_range`,
   which is WEAK undefined (added to bionic in API 34; the loader tolerates
   a missing weak symbol and Rust std falls back), so API 29 load is safe
   and the S24 Ultra has it natively.
6. Desktop check: `cargo check -p veloren-voxygen --lib --no-default-features --features singleplayer` on the host **passed** (28m44s, 2 warnings: one pre-existing `specs::WorldExt` unused import, one dead-code note). Desktop branches of the touched files compile; desktop runtime behavior was not exercised.

## What was changed

Minimal, cfg-gated where platform-specific; no game logic, networking, or
worldgen rewritten. Full `git diff` and the three new files are appended
verbatim below. Summary by path:

- `voxygen/Cargo.toml` — `[lib] crate-type = ["rlib", "cdylib"]`;
  mumble-link excludes Android; Android deps: winit
  `android-native-activity`, flate2, tar. `Cargo.lock` +2 lines.
- `voxygen/src/android.rs` (new) — `android_main(AndroidApp)`: fullscreen +
  keep-screen-on flags, asset extraction (version marker, canary check,
  tmp-dir + rename), env (`VELOREN_ASSETS`, `VELOREN_USERDATA`,
  `VOXYGEN_LOGS`, `VOXYGEN_SCREENSHOT`, `HOME`, `WGPU_BACKEND=vulkan`),
  event loop built with `with_android_app`, game init deferred to first
  `Resumed`. Log dir prefers `/sdcard/Download`.
- `voxygen/src/app.rs` (new) + `main.rs` (thin) + `lib.rs` — former
  `main.rs` body moved to `app::init(Option<&ActiveEventLoop>)`; desktop
  `main()` unchanged in behavior; CLI parsing skipped on Android; Android
  log file named exactly `veloren.log`.
- `voxygen/src/run.rs` — closure refactored into `Runner`; Android
  `run_android` creates GlobalState on first `Resumed`, pauses tick/render
  and mutes audio on `Suspended`, recreates surface on resume; touch
  interception (gameplay controls vs synthetic menu mouse).
- `voxygen/src/window.rs` — `Window::new_in_active` for Android, shared
  attributes/construction; IME allowed; no cursor grab/hide/fullscreen-mode
  calls on Android (flag only); suspend/resume hooks releasing held touch
  inputs; touch-to-event conversion with density + safe-area insets.
- `voxygen/src/render/renderer/mod.rs` — wgpu `Backends::VULKAN` forced on
  Android; instance retained; `set_suspended` + `recreate_surface` for
  Android surface destruction; zero-size guards.
- `voxygen/src/touch.rs` (new) — touch state machine, one owner per
  pointer ID (see mapping table).
- `voxygen/src/hud/mod.rs` — Android-only conrod overlay drawing the touch
  controls with existing `button`/`button_press` textures, existing utility
  icons (`icon_bag`, `map_button`, `chat_arrow`, `settings`), Cyri font
  labels, 0.55 idle / 0.85 pressed alpha. Visual only; input is owned by
  the touch state machine.
- `voxygen/src/settings/{mod,graphics,interface,chat}.rs` — Android
  first-run presets: screenshots path without `UserDirs` (would panic);
  existing `into_low()` graphics preset (view distance 7, FxUpscale,
  Lambertian, cheap shadows, bloom off, 0.65 upscale); UI scale
  `RelativeToWindow([1280,720])` (vs desktop 1920x1080, so elements are
  physically larger/tappable); minimap 1.0; compact item slots; hotkey
  hints off; chat 380x110. Saved settings win after first run.
- `voxygen/src/session/mod.rs` — mumble cfg excludes Android.
- Packaging (outside the repo): `android/AndroidManifest.xml`
  (NativeActivity, `sensorLandscape`, `singleTask`, fullscreen theme,
  `adjustResize`, INTERNET / ACCESS_NETWORK_STATE / WAKE_LOCK,
  `hasCode=false`, `extractNativeLibs=false`, lib_name
  `veloren_voxygen`), launcher icons from upstream `logo.ico`,
  `android/build-apk.sh` (aapt2 + zip Stored + zipalign -p + apksigner).

## Gesture → original-event mapping

No parallel input logic: every gesture feeds the existing
`GameInput`/`Event` pipeline.

| Gesture | Original event |
|---|---|
| Left-zone floating joystick drag | `AnalogGameInput::MovementX/Y` (gamepad analog path; outer ring = full-speed run — Veloren has no sprint GameInput, analog magnitude sets speed) |
| Right-zone drag | `Event::CursorPan` (mouse-look path), simultaneous with joystick via pointer-ID ownership |
| Attack button hold | `InputUpdate(GameInput::Primary, true/false)` |
| Use / Block / Roll / Jump / Talk buttons | `InputUpdate(Secondary / Block / Roll / Jump / Interact)` |
| Top bar: Bag / Map / Chat / Menu | `InputUpdate(Inventory / Map / Chat / Escape)`; Chat also summons the Android soft keyboard |
| Touch while a menu/window is open | Synthetic mouse (CursorMoved + Left press/release) through the same conrod/iced conversion as a real mouse |

One owner per pointer ID, assigned on finger-down, never reassigned until
release/cancel; button hit-test first, then joystick zone, then look.
Release/cancel/suspend/menu-open releases every held input.

## APK verification (exact delivered file)

- `zipalign -c -v -p 4` — successful; `.so` entries page-aligned
  (`libveloren_voxygen.so` at offset 399,081,472).
- `apksigner verify --verbose --print-certs` — v3 scheme true
  (v1/v2/v4 false, expected at minSdk 29 with this signer config), one
  signer, cert SHA-256 as above.
- `aapt2 dump badging` — package/version/min/target/permissions/label/
  icons/launchable NativeActivity/`native-code: 'arm64-v8a'` as above.
- `unzip -v` — 10 entries; `resources.arsc`, both `.so`, and the assets
  tarball are Stored; no `classes.dex` (hasCode=false).
- Manifest xmltree — `screenOrientation=6` (sensorLandscape),
  `hasCode=false`, `extractNativeLibs=false`, exported, singleTask,
  configChanges, adjustResize, lib_name meta-data present.
- Native libs per ABI: only `lib/arm64-v8a/` (voxygen + libc++_shared).
  No debug markers, no package suffix.

## Deferred / not done (plainly)

- Bag/crafting/map/chat windows are **not individually remade**; they rely
  on the 720-unit UI scale preset, compact slots, and smaller chat/minimap.
  If any window is clipped or untappable on the phone, that window is the
  next fix.
- Safe-area insets apply to the touch layout; existing HUD windows do not
  each have individual inset handling.
- True immersive-sticky navigation-bar hiding may need JNI system-UI
  flags; fullscreen theme + window flags are in, phone decides.
- Soft keyboard: Chat button summons it and the window allows IME; text
  fields in menus/login are not proven to summon it on focus.
- No extraction progress UI (black screen + log during first run).
- Gamepad (gilrs) compiles; untested on phone.

## Phone-only checks (Galaxy S24 Ultra)

1. Installs and launches; first-run extraction completes; main menu
   renders (Adreno Vulkan via wgpu).
2. Singleplayer world creation + load time, FPS, thermals, memory.
3. Touch: joystick walk/run, simultaneous look, attack/use/block/roll/
   jump/interact, utility bar, menu tapping; overlay overlap with
   hotbar/skillbar/minimap/chat at phone aspect.
4. Chat soft keyboard; login/server-address typing if multiplayer tried.
5. Lock screen / app switch and back: no swapchain crash, audio resumes.
6. Audio actually plays (cpal/AAudio); failure degrades to silent, logged.
7. `Download/veloren.log` appears and is readable.

## Rebuild / test commands

```bash
# Check (Android, API 29)
cd ~/workspace/veloren-android-port/veloren
export PATH=$HOME/.cargo/bin:$PATH \
  ANDROID_NDK_ROOT=$HOME/android-sdk/ndk/28.2.13676358 \
  ANDROID_SDK_ROOT=$HOME/android-sdk CARGO_TERM_COLOR=never \
  CARGO_INCREMENTAL=false CARGO_WORKSPACE_DIR=$PWD \
  RUSTFLAGS="-C opt-level=0 -C debuginfo=0"
cargo ndk -t arm64-v8a --platform 29 check \
  -p veloren-voxygen --no-default-features --features singleplayer -j3

# Release .so (env-tuned profile; desktop profile untouched)
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2 \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_DEBUG=false \
  RUSTFLAGS="-C strip=symbols"
cargo ndk -t arm64-v8a --platform 29 build --release \
  -p veloren-voxygen --lib --no-default-features --features singleplayer -j3

# Package (REUSE_ASSETS=1 skips the ~77s asset repack)
cd ~/workspace/veloren-android-port/android
REUSE_ASSETS=1 ./build-apk.sh
# -> ~/workspace/your_files/veloren/veloren.apk

# Verify the exact APK
BT=$HOME/android-sdk/build-tools/35.0.0
APK=$HOME/workspace/your_files/veloren/veloren.apk
$BT/zipalign -c -v -p 4 "$APK"
$BT/apksigner verify --verbose --print-certs "$APK"
$BT/aapt2 dump badging "$APK"
unzip -v "$APK"
sha256sum "$APK"
```

## Install / logcat (phone over adb)

```bash
adb install -r veloren.apk
adb logcat -c
adb shell am start -n com.james.veloren/android.app.NativeActivity
adb logcat -s veloren:* AndroidRuntime:* DEBUG:* libc:* | tee veloren-logcat.txt
# Game log (also send this file back after any crash):
adb pull /sdcard/Download/veloren.log .
# If Download was not writable, the log is in internal storage instead:
adb shell run-as com.james.veloren ls -R files 2>/dev/null || true
```


## Appendix: exact diffs

### Modified files (`git diff`, grouped by path)

```diff
diff --git a/Cargo.lock b/Cargo.lock
index d399270..19589ac 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -9283,6 +9283,7 @@ dependencies = [
  "egui-winit",
  "enum-map",
  "euc",
+ "flate2",
  "gilrs",
  "glyph_brush",
  "guillotiere",
@@ -9313,6 +9314,7 @@ dependencies = [
  "slab",
  "specs",
  "strum",
+ "tar",
  "tokio",
  "tracing",
  "treeculler",
diff --git a/voxygen/Cargo.toml b/voxygen/Cargo.toml
index b9e958d..b9aa7fd 100644
--- a/voxygen/Cargo.toml
+++ b/voxygen/Cargo.toml
@@ -11,6 +11,11 @@ default-run = "veloren-voxygen"
 [lints]
 workspace = true
 
+# Android builds Voxygen as a cdylib loaded by NativeActivity
+# (android_main in src/android.rs); the desktop binary is unchanged.
+[lib]
+crate-type = ["rlib", "cdylib"]
+
 [package.metadata.nix]
 build = true
 app = true
@@ -156,10 +161,19 @@ winres = "0.1"
 [target.'cfg(target_family = "windows")'.dependencies]
 mimalloc = { workspace = true }
 
-# Mumble
-[target.'cfg(not(target_os="macos"))'.dependencies]
+# Mumble (shared-memory link; no Android equivalent)
+[target.'cfg(not(any(target_os = "macos", target_os = "android")))'.dependencies]
 mumble-link = "0.2.0"
 
+[target.'cfg(target_os = "android")'.dependencies]
+# winit's default features do not include an Android activity backend;
+# without this, android-activity fails to compile ("Either game-activity
+# or native-activity must be enabled").
+winit = { version = "0.30.12", features = ["android-native-activity"] }
+# First-run extraction of the bundled assets tarball from the APK.
+flate2 = "1.1"
+tar = "0.4"
+
 [dev-dependencies]
 criterion = { workspace = true }
 world = { package = "veloren-world", path = "../world" }
diff --git a/voxygen/src/hud/mod.rs b/voxygen/src/hud/mod.rs
index 9beddab..ff5cf63 100755
--- a/voxygen/src/hud/mod.rs
+++ b/voxygen/src/hud/mod.rs
@@ -343,6 +343,13 @@ widget_ids! {
         camera_clamp_txt,
         camera_clamp_bg,
 
+        // Android touch controls
+        touch_controls[],
+        touch_labels[],
+        touch_icons[],
+        touch_joystick_base,
+        touch_joystick_knob,
+
         // Tutorial
         quest_bg,
         q_headline_bg,
@@ -4752,6 +4759,102 @@ impl Hud {
             }
         }
 
+
+        // Android native touch controls overlay. Visual only: input is
+        // owned by window::Window::handle_touch_controls (pointer-id
+        // state machine in touch.rs), drawn here with Veloren's own
+        // button textures and font so it matches the HUD. Shown only in
+        // gameplay (cursor grabbed); menus use synthetic-mouse touch.
+        #[cfg(target_os = "android")]
+        if self.show.want_grab && self.show.ui {
+            let phys = global_state.window.window().inner_size();
+            let phys = Vec2::new(phys.width as f32, phys.height as f32);
+            if phys.x > 0.0 && phys.y > 0.0 {
+                let dp = global_state.window.scale_factor() as f32;
+                let inset = crate::android::safe_insets();
+                // Physical px -> scaled UI units (conrod origin is centre, y up).
+                let f = (scale.scaled_resolution().y / phys.y as f64) as f32;
+                let to_ui = |pos: Vec2<f32>| {
+                    (
+                        ((pos.x - phys.x / 2.0) * f) as f64,
+                        ((phys.y / 2.0 - pos.y) * f) as f64,
+                    )
+                };
+                let controls = crate::touch::TouchControls::layout(phys, dp, inset);
+                self.ids
+                    .touch_controls
+                    .resize(controls.len(), &mut ui_widgets.widget_id_generator());
+                self.ids
+                    .touch_labels
+                    .resize(controls.len(), &mut ui_widgets.widget_id_generator());
+                self.ids
+                    .touch_icons
+                    .resize(controls.len(), &mut ui_widgets.widget_id_generator());
+                for (i, control) in controls.iter().enumerate() {
+                    let pressed = global_state.window.touch.pressed.contains(&control.input);
+                    let (x, y) = to_ui(control.center);
+                    let d = (control.radius * 2.0 * f) as f64;
+                    Image::new(if pressed {
+                        self.imgs.button_press
+                    } else {
+                        self.imgs.button
+                    })
+                    .w_h(d, d)
+                    .x_y(x, y)
+                    .color(Some(Color::Rgba(1.0, 1.0, 1.0, if pressed { 0.85 } else { 0.55 })))
+                    .floating(true)
+                    .set(self.ids.touch_controls[i], ui_widgets);
+                    if control.utility {
+                        let icon = match control.input {
+                            GameInput::Inventory => self.imgs.icon_bag,
+                            GameInput::Map => self.imgs.map_button,
+                            GameInput::Chat => self.imgs.chat_arrow,
+                            _ => self.imgs.settings,
+                        };
+                        Image::new(icon)
+                            .w_h(d * 0.62, d * 0.62)
+                            .x_y(x, y)
+                            .color(Some(Color::Rgba(1.0, 1.0, 1.0, 0.9)))
+                            .floating(true)
+                            .set(self.ids.touch_icons[i], ui_widgets);
+                    } else {
+                        Text::new(control.label)
+                            .x_y(x, y)
+                            .center_justify()
+                            .font_id(self.fonts.cyri.conrod_id)
+                            .font_size(self.fonts.cyri.scale(15))
+                            .color(TEXT_COLOR)
+                            .floating(true)
+                            .set(self.ids.touch_labels[i], ui_widgets);
+                    }
+                }
+                // Floating joystick (ghost base at rest position).
+                let (origin, knob, radius) = global_state.window.touch.joystick.unwrap_or_else(|| {
+                    let origin = Vec2::new(
+                        inset[0] + 92.0 * dp,
+                        phys.y - inset[3] - 92.0 * dp,
+                    );
+                    (origin, origin, 58.0 * dp)
+                });
+                let active = global_state.window.touch.joystick.is_some();
+                let (bx, by) = to_ui(origin);
+                let bd = (radius * 2.0 * f) as f64;
+                Image::new(self.imgs.button)
+                    .w_h(bd, bd)
+                    .x_y(bx, by)
+                    .color(Some(Color::Rgba(1.0, 1.0, 1.0, if active { 0.45 } else { 0.28 })))
+                    .floating(true)
+                    .set(self.ids.touch_joystick_base, ui_widgets);
+                let (kx, ky) = to_ui(knob);
+                Image::new(self.imgs.button_press)
+                    .w_h(bd * 0.48, bd * 0.48)
+                    .x_y(kx, ky)
+                    .color(Some(Color::Rgba(1.0, 1.0, 1.0, if active { 0.75 } else { 0.4 })))
+                    .floating(true)
+                    .set(self.ids.touch_joystick_knob, ui_widgets);
+            }
+        }
+
         // if a menu is open, notify window so it can restrict GameInputs
         global_state.window.menu_open = !self.show.focus.is_empty();
 
diff --git a/voxygen/src/lib.rs b/voxygen/src/lib.rs
index eafe9f3..4553955 100644
--- a/voxygen/src/lib.rs
+++ b/voxygen/src/lib.rs
@@ -11,6 +11,9 @@
 
 #[macro_use]
 pub mod ui;
+#[cfg(target_os = "android")]
+pub mod android;
+pub mod app;
 pub mod audio;
 pub mod cli;
 pub mod cmd;
@@ -32,6 +35,7 @@ pub mod session;
 pub mod settings;
 #[cfg(feature = "singleplayer")]
 pub mod singleplayer;
+pub mod touch;
 pub mod window;
 
 #[cfg(feature = "singleplayer")]
diff --git a/voxygen/src/main.rs b/voxygen/src/main.rs
index 8f445a8..2d2157e 100644
--- a/voxygen/src/main.rs
+++ b/voxygen/src/main.rs
@@ -16,239 +16,4 @@ static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
 static GLOBAL: common_base::tracy_client::ProfiledAllocator<std::alloc::System> =
     common_base::tracy_client::ProfiledAllocator::new(std::alloc::System, 128);
 
-use i18n::{self, LocalizationHandle};
-#[cfg(feature = "singleplayer")]
-use veloren_voxygen::singleplayer::SingleplayerState;
-use veloren_voxygen::{
-    GlobalState,
-    audio::AudioFrontend,
-    cli, panic_handler,
-    profile::Profile,
-    run,
-    scene::terrain::SpriteRenderContext,
-    settings::{AudioOutput, Settings, get_fps},
-    window::Window,
-};
-
-use chrono::Utc;
-use common::clock::Clock;
-use std::{panic, path::PathBuf};
-use tracing::{info, warn};
-#[cfg(feature = "egui-ui")]
-use veloren_voxygen::ui::egui::EguiState;
-use wgpu::{Backends, Instance};
-
-fn main() {
-    // Process CLI arguments
-    use clap::Parser;
-    let args = cli::Args::parse();
-
-    if let Some(command) = args.command {
-        match command {
-            cli::Commands::ListWgpuBackends => {
-                #[cfg(target_os = "windows")]
-                let backends = &["opengl", "dx12", "vulkan"];
-                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
-                let backends = &["opengl", "vulkan"];
-                #[cfg(target_os = "macos")]
-                let backends = &["metal"];
-
-                for backend in backends {
-                    println!("{backend}");
-                }
-                return;
-            },
-            cli::Commands::ListWgpuDevices => {
-                let adapters = Instance::new(&wgpu::InstanceDescriptor::from_env_or_default())
-                    .enumerate_adapters(Backends::default());
-                for adapter in adapters {
-                    println!("{}", adapter.get_info().name);
-                }
-                return;
-            },
-        }
-    }
-
-    #[cfg(feature = "tracy")]
-    common_base::tracy_client::Client::start();
-
-    let userdata_dir = common_base::userdata_dir();
-
-    // Determine where Voxygen's logs should go
-    // Choose a path to store the logs by the following order:
-    //  - The VOXYGEN_LOGS environment variable
-    //  - The <userdata>/voxygen/logs
-    let logs_dir = std::env::var_os("VOXYGEN_LOGS")
-        .map(PathBuf::from)
-        .unwrap_or_else(|| userdata_dir.join("voxygen").join("logs"));
-
-    // Init logging and hold the guards.
-    let now = Utc::now();
-    let log_filename = format!("{}_voxygen.log", now.format("%Y-%m-%d"));
-    let _guards = common_frontend::init_stdout(Some((&logs_dir, &log_filename)));
-
-    // Re-run userdata selection so any warnings will be logged
-    common_base::userdata_dir();
-
-    info!("Using userdata dir at: {}", userdata_dir.display());
-
-    // Determine Voxygen's config directory either by env var or placed in veloren's
-    // userdata folder
-    let config_dir = std::env::var_os("VOXYGEN_CONFIG")
-        .map(PathBuf::from)
-        .and_then(|path| {
-            if path.exists() {
-                Some(path)
-            } else {
-                warn!(?path, "VOXYGEN_CONFIG points to invalid path.");
-                None
-            }
-        })
-        .unwrap_or_else(|| userdata_dir.join("voxygen"));
-    info!("Using config dir at: {}", config_dir.display());
-
-    // Load the settings
-    let mut settings = Settings::load(&config_dir);
-    settings.display_warnings();
-
-    panic_handler::set_panic_hook(log_filename, logs_dir);
-
-    // Setup tokio runtime
-    use common::consts::MIN_RECOMMENDED_TOKIO_THREADS;
-    use std::sync::{
-        Arc,
-        atomic::{AtomicUsize, Ordering},
-    };
-    use tokio::runtime::Builder;
-
-    // TODO: evaluate std::thread::available_concurrency as a num_cpus replacement
-    let cores = num_cpus::get();
-    let tokio_runtime = Arc::new(
-        Builder::new_multi_thread()
-            .enable_all()
-            .worker_threads((cores / 4).max(MIN_RECOMMENDED_TOKIO_THREADS))
-            .thread_name_fn(|| {
-                static ATOMIC_ID: AtomicUsize = AtomicUsize::new(0);
-                let id = ATOMIC_ID.fetch_add(1, Ordering::SeqCst);
-                format!("tokio-voxygen-{}", id)
-            })
-            .build()
-            .unwrap(),
-    );
-
-    // Initialise watcher for animation hot-reloading
-    #[cfg(feature = "hot-anim")]
-    {
-        anim::init();
-    }
-
-    // Initialise watcher for egui hot-reloading
-    #[cfg(feature = "hot-egui")]
-    {
-        voxygen_egui::init();
-    }
-
-    // Setup audio
-    let mut audio = match settings.audio.output {
-        AudioOutput::Off => AudioFrontend::no_audio(),
-        AudioOutput::Automatic => AudioFrontend::new(
-            settings.audio.num_sfx_channels,
-            settings.audio.num_ui_channels,
-            settings.audio.subtitles,
-            // settings.audio.combat_music_enabled,
-            false, // We're disabling combat music for now
-            settings.audio.buffer_size.samples,
-            settings.audio.sample_rate,
-        ),
-    };
-
-    audio.set_master_volume(settings.audio.master_volume.get_checked());
-    audio.set_music_volume(settings.audio.music_volume.get_checked());
-    audio.set_sfx_volume(settings.audio.sfx_volume.get_checked());
-    audio.set_instrument_volume(settings.audio.instrument_volume.get_checked());
-    audio.set_ambience_volume(settings.audio.ambience_volume.get_checked());
-    audio.set_music_spacing(settings.audio.music_spacing);
-
-    // Load the profile.
-    let profile = Profile::load(&config_dir);
-
-    let mut i18n =
-        LocalizationHandle::load(&settings.language.selected_language).unwrap_or_else(|error| {
-            let selected_language = &settings.language.selected_language;
-            warn!(
-                ?error,
-                ?selected_language,
-                "Impossible to load language: change to the default language (English) instead.",
-            );
-            i18n::REFERENCE_LANG.clone_into(&mut settings.language.selected_language);
-            LocalizationHandle::load_expect(&settings.language.selected_language)
-        });
-    i18n.set_english_fallback(settings.language.use_english_fallback);
-
-    // Create window
-    use veloren_voxygen::{error::Error, render::RenderError};
-    let (mut window, event_loop) = match Window::new(&settings, &tokio_runtime) {
-        Ok(ok) => ok,
-        // Custom panic message when a graphics backend could not be found
-        Err(Error::RenderError(RenderError::CouldNotFindAdapter)) => {
-            #[cfg(target_os = "windows")]
-            const POTENTIAL_FIX: &str =
-                " Updating the graphics drivers on this system may resolve this issue.";
-            #[cfg(target_os = "macos")]
-            const POTENTIAL_FIX: &str = "";
-            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
-            const POTENTIAL_FIX: &str =
-                " Installing or updating vulkan drivers may resolve this issue.";
-
-            panic!(
-                "Failed to select a rendering backend! No compatible backends were found. We \
-                 currently support vulkan, metal, dx12, and opengl.{} If the issue persists, \
-                 please include the operating system and GPU details in your bug report to help \
-                 us identify the cause.",
-                POTENTIAL_FIX
-            );
-        },
-        Err(error) => panic!("Failed to create window!: {:?}", error),
-    };
-
-    let clipboard = veloren_voxygen::ui::ice::Clipboard::connect(window.window());
-
-    let lazy_init = SpriteRenderContext::new(window.renderer_mut());
-
-    #[cfg(feature = "egui-ui")]
-    let egui_state = EguiState::new(&window);
-
-    #[cfg(feature = "discord")]
-    let discord = if settings.networking.enable_discord_integration {
-        veloren_voxygen::discord::Discord::start(&tokio_runtime)
-    } else {
-        veloren_voxygen::discord::Discord::Inactive
-    };
-
-    let global_state = GlobalState {
-        userdata_dir,
-        config_dir,
-        audio,
-        profile,
-        window,
-        tokio_runtime,
-        #[cfg(feature = "egui-ui")]
-        egui_state,
-        lazy_init,
-        clock: Clock::new(std::time::Duration::from_secs_f64(
-            1.0 / get_fps(settings.graphics.max_fps) as f64,
-        )),
-        settings,
-        info_message: None,
-        #[cfg(feature = "singleplayer")]
-        singleplayer: SingleplayerState::None,
-        i18n,
-        clipboard,
-        clear_shadows_next_frame: false,
-        #[cfg(feature = "discord")]
-        discord,
-        args: args.clone(),
-    };
-
-    run::run(global_state, event_loop).unwrap();
-}
+fn main() { veloren_voxygen::app::main() }
diff --git a/voxygen/src/render/renderer/mod.rs b/voxygen/src/render/renderer/mod.rs
index 0bebfa2..4617539 100644
--- a/voxygen/src/render/renderer/mod.rs
+++ b/voxygen/src/render/renderer/mod.rs
@@ -136,6 +136,10 @@ enum State {
 pub struct Renderer {
     device: wgpu::Device,
     queue: wgpu::Queue,
+    // Kept so the surface can be recreated after Android suspend/resume,
+    // when the old native window (and its VkSurfaceKHR) is destroyed.
+    instance: wgpu::Instance,
+    suspended: bool,
     surface: wgpu::Surface<'static>,
     surface_config: wgpu::SurfaceConfiguration,
 
@@ -209,6 +213,9 @@ impl Renderer {
         // Note that since we only have to enable this once globally, there is no point
         // in doing this on rerender.
         // Self::enable_seamless_cube_maps(&mut device);
+        #[cfg(target_os = "android")]
+        let backends = wgpu::Backends::VULKAN;
+        #[cfg(not(target_os = "android"))]
         let backends = std::env::var("WGPU_BACKEND")
             .ok()
             .and_then(|backend| match backend.to_lowercase().as_str() {
@@ -376,8 +383,8 @@ impl Renderer {
             usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
             desired_maximum_frame_latency: 2,
             format,
-            width: dims.width,
-            height: dims.height,
+            width: dims.width.max(1),
+            height: dims.height.max(1),
             present_mode: if surface_capabilities.present_modes.contains(&present_mode) {
                 present_mode
             } else {
@@ -611,6 +618,8 @@ impl Renderer {
         Ok(Self {
             device,
             queue,
+            instance,
+            suspended: false,
             surface,
             surface_config,
 
@@ -660,6 +669,32 @@ impl Renderer {
     /// Get the graphics backend being used.
     pub fn graphics_backend(&self) -> wgpu::Backend { self.graphics_backend }
 
+    /// Android suspend/resume: while suspended, no frames are recorded
+    /// (the native window and its swapchain are gone).
+    pub fn set_suspended(&mut self, suspended: bool) { self.suspended = suspended; }
+
+    /// Recreate the wgpu surface against the current native window
+    /// after Android resume, then reconfigure the swapchain at the
+    /// window's current size.
+    pub fn recreate_surface(&mut self, window: Arc<winit::window::Window>) {
+        let dims = window.inner_size();
+        match self.instance.create_surface(window) {
+            Ok(surface) => {
+                self.surface = surface;
+                if dims.width > 0 && dims.height > 0 {
+                    self.surface_config.width = dims.width;
+                    self.surface_config.height = dims.height;
+                    self.resolution = Vec2::new(dims.width, dims.height);
+                }
+                self.surface.configure(&self.device, &self.surface_config);
+                info!("Recreated wgpu surface after resume ({}x{})", dims.width, dims.height);
+            },
+            Err(e) => {
+                error!(?e, "Failed to recreate wgpu surface after resume");
+            },
+        }
+    }
+
     /// Check the status of the intial pipeline creation
     /// Returns `None` if complete
     /// Returns `Some((total, complete))` if in progress
@@ -762,6 +797,14 @@ impl Renderer {
 
     /// Resize internal render targets to match window render target dimensions.
     pub fn on_resize(&mut self, dims: Vec2<u32>) {
+        // While suspended (Android) the surface is invalid; the size is
+        // applied when the surface is recreated on resume.
+        if self.suspended {
+            if dims.x != 0 && dims.y != 0 {
+                self.resolution = dims;
+            }
+            return;
+        }
         // Avoid panics when creating texture with w,h of 0,0.
         if dims.x != 0 && dims.y != 0 {
             self.is_minimized = false;
@@ -1086,7 +1129,7 @@ impl Renderer {
             "Renderer::start_recording_frame"
         );
 
-        if self.is_minimized {
+        if self.is_minimized || self.suspended {
             return Ok(None);
         }
 
diff --git a/voxygen/src/run.rs b/voxygen/src/run.rs
index 8cbfb22..13d03e6 100644
--- a/voxygen/src/run.rs
+++ b/voxygen/src/run.rs
@@ -11,30 +11,212 @@ use tracing::debug;
 use winit::event_loop::ActiveEventLoop;
 
 pub fn run(
-    mut global_state: GlobalState,
+    global_state: GlobalState,
     event_loop: EventLoop,
 ) -> Result<(), winit::error::EventLoopError> {
-    // Set up the initial play state.
-    let mut states: Vec<Box<dyn PlayState>> = vec![Box::new(MainMenuState::new(&mut global_state))];
-    states.last_mut().map(|current_state| {
-        current_state.enter(&mut global_state, Direction::Forwards);
-        let current_state = current_state.name();
-        debug!(?current_state, "Started game with state");
-    });
+    let mut runner = Runner::new(global_state);
+    #[expect(deprecated)]
+    event_loop.run(move |event, event_loop| runner.handle(event, event_loop))
+}
 
+/// Android: `GlobalState` (window + wgpu surface) can only be created
+/// once a native window exists, i.e. on the first `Resumed` event.
+/// Between `Suspended` and `Resumed` the surface is invalid, so ticking
+/// and rendering pause and the surface is recreated on resume.
+#[cfg(target_os = "android")]
+pub fn run_android<F>(
+    event_loop: EventLoop,
+    init: F,
+) -> Result<(), winit::error::EventLoopError>
+where
+    F: FnOnce(&ActiveEventLoop) -> GlobalState,
+{
+    let mut runner: Option<Runner> = None;
+    let mut init = Some(init);
+    #[expect(deprecated)]
+    event_loop.run(move |event, event_loop| {
+        match &event {
+            winit::event::Event::Resumed if runner.is_none() => {
+                let global_state = init.take().expect("init called once")(event_loop);
+                runner = Some(Runner::new(global_state));
+                return;
+            },
+            winit::event::Event::Suspended => {
+                if let Some(runner) = &mut runner {
+                    runner.on_suspended();
+                }
+                return;
+            },
+            winit::event::Event::Resumed => {
+                if let Some(runner) = &mut runner {
+                    runner.on_resumed();
+                }
+                return;
+            },
+            _ => {},
+        }
+        if let Some(runner) = &mut runner {
+            runner.handle(event, event_loop);
+        }
+    })
+}
+
+struct Runner {
+    global_state: GlobalState,
+    states: Vec<Box<dyn PlayState>>,
     // Used to ignore every other `MainEventsCleared`
     // This is a workaround for a bug on macos in which mouse motion events are only
     // reported every other cycle of the event loop
     // See: https://github.com/rust-windowing/winit/issues/1418
-    let mut polled_twice = false;
+    polled_twice: bool,
+    poll_span: Option<common_base::ProfSpan>,
+    event_span: Option<common_base::ProfSpan>,
+    suspended: bool,
+}
 
-    let mut poll_span = None;
-    let mut event_span = None;
+impl Runner {
+    fn new(mut global_state: GlobalState) -> Self {
+        // Set up the initial play state.
+        let mut states: Vec<Box<dyn PlayState>> =
+            vec![Box::new(MainMenuState::new(&mut global_state))];
+        states.last_mut().map(|current_state| {
+            current_state.enter(&mut global_state, Direction::Forwards);
+            let current_state = current_state.name();
+            debug!(?current_state, "Started game with state");
+        });
+        Self {
+            global_state,
+            states,
+            polled_twice: false,
+            poll_span: None,
+            event_span: None,
+            suspended: false,
+        }
+    }
 
-    #[expect(deprecated)]
-    event_loop.run(move |event, event_loop| {
-        // Continuously run loop since we handle sleeping
-        event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
+    fn on_suspended(&mut self) {
+        self.suspended = true;
+        self.global_state.window.on_suspended();
+        self.global_state.audio.set_master_volume(0.0);
+    }
+
+    fn on_resumed(&mut self) {
+        self.suspended = false;
+        self.global_state.window.on_resumed();
+        let volume = self.global_state.settings.audio.master_volume.get_checked();
+        self.global_state.audio.set_master_volume(volume);
+    }
+
+    /// Android touch: gameplay (cursor grabbed) goes to the native touch
+    /// controls; menus/windows get a synthetic mouse so every existing
+    /// conrod/iced widget works by tap and drag. One pointer owns the
+    /// mouse at a time.
+    #[cfg(target_os = "android")]
+    fn handle_touch(&mut self, touch: winit::event::Touch) {
+        use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
+        if self.global_state.window.is_cursor_grabbed() {
+            self.global_state.window.handle_touch_controls(touch);
+            return;
+        }
+        let window = &mut self.global_state.window;
+        match touch.phase {
+            TouchPhase::Started => {
+                if window.touch_mouse_id.is_none() {
+                    window.touch_mouse_id = Some(touch.id);
+                    let pos = touch.location;
+                    self.dispatch_window_event(WindowEvent::CursorMoved {
+                        device_id: touch.device_id,
+                        position: pos,
+                    });
+                    self.dispatch_window_event(WindowEvent::MouseInput {
+                        device_id: touch.device_id,
+                        state: ElementState::Pressed,
+                        button: MouseButton::Left,
+                    });
+                }
+            },
+            TouchPhase::Moved => {
+                if self.global_state.window.touch_mouse_id == Some(touch.id) {
+                    self.dispatch_window_event(WindowEvent::CursorMoved {
+                        device_id: touch.device_id,
+                        position: touch.location,
+                    });
+                }
+            },
+            TouchPhase::Ended | TouchPhase::Cancelled => {
+                if self.global_state.window.touch_mouse_id == Some(touch.id) {
+                    self.global_state.window.touch_mouse_id = None;
+                    self.dispatch_window_event(WindowEvent::CursorMoved {
+                        device_id: touch.device_id,
+                        position: touch.location,
+                    });
+                    self.dispatch_window_event(WindowEvent::MouseInput {
+                        device_id: touch.device_id,
+                        state: ElementState::Released,
+                        button: MouseButton::Left,
+                    });
+                }
+            },
+        }
+    }
+
+    /// Feed a (possibly synthetic) window event through the same UI
+    /// conversion + window handling as a real one.
+    fn dispatch_window_event(&mut self, event: winit::event::WindowEvent) {
+        let winit_event = winit::event::Event::WindowEvent {
+            window_id: self.global_state.window.window().id(),
+            event: event.clone(),
+        };
+        let window = &mut self.global_state.window;
+        if let Some(ui_event) = ui::Event::try_from(&winit_event, window.window(), window.modifiers())
+        {
+            window.send_event(Event::Ui(ui_event));
+        }
+        if let Some(iced_event) =
+            ui::ice::window_event(&event, window.scale_factor(), window.modifiers())
+        {
+            window.send_event(Event::IcedUi(iced_event));
+        }
+        self.global_state
+            .window
+            .handle_window_event(event, &mut self.global_state.settings);
+    }
+
+    fn handle(
+        &mut self,
+        event: winit::event::Event<()>,
+        event_loop: &ActiveEventLoop,
+    ) {
+        #[cfg(target_os = "android")]
+        if !self.suspended
+            && let winit::event::Event::WindowEvent {
+                event: winit::event::WindowEvent::Touch(touch),
+                ..
+            } = &event
+        {
+            let touch = *touch;
+            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
+            self.handle_touch(touch);
+            return;
+        }
+        let Runner {
+            global_state,
+            states,
+            polled_twice,
+            poll_span,
+            event_span,
+            suspended,
+        } = self;
+        // Continuously run loop since we handle sleeping; wait while
+        // suspended so a backgrounded app does not spin.
+        event_loop.set_control_flow(if *suspended {
+            winit::event_loop::ControlFlow::Wait
+        } else {
+            winit::event_loop::ControlFlow::Poll
+        });
+        if *suspended {
+            return;
+        }
 
         #[cfg(feature = "egui-ui")]
         if let winit::event::Event::WindowEvent { event, .. } = &event {
@@ -78,17 +260,17 @@ pub fn run(
             winit::event::Event::NewEvents(_) => {
                 event_span.take();
                 prof_span!(span, "Process Events");
-                event_span = Some(span);
+                *event_span = Some(span);
             },
             winit::event::Event::AboutToWait => {
                 event_span.take();
                 poll_span.take();
-                if polled_twice {
-                    handle_main_events_cleared(&mut states, event_loop, &mut global_state);
+                if *polled_twice {
+                    handle_main_events_cleared(states, event_loop, global_state);
                 }
                 prof_span!(span, "Poll Winit");
-                poll_span = Some(span);
-                polled_twice = !polled_twice;
+                *poll_span = Some(span);
+                *polled_twice = !*polled_twice;
             },
             winit::event::Event::WindowEvent { event, .. } => {
                 span!(_guard, "Handle WindowEvent");
@@ -125,7 +307,7 @@ pub fn run(
             },
             _ => {},
         }
-    })
+    }
 }
 
 fn handle_main_events_cleared(
diff --git a/voxygen/src/session/mod.rs b/voxygen/src/session/mod.rs
index a1bf518..e358de4 100644
--- a/voxygen/src/session/mod.rs
+++ b/voxygen/src/session/mod.rs
@@ -5,7 +5,7 @@ mod target;
 use std::{cell::RefCell, collections::HashSet, rc::Rc, result::Result, time::Duration};
 
 use itertools::Itertools;
-#[cfg(not(target_os = "macos"))]
+#[cfg(not(any(target_os = "macos", target_os = "android")))]
 use mumble_link::SharedLink;
 use ordered_float::OrderedFloat;
 use specs::WorldExt;
@@ -118,7 +118,7 @@ pub struct SessionState {
     pub(crate) selected_entity: Option<(specs::Entity, std::time::Instant)>,
     pub(crate) viewpoint_entity: Option<specs::Entity>,
     interactables: interactable::Interactables,
-    #[cfg(not(target_os = "macos"))]
+    #[cfg(not(any(target_os = "macos", target_os = "android")))]
     mumble_link: SharedLink,
     hitboxes: HashMap<specs::Entity, DebugShapeId>,
     lines: PlayerDebugLines,
@@ -149,7 +149,7 @@ impl SessionState {
         client
             .borrow_mut()
             .set_lod_distance(global_state.settings.graphics.lod_distance);
-        #[cfg(not(target_os = "macos"))]
+        #[cfg(not(any(target_os = "macos", target_os = "android")))]
         let mut mumble_link = SharedLink::new("veloren", "veloren-voxygen");
         {
             let mut client = client.borrow_mut();
@@ -157,7 +157,7 @@ impl SessionState {
             client.request_lossy_terrain_compression(
                 global_state.settings.networking.lossy_terrain_compression,
             );
-            #[cfg(not(target_os = "macos"))]
+            #[cfg(not(any(target_os = "macos", target_os = "android")))]
             if let Some(uid) = client.uid() {
                 let identiy = if let Some(info) = client.player_list().get(&uid) {
                     format!("{}-{}", info.player_alias, uid)
@@ -193,7 +193,7 @@ impl SessionState {
             selected_entity: None,
             viewpoint_entity: None,
             interactables: Default::default(),
-            #[cfg(not(target_os = "macos"))]
+            #[cfg(not(any(target_os = "macos", target_os = "android")))]
             mumble_link,
             hitboxes: HashMap::new(),
             metadata,
@@ -264,7 +264,7 @@ impl SessionState {
         self.scene.maintain_debug_vectors(&client, &mut self.lines);
         let pos = client.position().unwrap_or_default();
 
-        #[cfg(not(target_os = "macos"))]
+        #[cfg(not(any(target_os = "macos", target_os = "android")))]
         {
             // Update mumble positional audio
             let ori = client
diff --git a/voxygen/src/settings/chat.rs b/voxygen/src/settings/chat.rs
index 3d5a3316..ccfcf4c 100644
--- a/voxygen/src/settings/chat.rs
+++ b/voxygen/src/settings/chat.rs
@@ -7,8 +7,15 @@ use serde::{Deserialize, Serialize};
 use std::collections::HashSet;
 
 pub const MAX_CHAT_TABS: usize = 5;
+#[cfg(not(target_os = "android"))]
 pub const DEFAULT_CHAT_BOX_WIDTH: f64 = 470.0;
+#[cfg(not(target_os = "android"))]
 pub const DEFAULT_CHAT_BOX_HEIGHT: f64 = 150.0;
+// Mobile preset: smaller chat footprint in the 720-unit-tall UI space.
+#[cfg(target_os = "android")]
+pub const DEFAULT_CHAT_BOX_WIDTH: f64 = 380.0;
+#[cfg(target_os = "android")]
+pub const DEFAULT_CHAT_BOX_HEIGHT: f64 = 110.0;
 
 #[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
 pub struct ChatFilter {
diff --git a/voxygen/src/settings/graphics.rs b/voxygen/src/settings/graphics.rs
index ad792cb..d462e5d 100644
--- a/voxygen/src/settings/graphics.rs
+++ b/voxygen/src/settings/graphics.rs
@@ -55,7 +55,7 @@ pub struct GraphicsSettings {
 
 impl Default for GraphicsSettings {
     fn default() -> Self {
-        Self {
+        let settings = Self {
             terrain_view_distance: 10,
             entity_view_distance: client::MAX_SELECTABLE_VIEW_DISTANCE,
             lod_distance: 200,
@@ -74,7 +74,10 @@ impl Default for GraphicsSettings {
             window: WindowSettings::default(),
             fullscreen: FullScreenSettings::default(),
             lod_detail: 250,
-        }
+        };
+        #[cfg(target_os = "android")]
+        let settings = settings.into_low();
+        settings
     }
 }
 
diff --git a/voxygen/src/settings/interface.rs b/voxygen/src/settings/interface.rs
index db3c7ed..a1854ce 100644
--- a/voxygen/src/settings/interface.rs
+++ b/voxygen/src/settings/interface.rs
@@ -93,7 +93,10 @@ impl Default for InterfaceSettings {
             always_show_bars: false,
             enable_poise_bar: true,
             use_health_prefixes: true,
+            #[cfg(not(target_os = "android"))]
             ui_scale: ScaleMode::RelativeToWindow([1920.0, 1080.0].into()),
+            #[cfg(target_os = "android")]
+            ui_scale: ScaleMode::RelativeToWindow([1280.0, 720.0].into()),
             map_zoom: 10.0,
             map_show_topo_map: true,
             map_show_difficulty: true,
@@ -112,7 +115,10 @@ impl Default for InterfaceSettings {
             minimap_show: true,
             minimap_face_north: true,
             minimap_zoom: 160.0,
+            #[cfg(not(target_os = "android"))]
             minimap_scale: 1.5,
+            #[cfg(target_os = "android")]
+            minimap_scale: 1.0,
             minimap_colored_player_marker: false,
             accum_experience: true,
             xp_bar_skillgroup: Some(SkillGroupKind::General),
@@ -120,8 +126,14 @@ impl Default for InterfaceSettings {
             pause_menu_overlay_opacity: 0.6,
             toggle_draggable_windows: true,
             toggle_biome_change_popups: true,
+            #[cfg(not(target_os = "android"))]
             toggle_compact_item_slots: false,
+            #[cfg(target_os = "android")]
+            toggle_compact_item_slots: true,
+            #[cfg(not(target_os = "android"))]
             toggle_hotkey_hints: true,
+            #[cfg(target_os = "android")]
+            toggle_hotkey_hints: false,
         }
     }
 }
diff --git a/voxygen/src/settings/mod.rs b/voxygen/src/settings/mod.rs
index 26ff412..639339e 100644
--- a/voxygen/src/settings/mod.rs
+++ b/voxygen/src/settings/mod.rs
@@ -1,3 +1,4 @@
+#[cfg(not(target_os = "android"))]
 use directories_next::UserDirs;
 use serde::{Deserialize, Serialize};
 use std::{
@@ -55,6 +56,7 @@ pub struct Settings {
 
 impl Default for Settings {
     fn default() -> Self {
+        #[cfg(not(target_os = "android"))]
         let user_dirs = UserDirs::new().expect("System's $HOME directory path not found!");
 
         // Chooses a path to store the screenshots by the following order:
@@ -64,7 +66,17 @@ impl Default for Settings {
         // This only selects if there isn't already an entry in the settings file
         let screenshots_path = std::env::var_os("VOXYGEN_SCREENSHOT")
             .map(PathBuf::from)
-            .or_else(|| user_dirs.picture_dir().map(|dir| dir.join("veloren")))
+            .or_else(|| {
+                #[cfg(target_os = "android")]
+                {
+                    std::env::var_os("VELOREN_USERDATA")
+                        .map(|dir| PathBuf::from(dir).join("screenshots"))
+                }
+                #[cfg(not(target_os = "android"))]
+                {
+                    user_dirs.picture_dir().map(|dir| dir.join("veloren"))
+                }
+            })
             .or_else(|| {
                 std::env::current_exe()
                     .ok()
diff --git a/voxygen/src/window.rs b/voxygen/src/window.rs
index fd70a7c..41ce3d3 100644
--- a/voxygen/src/window.rs
+++ b/voxygen/src/window.rs
@@ -3,6 +3,7 @@ use crate::{
     game_input::GameInput,
     render::Renderer,
     settings::{ControlSettings, ControllerSettings, Settings, controller::*},
+    touch::TouchControls,
     ui,
 };
 use common_base::span;
@@ -254,6 +255,13 @@ pub struct Window {
     // saved to file, so initialized here
     pub gamelayer_mod1: bool,
     pub gamelayer_mod2: bool,
+    /// Native touch controls (fed only on Android).
+    pub touch: TouchControls,
+    /// Pointer id currently emulating the mouse in menus (Android).
+    pub touch_mouse_id: Option<u64>,
+    /// True between Android Suspended and Resumed; rendering is skipped
+    /// and the wgpu surface is recreated on resume.
+    pub suspended: bool,
 }
 
 impl Window {
@@ -262,19 +270,46 @@ impl Window {
         runtime: &tokio::runtime::Runtime,
     ) -> Result<(Window, EventLoop), Error> {
         let event_loop = EventLoop::new().unwrap();
+        #[expect(deprecated)]
+        let window = Arc::new(
+            event_loop
+                .create_window(Self::window_attributes(settings))
+                .unwrap(),
+        );
+        Ok((Self::from_window(window, settings, runtime)?, event_loop))
+    }
 
+    /// Android: create the window from the active event loop on first
+    /// `Resumed`, when a native window exists.
+    pub fn new_in_active(
+        settings: &Settings,
+        runtime: &tokio::runtime::Runtime,
+        active: &winit::event_loop::ActiveEventLoop,
+    ) -> Result<Window, Error> {
+        let window = Arc::new(active.create_window(Self::window_attributes(settings)).unwrap());
+        Self::from_window(window, settings, runtime)
+    }
+
+    fn window_attributes(settings: &Settings) -> winit::window::WindowAttributes {
         let window = settings.graphics.window;
 
         #[allow(unused_mut)] //ensure no weird issues on different platforms
-        let mut attributes = winit::window::Window::default_attributes()
-            .with_title("Veloren")
-            .with_inner_size(winit::dpi::LogicalSize::new(
-                window.size[0] as f64,
-                window.size[1] as f64,
-            ))
-            .with_maximized(window.maximised);
-
-        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
+        let mut attributes = winit::window::Window::default_attributes().with_title("Veloren");
+
+        // On Android the surface is always the full landscape display;
+        // a desktop inner size / maximised flag must not shrink it.
+        #[cfg(not(target_os = "android"))]
+        {
+            attributes = attributes
+                .with_inner_size(winit::dpi::LogicalSize::new(
+                    window.size[0] as f64,
+                    window.size[1] as f64,
+                ))
+                .with_maximized(window.maximised);
+        }
+        let _ = window;
+
+        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
         {
             use winit::platform::wayland::WindowAttributesExtWayland;
             attributes = attributes.with_name("net.veloren.veloren", "veloren");
@@ -287,9 +322,14 @@ impl Window {
             attributes, false,
         );
 
-        #[expect(deprecated)]
-        let window = Arc::new(event_loop.create_window(attributes).unwrap());
+        attributes
+    }
 
+    fn from_window(
+        window: Arc<winit::window::Window>,
+        settings: &Settings,
+        runtime: &tokio::runtime::Runtime,
+    ) -> Result<Window, Error> {
         let renderer = Renderer::new(
             Arc::clone(&window),
             settings.graphics.render_mode.clone(),
@@ -335,6 +375,10 @@ impl Window {
 
         let scale_factor = window.scale_factor();
 
+        // Allow the Android soft keyboard to appear for text fields.
+        #[cfg(target_os = "android")]
+        window.set_ime_allowed(true);
+
         let mut this = Self {
             renderer,
             window,
@@ -367,11 +411,71 @@ impl Window {
             toggle_fullscreen: false,
             gamelayer_mod1: true,
             gamelayer_mod2: false,
+            touch: TouchControls::new(),
+            touch_mouse_id: None,
+            suspended: false,
         };
 
+        #[cfg(not(target_os = "android"))]
         this.set_fullscreen_mode(settings.graphics.fullscreen);
+        #[cfg(target_os = "android")]
+        {
+            this.fullscreen = FullScreenSettings {
+                enabled: true,
+                ..settings.graphics.fullscreen
+            };
+        }
 
-        Ok((this, event_loop))
+        Ok(this)
+    }
+
+    /// Android lifecycle: the native window is going away. Stop
+    /// rendering and release every held touch input so nothing stays
+    /// pressed across an app switch / screen lock.
+    pub fn on_suspended(&mut self) {
+        self.suspended = true;
+        self.focused = false;
+        let events = self.touch.release_all();
+        self.events.extend(events);
+        self.touch_mouse_id = None;
+        self.renderer.set_suspended(true);
+    }
+
+    /// Android lifecycle: a new native window exists. Recreate the wgpu
+    /// surface against it and force a resize refresh for the UI.
+    pub fn on_resumed(&mut self) {
+        self.suspended = false;
+        self.focused = true;
+        self.renderer.set_suspended(false);
+        self.renderer.recreate_surface(Arc::clone(&self.window));
+        self.resized = true;
+        self.needs_refresh_resize = true;
+    }
+
+    /// Feed one Android touch event into the native touch controls
+    /// (gameplay mode, cursor grabbed). Events land in the normal
+    /// `Event` queue: InputUpdate / AnalogGameInput / CursorPan.
+    #[cfg(target_os = "android")]
+    pub fn handle_touch_controls(&mut self, touch: winit::event::Touch) {
+        use winit::event::TouchPhase;
+        let size = self.window.inner_size();
+        let size = Vec2::new(size.width as f32, size.height as f32);
+        let pos = Vec2::new(touch.location.x as f32, touch.location.y as f32);
+        let dp = self.scale_factor as f32;
+        let inset = crate::android::safe_insets();
+        let events = match touch.phase {
+            TouchPhase::Started => self.touch.started(touch.id, pos, size, dp, inset),
+            TouchPhase::Moved => self
+                .touch
+                .moved(touch.id, pos, dp, self.pan_sensitivity as f32),
+            TouchPhase::Ended | TouchPhase::Cancelled => self.touch.ended(touch.id),
+        };
+        for event in &events {
+            if matches!(event, Event::InputUpdate(GameInput::Chat, true)) {
+                crate::android::show_soft_input();
+            }
+        }
+        self.events.extend(events);
     }
 
     pub fn renderer(&self) -> &Renderer { &self.renderer }
@@ -909,6 +1013,12 @@ impl Window {
 
     /// Moves cursor by an offset
     pub fn offset_cursor(&self, d: Vec2<f32>) {
+        #[cfg(target_os = "android")]
+        {
+            let _ = d;
+            return;
+        }
+        #[cfg(not(target_os = "android"))]
         if d != Vec2::zero()
             && let Err(err) = self
                 .window
@@ -930,7 +1040,21 @@ impl Window {
     pub fn grab_cursor(&mut self, grab: bool) {
         use winit::window::CursorGrabMode;
 
+        // Opening a menu (ungrab) must not leave touch inputs held.
+        if self.cursor_grabbed && !grab {
+            let events = self.touch.release_all();
+            self.events.extend(events);
+        }
         self.cursor_grabbed = grab;
+        // There is no cursor to grab or hide on Android; the flag alone
+        // switches touch between gameplay controls and menu mouse.
+        #[cfg(target_os = "android")]
+        {
+            let _ = CursorGrabMode::None;
+            return;
+        }
+        #[cfg(not(target_os = "android"))]
+        {
         self.window.set_cursor_visible(!grab);
         let res = if grab {
             self.window
@@ -943,12 +1067,16 @@ impl Window {
         if let Err(e) = res {
             error!(?e, ?grab, "Failed to toggle cursor grab");
         }
+        }
     }
 
     /// Reset the cursor position to the last position
     /// This is used when handling the CursorMoved event to maintain the cursor
     /// position when it is grabbed
     fn reset_cursor_position(&self) {
+        #[cfg(target_os = "android")]
+        return;
+        #[cfg(not(target_os = "android"))]
         if let Err(err) = self.window.set_cursor_position(self.cursor_position) {
             // Log this error once rather than every frame
             static SPAM_GUARD: std::sync::Once = std::sync::Once::new();
@@ -974,6 +1102,7 @@ impl Window {
     /// Select a video mode that fits the specified requirements
     /// Returns None if a matching video mode doesn't exist or if
     /// the current monitor can't be retrieved
+    #[cfg_attr(target_os = "android", allow(dead_code))]
     fn select_video_mode_rec(
         &self,
         resolution: [u16; 2],
@@ -1115,6 +1244,7 @@ impl Window {
         }
     }
 
+    #[cfg_attr(target_os = "android", allow(dead_code))]
     fn select_video_mode(
         &self,
         resolution: [u16; 2],
@@ -1168,6 +1298,16 @@ impl Window {
     }
 
     pub fn set_fullscreen_mode(&mut self, fullscreen: FullScreenSettings) {
+        #[cfg(target_os = "android")]
+        {
+            self.fullscreen = FullScreenSettings {
+                enabled: true,
+                ..fullscreen
+            };
+            return;
+        }
+        #[cfg(not(target_os = "android"))]
+        {
         let window = &self.window;
         self.fullscreen = fullscreen;
         window.set_fullscreen(fullscreen.enabled.then(|| match fullscreen.mode {
@@ -1191,6 +1331,7 @@ impl Window {
                 winit::window::Fullscreen::Borderless(None)
             },
         }));
+        }
     }
 
     pub fn needs_refresh_resize(&mut self) { self.needs_refresh_resize = true; }
```

### New file `voxygen/src/android.rs`

```rust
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
    sync::OnceLock,
};
use winit::platform::android::{
    EventLoopBuilderExtAndroid,
    activity::{AndroidApp, WindowManagerFlags},
};

static APP: OnceLock<AndroidApp> = OnceLock::new();

pub fn app() -> Option<&'static AndroidApp> { APP.get() }

pub fn show_soft_input() {
    if let Some(app) = app() {
        app.show_soft_input(true);
    }
}

pub fn hide_soft_input() {
    if let Some(app) = app() {
        app.hide_soft_input(false);
    }
}

/// Safe-area insets in physical pixels: [left, top, right, bottom].
/// Derived from the activity content rect (which excludes display
/// cutouts) versus the full native window size.
pub fn safe_insets() -> [f32; 4] {
    let Some(app) = app() else {
        return [0.0; 4];
    };
    let rect = app.content_rect();
    let (win_w, win_h) = app
        .native_window()
        .map(|w| (w.width() as f32, w.height() as f32))
        .unwrap_or((rect.right as f32, rect.bottom as f32));
    [
        (rect.left as f32).max(0.0),
        (rect.top as f32).max(0.0),
        (win_w - rect.right as f32).max(0.0),
        (win_h - rect.bottom as f32).max(0.0),
    ]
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
    let expected = format!("{}-android1", env!("CARGO_PKG_VERSION"));

    let asset_name = CString::new("veloren-assets.tar.gz").unwrap();
    let mut asset = app
        .asset_manager()
        .open(&asset_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "veloren-assets.tar.gz not in APK"))?;
    let expected_marker = format!("{expected}:{}", asset.length());

    if fs::read_to_string(&marker).is_ok_and(|m| m.trim() == expected_marker)
        && assets_dir.join("common").join("canary.canary").exists()
    {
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
    app.set_window_flags(
        WindowManagerFlags::FULLSCREEN | WindowManagerFlags::KEEP_SCREEN_ON,
        WindowManagerFlags::empty(),
    );

    let internal = app
        .internal_data_path()
        .expect("Android internal data path unavailable");
    let _ = fs::create_dir_all(&internal);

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
```

### New file `voxygen/src/app.rs`

```rust
//! Voxygen startup, shared by the desktop binary (`main.rs`) and the
//! Android cdylib entrypoint (`android.rs`). Moved verbatim from the old
//! `main.rs`; the only changes are that window/event-loop creation can be
//! deferred until Android's first `Resumed` event (when a native window
//! actually exists) and CLI parsing is skipped on Android.

use i18n::{self, LocalizationHandle};
#[cfg(feature = "singleplayer")]
use crate::singleplayer::SingleplayerState;
use crate::{
    GlobalState,
    audio::AudioFrontend,
    cli, panic_handler,
    profile::Profile,
    run,
    scene::terrain::SpriteRenderContext,
    settings::{AudioOutput, Settings, get_fps},
    window::{EventLoop, Window},
};

use chrono::Utc;
use common::clock::Clock;
use std::path::PathBuf;
use tracing::{info, warn};
#[cfg(feature = "egui-ui")]
use crate::ui::egui::EguiState;
use wgpu::{Backends, Instance};

/// Desktop entrypoint.
pub fn main() {
    let (global_state, event_loop) = init(None);
    run::run(global_state, event_loop.expect("desktop init creates an event loop")).unwrap();
}

/// Build all global state. On Android this is called from the first
/// `Resumed` event with the active event loop, so the winit window (and
/// therefore the wgpu surface) is created only once a native window
/// exists. Returns the event loop on desktop, where init creates it.
pub fn init(
    active_event_loop: Option<&winit::event_loop::ActiveEventLoop>,
) -> (GlobalState, Option<EventLoop>) {

    // Process CLI arguments (there is no argv on Android)
    #[cfg(not(target_os = "android"))]
    let args = {
        use clap::Parser;
        cli::Args::parse()
    };
    #[cfg(target_os = "android")]
    let args = cli::Args {
        server: None,
        client_type: cli::VoxygenClientType(common_net::msg::ClientType::Game),
        command: None,
    };

    if let Some(command) = args.command {
        match command {
            cli::Commands::ListWgpuBackends => {
                #[cfg(target_os = "windows")]
                let backends = &["opengl", "dx12", "vulkan"];
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                let backends = &["opengl", "vulkan"];
                #[cfg(target_os = "macos")]
                let backends = &["metal"];

                for backend in backends {
                    println!("{backend}");
                }
                std::process::exit(0);
            },
            cli::Commands::ListWgpuDevices => {
                let adapters = Instance::new(&wgpu::InstanceDescriptor::from_env_or_default())
                    .enumerate_adapters(Backends::default());
                for adapter in adapters {
                    println!("{}", adapter.get_info().name);
                }
                std::process::exit(0);
            },
        }
    }

    #[cfg(feature = "tracy")]
    common_base::tracy_client::Client::start();

    let userdata_dir = common_base::userdata_dir();

    // Determine where Voxygen's logs should go
    // Choose a path to store the logs by the following order:
    //  - The VOXYGEN_LOGS environment variable
    //  - The <userdata>/voxygen/logs
    let logs_dir = std::env::var_os("VOXYGEN_LOGS")
        .map(PathBuf::from)
        .unwrap_or_else(|| userdata_dir.join("voxygen").join("logs"));

    // Init logging and hold the guards.
    #[cfg(not(target_os = "android"))]
    let now = Utc::now();
    #[cfg(target_os = "android")]
    let log_filename = "veloren.log".to_string();
    #[cfg(not(target_os = "android"))]
    let log_filename = format!("{}_voxygen.log", now.format("%Y-%m-%d"));
    let _guards = common_frontend::init_stdout(Some((&logs_dir, &log_filename)));

    // Re-run userdata selection so any warnings will be logged
    common_base::userdata_dir();

    info!("Using userdata dir at: {}", userdata_dir.display());

    // Determine Voxygen's config directory either by env var or placed in veloren's
    // userdata folder
    let config_dir = std::env::var_os("VOXYGEN_CONFIG")
        .map(PathBuf::from)
        .and_then(|path| {
            if path.exists() {
                Some(path)
            } else {
                warn!(?path, "VOXYGEN_CONFIG points to invalid path.");
                None
            }
        })
        .unwrap_or_else(|| userdata_dir.join("voxygen"));
    info!("Using config dir at: {}", config_dir.display());

    // Load the settings
    let mut settings = Settings::load(&config_dir);
    settings.display_warnings();

    panic_handler::set_panic_hook(log_filename, logs_dir);

    // Setup tokio runtime
    use common::consts::MIN_RECOMMENDED_TOKIO_THREADS;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::runtime::Builder;

    // TODO: evaluate std::thread::available_concurrency as a num_cpus replacement
    let cores = num_cpus::get();
    let tokio_runtime = Arc::new(
        Builder::new_multi_thread()
            .enable_all()
            .worker_threads((cores / 4).max(MIN_RECOMMENDED_TOKIO_THREADS))
            .thread_name_fn(|| {
                static ATOMIC_ID: AtomicUsize = AtomicUsize::new(0);
                let id = ATOMIC_ID.fetch_add(1, Ordering::SeqCst);
                format!("tokio-voxygen-{}", id)
            })
            .build()
            .unwrap(),
    );

    // Initialise watcher for animation hot-reloading
    #[cfg(feature = "hot-anim")]
    {
        anim::init();
    }

    // Initialise watcher for egui hot-reloading
    #[cfg(feature = "hot-egui")]
    {
        voxygen_egui::init();
    }

    // Setup audio
    let mut audio = match settings.audio.output {
        AudioOutput::Off => AudioFrontend::no_audio(),
        AudioOutput::Automatic => AudioFrontend::new(
            settings.audio.num_sfx_channels,
            settings.audio.num_ui_channels,
            settings.audio.subtitles,
            // settings.audio.combat_music_enabled,
            false, // We're disabling combat music for now
            settings.audio.buffer_size.samples,
            settings.audio.sample_rate,
        ),
    };

    audio.set_master_volume(settings.audio.master_volume.get_checked());
    audio.set_music_volume(settings.audio.music_volume.get_checked());
    audio.set_sfx_volume(settings.audio.sfx_volume.get_checked());
    audio.set_instrument_volume(settings.audio.instrument_volume.get_checked());
    audio.set_ambience_volume(settings.audio.ambience_volume.get_checked());
    audio.set_music_spacing(settings.audio.music_spacing);

    // Load the profile.
    let profile = Profile::load(&config_dir);

    let mut i18n =
        LocalizationHandle::load(&settings.language.selected_language).unwrap_or_else(|error| {
            let selected_language = &settings.language.selected_language;
            warn!(
                ?error,
                ?selected_language,
                "Impossible to load language: change to the default language (English) instead.",
            );
            i18n::REFERENCE_LANG.clone_into(&mut settings.language.selected_language);
            LocalizationHandle::load_expect(&settings.language.selected_language)
        });
    i18n.set_english_fallback(settings.language.use_english_fallback);

    // Create window
    use crate::{error::Error, render::RenderError};
    let window_result = match active_event_loop {
        Some(active) => Window::new_in_active(&settings, &tokio_runtime, active)
            .map(|window| (window, None)),
        None => Window::new(&settings, &tokio_runtime).map(|(window, event_loop)| (window, Some(event_loop))),
    };
    let (mut window, event_loop) = match window_result {
        Ok(ok) => ok,
        // Custom panic message when a graphics backend could not be found
        Err(Error::RenderError(RenderError::CouldNotFindAdapter)) => {
            #[cfg(target_os = "windows")]
            const POTENTIAL_FIX: &str =
                " Updating the graphics drivers on this system may resolve this issue.";
            #[cfg(target_os = "macos")]
            const POTENTIAL_FIX: &str = "";
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            const POTENTIAL_FIX: &str =
                " Installing or updating vulkan drivers may resolve this issue.";

            panic!(
                "Failed to select a rendering backend! No compatible backends were found. We \
                 currently support vulkan, metal, dx12, and opengl.{} If the issue persists, \
                 please include the operating system and GPU details in your bug report to help \
                 us identify the cause.",
                POTENTIAL_FIX
            );
        },
        Err(error) => panic!("Failed to create window!: {:?}", error),
    };

    let clipboard = crate::ui::ice::Clipboard::connect(window.window());

    let lazy_init = SpriteRenderContext::new(window.renderer_mut());

    #[cfg(feature = "egui-ui")]
    let egui_state = EguiState::new(&window);

    #[cfg(feature = "discord")]
    let discord = if settings.networking.enable_discord_integration {
        crate::discord::Discord::start(&tokio_runtime)
    } else {
        crate::discord::Discord::Inactive
    };

    let global_state = GlobalState {
        userdata_dir,
        config_dir,
        audio,
        profile,
        window,
        tokio_runtime,
        #[cfg(feature = "egui-ui")]
        egui_state,
        lazy_init,
        clock: Clock::new(std::time::Duration::from_secs_f64(
            1.0 / get_fps(settings.graphics.max_fps) as f64,
        )),
        settings,
        info_message: None,
        #[cfg(feature = "singleplayer")]
        singleplayer: SingleplayerState::None,
        i18n,
        clipboard,
        clear_shadows_next_frame: false,
        #[cfg(feature = "discord")]
        discord,
        args: args.clone(),
    };

    (global_state, event_loop)
}
```

### New file `voxygen/src/touch.rs`

```rust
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
    pub input: GameInput,
    pub label: &'static str,
    pub center: Vec2<f32>,
    pub radius: f32,
    pub utility: bool,
}

#[derive(Default)]
pub struct TouchControls {
    pointers: HashMap<u64, Pointer>,
    /// Last joystick origin/knob for rendering (physical px).
    pub joystick: Option<(Vec2<f32>, Vec2<f32>, f32)>,
    pub pressed: Vec<GameInput>,
}

impl TouchControls {
    pub fn new() -> Self { Self::default() }

    /// Layout for a physical surface size. `dp` is the density scale factor
    /// (winit scale_factor on Android), `inset` is the safe-area inset in
    /// physical px (left, top, right, bottom).
    pub fn layout(size: Vec2<f32>, dp: f32, inset: [f32; 4]) -> Vec<TouchControl> {
        let dp = dp.max(1.0);
        let (w, h) = (size.x, size.y);
        let right = w - inset[2];
        let bottom = h - inset[3];
        let top = inset[1];
        let mut controls = Vec::new();
        // Top utility bar (right-aligned, below the cutout inset).
        let util_r = 26.0 * dp;
        let util_y = top + util_r + 6.0 * dp;
        for (i, (input, label)) in [
            (GameInput::Escape, "Menu"),
            (GameInput::Chat, "Chat"),
            (GameInput::Map, "Map"),
            (GameInput::Inventory, "Bag"),
        ]
        .into_iter()
        .enumerate()
        {
            controls.push(TouchControl {
                input,
                label,
                center: Vec2::new(
                    right - util_r - 8.0 * dp - i as f32 * (util_r * 2.0 + 10.0 * dp),
                    util_y,
                ),
                radius: util_r,
                utility: true,
            });
        }
        // Bottom-right action cluster.
        let big = 40.0 * dp;
        let small = 31.0 * dp;
        let primary = Vec2::new(right - big - 18.0 * dp, bottom - big - 18.0 * dp);
        let cluster: [(GameInput, &str, Vec2<f32>, f32); 6] = [
            (GameInput::Primary, "Attack", primary, big),
            (
                GameInput::Jump,
                "Jump",
                primary + Vec2::new(-(big + small + 14.0 * dp), 6.0 * dp),
                small,
            ),
            (
                GameInput::Roll,
                "Roll",
                primary + Vec2::new(-(big + small + 20.0 * dp), -(big + small + 16.0 * dp)),
                small,
            ),
            (
                GameInput::Secondary,
                "Use",
                primary + Vec2::new(-8.0 * dp, -(big + small + 18.0 * dp)),
                small,
            ),
            (
                GameInput::Block,
                "Block",
                primary + Vec2::new(-(big + small * 2.0 + 30.0 * dp), -(big + 2.0 * dp)),
                small,
            ),
            (
                GameInput::Interact,
                "Talk",
                primary + Vec2::new(-(big + small + 26.0 * dp), -(big + small * 2.0 + 30.0 * dp)),
                small,
            ),
        ];
        for (input, label, center, radius) in cluster {
            controls.push(TouchControl {
                input,
                label,
                center,
                radius,
                utility: false,
            });
        }
        controls
    }

    fn joystick_radius(dp: f32) -> f32 { 58.0 * dp.max(1.0) }

    /// Finger down. Returns events to enqueue.
    pub fn started(
        &mut self,
        id: u64,
        pos: Vec2<f32>,
        size: Vec2<f32>,
        dp: f32,
        inset: [f32; 4],
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if self.pointers.contains_key(&id) {
            return events;
        }
        // Buttons first (utility, then action cluster).
        for control in Self::layout(size, dp, inset) {
            if (pos - control.center).magnitude() <= control.radius * 1.15 {
                self.pointers.insert(id, Pointer {
                    role: TouchRole::Button(control.input),
                    origin: pos,
                    current: pos,
                });
                if !self.pressed.contains(&control.input) {
                    self.pressed.push(control.input);
                    events.push(Event::InputUpdate(control.input, true));
                }
                return events;
            }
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
            },
            TouchRole::Look => {
                if delta.magnitude_squared() > 0.0 {
                    events.push(Event::CursorPan(
                        delta * (pan_sensitivity / 100.0) * 1.6,
                    ));
                }
            },
            TouchRole::Button(_) => {},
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
                },
                TouchRole::Button(input) => {
                    // Only release if no other finger still holds it.
                    let still_held = self
                        .pointers
                        .values()
                        .any(|p| p.role == TouchRole::Button(input));
                    if !still_held {
                        self.pressed.retain(|i| *i != input);
                        events.push(Event::InputUpdate(input, false));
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
        events
    }

    pub fn is_active(&self) -> bool { !self.pointers.is_empty() }
}
```

---

# android2 (2026-12-31) — surface alpha-mode crash fix, candidate

Status: **candidate, not phone-verified.** Answers one diagnostic
question: does selecting the wgpu surface alpha mode from the surface's
actual capabilities get past `Surface::configure` on the Adreno 750 to
the menu?

## Phone crash (android1 log, `Download/veloren.log`)

Assets extracted, audio 48000 Hz, Vulkan Adreno 750 selected, surface
format `Rgba8UnormSrgb`, then panic at
`voxygen/src/render/renderer/mod.rs:359`:

```
In Surface::configure
  Requested alpha mode Opaque is not in the list of supported alpha modes: [Inherit]
```

Cause: `alpha_mode: wgpu::CompositeAlphaMode::Opaque` was hardcoded
(upstream desktop assumption). Present mode was already
capabilities-checked; alpha mode was not. Android Vulkan surfaces may
only offer `Inherit`.

## Fix (3 files)

- `voxygen/src/render/renderer/mod.rs`
  - New helpers `select_alpha_mode` (prefer `Opaque`, else `Inherit`,
    else first supported — desktop behaviour unchanged where `Opaque`
    is offered), `select_present_mode` (requested if offered, else
    `Fifo`, else first representable), `surface_usage`
    (`RENDER_ATTACHMENT` intersected with caps usages).
  - Initial `SurfaceConfiguration` now selects alpha/present/usage
    from `surface.get_capabilities(&adapter)` (format already was
    `formats[0]`); the chosen values + supported lists are logged as
    `Surface config: ...` for the next phone log.
  - `Renderer` keeps the `wgpu::Adapter`; `recreate_surface`
    (Android resume) re-queries the new surface's capabilities and
    re-selects alpha/present/usage before configuring. Format is kept
    (pipelines are built against it; it does not change across resume
    on the same display) with a warning logged if unlisted.
  - Remaining `Surface::configure` sites (`on_resize`, swapchain
    suboptimal/Lost/Outdated recovery) reuse that caps-validated
    `surface_config`, so no site can request an unsupported mode.
  - Unit tests for the helpers (`surface_caps_tests`, incl. the exact
    `[Inherit]` phone case) added in-tree. A host `cargo test` run was
    started but stopped — it rebuilds the workspace in debug; the same
    assertions were run standalone (edition 2024) and passed, and the
    Android release build compiles the real code.
- `voxygen/src/android.rs` — asset-extraction marker validity now
  compares only the tarball-length part of the marker
  (`<version>:<length>`) plus the canary file, instead of the whole
  version-keyed string. android1's marker
  (`0.18.0-android1:398996352`) is therefore accepted by android2
  (identical 398,996,352-byte tarball, reused), so installing over
  android1 does **not** force a ~399 MB re-extract. A future build
  with a different-length tarball still re-extracts.
- `android/AndroidManifest.xml` — versionCode 1 → 2, versionName
  `0.18.0-android1` → `0.18.0-android2`. Same package, same keystore:
  installs over android1 keeping data and extracted assets. Rollback:
  `veloren-android1.apk` beside the delivery (note: Android will not
  install it over android2 without uninstalling first, which wipes
  data/assets).

## Build + verification (exact delivered APK)

Same commands as android1 (cargo ndk arm64-v8a platform 29,
`--no-default-features --features singleplayer`, LTO off / opt-level 2 /
codegen-units 16 / strip, `REUSE_ASSETS=1 ./build-apk.sh`). Incremental
release build finished in 5m18s, 2 pre-existing warnings.

- APK: `veloren.apk`, 465,720,080 bytes (445 MiB),
  sha256 `fb8a5556a22b7ca420634666fbc76678da02821ce6c37cd8e140f4dbfc3ea689`
- `zipalign -c -v -p 4` successful, stored `.so` page-aligned;
  `apksigner verify` v3 true, 1 signer, cert SHA-256
  `2fc595740db5fa4a5d1bee52d888689c77ad37a79b87746f1372cd2388fb2208`
  (same key as android1); `aapt2 dump badging` versionCode 2 /
  `0.18.0-android2` / minSdk 29 / `native-code: 'arm64-v8a'`;
  manifest xmltree sensorLandscape, hasCode=false,
  extractNativeLibs=false; `resources.arsc`, both `.so`, and the
  assets tarball Stored; 10 entries, no dex, no debug markers.
- `.so` (57,385,472 bytes) exports `android_main` +
  `ANativeActivity_onCreate`; NEEDED `libc++_shared.so` (bundled),
  libdl/libandroid/libaaudio/liblog/libm/libc. Undefined-symbol audit
  vs API 29 sysroot + bundled libc++: all resolve except WEAK
  `copy_file_range` (bionic API 34+, loader-tolerated; present on the
  S24 Ultra) — unchanged from android1.

## Phone must prove next

Install over android1 (no re-extract — log should say
`assets already extracted, skipping`), launch past surface configure
(log line `Surface config: ... alpha_mode=Inherit ...`) to the menu,
Adreno Vulkan rendering, singleplayer load/FPS, touch controls, chat
keyboard, lock/app-switch resume, audio. Log: `Download/veloren.log`.

# android3 (2026-12-31) — text entry, touch overlay, freefly vertical

Candidate, not phone-proven. Installs over android2 (same signing key,
versionCode 3), keeping data and extracted assets (no re-extract).
android2 rollback kept as `veloren-android2.apk` beside it (Android
will not install it over android3 without an uninstall/data wipe).
Drive not mirrored; nothing published.

## Text entry — cause and fix

Phone evidence: character creation rendered fully (surface fix proven)
but the name field accepted no text; Create stayed dimmed (empty name).

Traced path: menu touch -> synthetic mouse -> iced `TextInput` focus
(character name, username/password, server, world name/seed) or conrod
`TextEdit` focus (chat, crafting/social/trade search, settings chat)
-> soft keyboard -> key/IME events -> text insertion. Two breaks:

1. Nothing summoned the keyboard on focus. `set_ime_allowed(true)`
   ran once at window creation (winit 0.30.13 Android maps it straight
   to `show_soft_input`), before any field was focused, and the only
   other show call was the Chat touch button. Fix: real focus state
   is published centrally — iced renderer flags a focused
   `text_input::State` during draw, HUD publishes `Hud::typing()`
   (conrod keyboard capture) — into `android::set_text_focus`; a
   per-tick `sync_soft_input()` shows the keyboard (explicit,
   flags=0) when a field gains focus and hides it on unfocus/submit/
   play-state transition. Tapping a field again re-opens it after a
   Back-dismiss (Android Back = `BrowserBack`, now consumed to note
   the dismissal). Log lines: `text field focus changed`,
   `showing/hiding soft keyboard` (no typed content logged).
2. `WindowEvent::Ime` was dropped by both event converters. Fix:
   conrod converter maps `Ime::Commit` to `Input::Text` (newline ->
   Return); iced converter expands commits to per-char
   `CharacterReceived` / Enter. Key-event text, Backspace, Enter,
   Space already mapped correctly. Log: `IME commit received chars=N`.

Keyboard opens only for a focused field; server field is locked by
default and username focus only occurs on the credentials prompt, so
no keyboard is expected at the main menu. System Android keyboard;
no custom in-game keyboard.

## Spectate defects (same candidate)

1. **Touch overlay shrunk, zero overlap.** Was: Attack 80dp, others
   62dp, centre spacing smaller than diameters (Talk/Roll and
   Block/Jump overlapped), joystick radius 58dp square slab. Now:
   utility 48dp, Attack 60dp, others 52dp in a 3x2 grid
   (Talk/Roll/Use over Block/Jump/Attack) with 8dp gaps, joystick
   radius 44dp, hit-test 1.05x bounds. Measured programmatically at
   3120x1440, dp 3.0/3.5/4.0, insets [0,0,0,0] and [120,0,0,0]:
   every pair of controls (incl. Tutorial target, joystick ghost,
   minimap rect) non-overlapping, nothing offscreen. At dp 3.5:
   utility x[28,784] y[21,189]; Attack x[2854,3064] y[1174,1384];
   Jump x[2644,2826], Block/Talk x[2434,2616], top row y[964,1146];
   joystick ghost x[70,378] y[1062,1370]; minimap x[2724,3072]
   y[48,428]. Same conrod button textures/icons/Cyri labels.
2. **Utility bar moved top-left** (Menu/Chat/Map/Bag), clear of the
   minimap/compass top-right; minimap margins clamped to >=12 UI
   units on Android so frame/header are not clipped at the edge,
   even with persisted android2 settings.
3. **Tutorial prompt:** Android text is "Tap the Tutorial button!"
   (no keyboard/cursor instruction); button moved to a fixed target
   (centre 20% width, 45% height) with a matching touch target that
   opens the intro panel; intro Close is tappable via synthetic
   mouse (HUD publishes want_grab so touch routing is current).
   Desktop prompt/position unchanged.
4. **Dark bottom while spectating: location, not a port defect.**
   FOV/aspect untouched by the port (default FOV 70; screenshots at
   correct 2.167 aspect, character creation and sky/trees/town
   correctly lit); the dark area is shadowed terrain/structure the
   spectate camera spawned low in/under, plus the translucent chat
   box bottom-left. No camera change made.
5. **Freefly vertical + boost:** spectate is `CameraMode::Freefly`;
   vertical reads `key_state.swim_up/swim_down`, which touch never
   emitted. Jump button now also emits SwimUp (mirrors desktop
   Space = Jump+SwimUp exactly; swimming up unchanged). Roll also
   emits SwimDown (Shift group; representative binding is Roll) —
   in normal play SwimDown only sets `move_z`, read solely by
   swim/climb/fly states, so rolling on land is unaffected and
   rolling in water dives. Held state; release clears both.
   Joystick outer ring (>=0.92 magnitude) holds
   SpectateSpeedBoost (desktop Ctrl, freefly speed x5); in normal
   play nothing reads it except the auto-zoom-lock check.

## Build + verification (exact delivered APK)

Same commands as android2. Incremental release build 5m27s,
2 pre-existing warnings.

- APK: `veloren.apk`, 465,736,464 bytes (445 MiB),
  sha256 `5dc7ea5378b2ed25dfc50aaaa40c973b2757dde2a42371677b4798d14fae0a5b`,
  versionCode 3, `0.18.0-android3`, `com.james.veloren`.
- `zipalign -c -v -p 4` successful; `apksigner verify` v3 true,
  1 signer, cert SHA-256
  `2fc595740db5fa4a5d1bee52d888689c77ad37a79b87746f1372cd2388fb2208`
  (same key as android1/2, installs over android2);
  `aapt2 dump badging` minSdk 29, targetSdk 34, arm64-v8a;
  `resources.arsc`, both `.so`, assets tarball Stored; 10 entries,
  no dex, release (not debug).
- `.so` (57,397,936 bytes) exports `android_main` +
  `ANativeActivity_onCreate`; undefined symbols unchanged class
  (413; only WEAK `copy_file_range` beyond API 29, loader-tolerated).

## Phone must prove next

Tap name field -> keyboard opens; type/backspace/enter land in the
field; Create enables; chat button opens keyboard, closes on
unfocus/submit; re-tap re-opens after Back-dismiss. Overlay size/no
overlap, utility top-left vs minimap, Tutorial tap opens panel and
Close tappable, spectate Jump rises / Roll sinks / joystick outer
ring boosts. Log lines in `Download/veloren.log`: focus transitions,
show/hide keyboard, IME commit char counts.

## android4 (2026-12-31) — Respawn-only death, full control mapping + action bar, map pinch, inventory rework

Candidate: `veloren.apk` versionCode 4, `0.18.0-android4`, 465,752,848 bytes,
sha256 `03b1388d33f58e07f04296dc10b3cc4dc8ca571eb8b3a872e5352f07d84fe742`.
Installs over android3 (same keystore/cert `2fc59574…2208`), data + extracted
assets kept. Rollbacks: android1/2/3 beside it. Nothing published; Drive not
mirrored. Minimap-tap was cancelled by James and is NOT included.

### Death: Respawn only
Jump didn't respawn because the touch Jump button emits Jump+SwimUp only;
Respawn is a separate GameInput that merely shares the Space key on desktop
(keyboard dispatch fans Space out to Jump/WallJump/SwimUp/Respawn/GiveUp,
touch emits named inputs directly). android4: large centred Respawn button
(168x56dp at 84% height; at 3120x1440 dp3.5 bounds x[1266,1854] y[1112,1308],
zero overlap measured dp 3.0/3.5/4.0) shown only while dead, emitting real
`GameInput::Respawn` press+release. Death text on Android: "Tap Respawn to
respawn at the last campfire you visited." Single dead-state gate in
run.rs touch routing: while dead every touch goes to touch controls whose
dead mode accepts Respawn only — utility/action/joystick/look/tutorial/bar
inert and not drawn; HUD closes all windows (bag/map/chat/settings/etc),
releases held inputs and closes the action bar on the death transition.
GiveUp is NOT surfaced anywhere: it only acts while downed
(session `is_downed` gate, hold-to-give-up), and James's rule is
Respawn-only on death.

### Why Use drew the sword
Use = Secondary (right-mouse ability input). From idle/sheathed, any queued
ability input triggers `handle_wield` (common/states/utils.rs) which draws
the weapon first. Talk was Interact (E: talk/activate/deactivate) mislabelled.
Now: Interact (renamed), Wield = ToggleWield (R, draw/sheath both ways),
Trade = Trade (T) are cluster buttons. In-world prompts on Android name the
button ("Interact Talk", "Trade Trade") instead of the key
(overhead.rs/overitem.rs via touch::button_label); other prompts (tutorial
hints, group invite, bag swap hint) still show desktop keys.

### Layout (lean + Zeetures-style action bar, James's choice)
Visible closed: 16 controls + hotbar — utility Menu/Chat/Map/Bag/Bar
(48dp, top-left), 3x3 cluster bottom-right (Interact/Trade/Wield,
Block/Roll/Use, Glide/Jump/Attack; Attack 60dp, others 52dp), Sneak above
joystick ghost, floating joystick. Semi-transparent (0.45 alpha).
Coverage at 3120x1440: 9.5% (dp3.0) / 12.9% (dp3.5) / 16.8% (dp4.0).
Bar open: +42 buttons in a 12-column strip along the top under the utility
row (60x36dp at dp3.0, sized down to fit left of minimap/above cluster at
higher density; 52x20dp at dp4.0), coverage 27.6/37.6/49.1%. Zero overlap
open and closed at dp 3.0/3.5/4.0 (measured, incl. minimap, joystick ghost,
hotbar targets). Bar behaviour: Bar button toggles; tapping a bar item
closes it except FreeLook/Zoom/MapZoom/Prev/NextSlot (hold/repeat in
place); closing releases held bar inputs; closed on death. Hotbar slots
1-10 are invisible tap targets over the drawn slots (43-unit pitch).
Camera: right-drag look, two-finger pinch = Event::Zoom (wheel pipeline).
Held semantics match desktop: Primary/Secondary/Block/FreeLook hold;
Sneak/Glide are desktop toggles (toggle_sneak/toggle_glide on press).

### Full GameInput mapping table
| Input | Desktop | Touch route |
|---|---|---|
| Primary | Left mouse | Attack button (hold) |
| Secondary | Right mouse | Use button (hold) |
| Block | Alt | Block button (hold) |
| Roll | Middle mouse | Roll button (+SwimDown/CancelClimb, Shift group) |
| MoveForward/Back/Left/Right | W/S/A/D | Floating joystick (analog) |
| SwimUp | Space | Jump button alias |
| SwimDown | Shift | Roll button alias |
| Jump | Space | Jump button |
| WallJump | Space | Jump button alias |
| CancelClimb | Shift | Roll button alias |
| Interact | E | Interact button |
| Trade | T | Trade button |
| Glide | Ctrl | Glide button (toggle, as desktop) |
| ToggleLantern | G | Bar: Lantern |
| SwapLoadout | Tab | Bar: Swap |
| ToggleWield | R | Wield button |
| Sneak | Shift | Sneak button (toggle, as desktop) |
| Sit | K | Bar: Sit |
| Crawl | ArrowDown | Bar: Crawl |
| Dance | J | Bar: Dance |
| Greet | H | Bar: Greet |
| Mount | F | Bar: Mount |
| StayFollow | V | Bar: Stay |
| ToggleWalk | B | Bar: Walk |
| AutoWalk | . | Bar: AutoWalk |
| FreeLook | L | Bar: FreeLook (hold + drag look) |
| GiveUp | Space | Not a button: downed-only, Respawn-only death rule |
| Respawn | Space | Respawn button (death screen only) |
| Inventory | I | Bag utility |
| Map | M | Map utility |
| Settings | F10 | Bar: Settings |
| Crafting | C | Bar: Craft |
| Diary | P | Bar: Diary |
| Chat | Enter | Chat utility |
| Social | O | Bar: Social |
| Escape | Esc | Menu utility |
| Controls | F1 | Bar: Controls |
| Select | X | Bar: Select |
| AcceptGroupInvite | Y | Bar: Accept |
| DeclineGroupInvite | N | Bar: Decline |
| PreviousSlot | unbound | Bar: PrevSlot |
| NextSlot | unbound | Bar: NextSlot |
| CurrentSlot | unbound | Bar: UseSlot |
| Slot1..Slot10 | 1..9,Q | Tap drawn hotbar slot |
| ZoomIn/ZoomOut | ) / ( | Bar Zoom+/Zoom- and two-finger pinch |
| ToggleCursor | , | Bar: Cursor |
| ZoomLock | unbound | Skipped: unbound on desktop, no touch need |
| MapZoomIn/Out | + / - | Bar Map+/Map- and map pinch |
| MapSetMarker | Middle mouse | Long-press on full map (middle click) |
| Fullscreen | F11 | Not a button: meaningless on Android |
| Screenshot | F4 | Bar: Shot |
| Command | / | Bar: Cmd |
| Fly | H | Bar: Fly (toggle; flight itself gated by game state/permissions) |
| ToggleInterface | F2 | Bar: UI |
| ToggleDebug | F3 | Bar: Debug |
| ToggleChat | F5 | Bar: ChatUI |
| ToggleIngameUi | F6 | Bar: IngameUI |
| CameraClamp | ' | Bar: CamClamp |
| CycleCamera | 0 | Bar: Camera |
| SpectateSpeedBoost | Ctrl | Joystick outer ring (android3) |
| SpectateViewpoint | Middle mouse | Bar: Spectate |
| MuteMaster | VolumeMute | Bar: Mute |
| MuteInactiveMaster | unbound | Bar: MuteIdle |
| MuteMusic | F8 | Bar: Music |
| MuteSfx | unbound | Bar: Sfx |
| MuteAmbience | unbound | Bar: Ambience |

### Map pinch
Full map open: one finger = synthetic mouse (existing drag-pan/buttons),
second finger cancels the mouse press and the pair pinch-zooms the same
`settings.interface.map_zoom` the wheel drives, same clamp (max 16, min
760/world/2), anchored at pinch midpoint via the wheel's drag formula
(WinEvent::MapPinchZoom). Remaining finger does not resume pan. Long-press
(450ms, still) = middle click = set location marker. Note: map frame is
886 UI units tall in the 720-unit UI, so top/bottom clip on phone —
pre-existing, not changed in android4.

### Inventory rework (Android cfg only, desktop unchanged)
Panel 424->560 UI units wide, margins clamped to 10 so 700-tall panel fits
720 UI (was clipping title/close). Slots: compact 40u/9col -> 80u/6col,
spacing 6.4, grid 376->512u. Slot size 80px (~23dp @3.5) -> 160px
(~46dp @3.5, 53dp @3.0, 40dp @4.0); 6 visible rows, scrolls beyond 36.
Close X 24x25 -> 44x44u, tabs 30 -> 44u, top buttons 30x17 -> 44x28u,
scrollbar thickness 6 -> 14, space text 14 -> 18, amount font 12 -> 16,
item tooltip title/desc 20/12 -> 24/16. Panel px at 3120x1440:
x[1980,3100] y[20,1420]; no overlap with Respawn (x<=1854), and windows
close on death regardless. Gestures: tap = select (left click, tooltip at
tap point), long-press 450ms = right-click use/consume/equip (only while
bag open), drag = drag item between slots (existing synthetic-mouse drag;
scroll via scrollbar). Tutorial hint on Android: "You can consume or use
an item by long-pressing it."

### Files changed (android4)
touch.rs (layout/bar/hotbar targets/pinch/button_label/dead gate),
run.rs (dead gate, map pinch + long-press marker, bag long-press),
window.rs (MapPinchZoom event, touch_dead/map/bag published state),
hud/mod.rs (publish state, close windows + bar on death, Respawn-only
overlay, pinch zoom handler, overlay drawing), hud/bag.rs + slot_grid.rs
(Android geometry/fonts), hud/skillbar.rs (death text), hud/tutorial.rs
(UseItem wording), hud/overhead.rs + overitem.rs (prompt button names),
AndroidManifest.xml (code 4).

### Verification (exact APK)
Release build 5m23s, 2 pre-existing warnings. zipalign -c -v -p 4 OK;
apksigner v3 true, same cert 2fc59574…2208; aapt2 code 4 /
0.18.0-android4 / minSdk 29 / targetSdk 34 / arm64-v8a; resources.arsc,
both .so, assets tarball Stored; 10 entries, no dex, release not debug.
.so 57,418,864 bytes exports android_main + ANativeActivity_onCreate;
413 undefined symbols, only weak copy_file_range beyond API 29 (unchanged).
Layout bounds measured programmatically at 3120x1440 dp 3.0/3.5/4.0.

### Phone checks
Die -> only Respawn works (try utility/cluster/joystick/bar) -> tap
Respawn -> back at campfire, controls restored. Wield draws/sheaths;
Interact talks; Trade opens trade at NPC; Use/Attack/Block/Roll/Jump/
Glide/Sneak; Bar opens/closes, items work, window items close bar;
hotbar slot tap uses item; pinch zoom camera; map pinch zoom + drag pan
+ long-press marker; inventory readable, tap select, long-press use,
drag item, close X.

## android5 (2026-12-31) — chat modal/window, minimap, context menu, layout, UI sweep, optimizations, auth TLS

### Chat capture defect (cause) + chat window
Cause: Chat toggled conrod TextEdit focus; HUD swallows GameInputs while
typing, so cluster taps emitted inputs that were discarded. want_grab never
changed, keyboard could hide while capture remained. Fix: typing is an
explicit modal — only utility row drawn (Chat highlighted), hint text,
cluster/joystick hidden; Chat/Menu tap, Send, close-X, or Back ends typing,
hides keyboard, restores cluster. Routing transitions logged
(`touch routing mode`, `chat/text typing state changed`). Other stuck
captures fixed: ToggleCursor/Focused/Moved no longer force-ungrab on Android.
Chat opens a real window (hud/chat.rs Android cfg): centred, width
min(66% UI, 1020u)=2040px at 3120x1440, 260u history (font 19), 44u tabs,
80u input row (font 20), Send 140x80u, close 80x80u. adjustResize shrinks
surface; window anchored from bottom of resized surface so field stays
above keyboard (UI units shrink physically). Unfocused feed moved top-left
under utility row, clear of joystick.

### Minimap black flash — cause NOT proven
Border-color bug fixed (ClampToBorder sampler now TransparentBlack instead
of driver-default, possibly opaque black). Recomposite diagnostics logged
(trigger, ceiling, black/transparent px) and recomposite capped ~12Hz
on-change. Phone log must show whether flash correlates with recomposites;
not claimed fixed.

### Inventory context menu
220u wide, 88u rows (~50dp @3.5), font 22, clamped on-screen, tap outside
cancels. Only variant in code (Use/Drop/Cancel).

### Layout redesign (less crowded)
Utility 44dp row top-left; arc cluster bottom-right (Attack 56dp corner,
7x48dp fanned, footprint 140x140dp vs ~196x196); Sneak above / Glide right
of 76dp joystick ghost. Coverage 10.5% @dp3.5 vs android4 12.9% (excl.
hotbar/minimap). Zero overlap measured 3120x1440 incl. minimap/hotbar/ghost.
Centre clear.

### UI sizing sweep (Android cfg only)
Close-X 44u everywhere (was 24x25). Map/diary/settings frames scaled 0.797
to fit 720 UI (886->706; map close 44, layer checkboxes 36). Crafting/social
position clamped, trade margin 295->120, intro scaled 0.82. Settings:
checkboxes 36, sliders 40, fonts 14->17/12->16/10->16, scrollbars 14.
Tooltips desc 16/title 18. Group 140x44 font 16, prompt 48, tutorial bell
44, minimap buttons 40, quest responses 52, social rows 44, crafting craft
48/search 40, skillbar icons 48, diary checkbox 36, buff/overhead 10->14,
char-select edit/delete 44, menu buttons ratio 2.6.
Deferred: drawn hotbar slots, crafting recipe pitch, trade/bag gear slots,
iced slider cursor, world-gen panel scroll, diary inner offsets, chat tab
long-press settings.

### Optimizations
Render scale existing UpscaleMode, Android low default 0.75 (persisted may
keep 0.65; Settings>Video). Frame cap default 60 existing options;
present Mailbox default Android low, Fifo fallback (persisted may keep
Fifo). FPS log every 600 frames avg/p95. Target CPU generic baseline
(cortex-x4 risks illegal instruction elsewhere). Pipeline cache persisted
internal storage if adapter supports, 23 sites, saved ~10s/suspend.
Minimap on-change+12Hz. Threads: meshing num_cpus-4, rayon num_cpus, no
cap-at-1; parallelism logged. Assets already AssetCache, no change.
Build profile: fat LTO+opt3+cgu1 attempted twice (~31min interrupted by
runtime restart, ~55min resumed, single rustc 45% RAM, <350MB available,
unfinished) — shipped fallback opt2/cgu16/no-LTO/strip (23m41s rebuild).

### Multiplayer auth TLS
authc native roots find none on Android. Android builds hyper-rustls with
roots parsed from /system/etc/security/cacerts (count logged) via
AuthClient::with_client; desktop unchanged. Singleplayer unaffected.
Login success phone+account only.

### Verification (exact APK)
465,851,152 bytes, sha256
0464206fb7ba2fd164613fde916c4cc051d0e572b3e8910909ede08828301754,
code 5 / 0.18.0-android5, minSdk 29, arm64 only, zipalign OK, apksigner v3
same cert 2fc59574..., resources.arsc/.so/assets Stored, 10 entries, no dex,
exports ANativeActivity_onCreate/android_main, 413 undefined symbols only
weak copy_file_range beyond API29. Rollback android4 sha 03b1388d...e742.
Installs over android4, data/assets kept. Nothing published, Drive not
mirrored.

### Phone checks
Chat window/keyboard/Send/close/Chat/Menu/Back restore; minimap flash +
recomposite log; context menu; layout feel; resized windows; FPS/pipeline
cache/auth root-count log lines; multiplayer login; heat/battery.
## android6 — gesture-first touch redesign

Based on android branch tip 86ed399 (CI workflow, signing secrets,
surface-recreation safety, paged drawer, version bump to code 6),
preserving all of it. The branch's paged 44-button drawer and top
utility row are superseded by James's drastic-redesign ask: gesture-
first, top row into the bar, keyboard-only inputs removed.

### Gestures (beginner-guessable, mimic the action)
- Left drag: move (push = walk that way); full push: run, airborne
  glide, spectate boost (push hard = go fast/fly).
- Right drag: look (drag the world). Pinch: camera zoom (universal).
- Tap right side: Interact/talk (tap the thing/person).
- Double-tap right: Roll/dodge (genre-standard dash; direction from
  joystick). Swipe up: Jump (up = up). Hold still: Attack held
  (hold = keep swinging; Attack button also remains).
- Tap chat feed (top-left): open chat window (tap messages to chat).
- Hotbar: tap select, swipe cycle slots (flick through items),
  long-press use slot (long-press = use, same as bag).
- Swipe in from left edge or tap Bar pill: action bar (edge swipe =
  drawer, standard mobile pattern).
Not guessable, so NOT gestures: Block (button), Sneak (bar),
Wield (bar), Trade (bar). Discoverability: 45s first-session hint
line, gesture line while bar open, list in Settings > Controls.

### Visible controls / bar / removed
Visible closed: Bar toggle pill + Attack 60dp + Skill/Jump/Dodge/
Block 48dp + joystick ghost = 6 labelled controls, ~4.6% coverage
at 3120x1440 dp3.5 (android5: 10.5%). Top-left utility row gone.
Action bar: compact two rows, 27 labelled items (Menu Chat Map Bag
Craft Diary Social Settings Controls Cmd Trade Wield Sneak Glide
Lantern Mount Stay Swap Select Sit Crawl Dance Greet Walk AutoWalk
FreeLook Camera), closes on selection. Theming: Veloren assets only
— diary_frame texture behind bar, generic button/button_press wood
textures for bar/cluster/toggle, game icons (bag, map, chat arrow,
settings, anvil crafting, spellbook diary, social, key_button
controls, lantern, glider, weapon) + Cyri font labels, gold/brown
palette, no emoji/flat/neon.
Removed from touch UI: Zoom/MapZoom buttons (pinch), Prev/Next/
UseSlot buttons (hotbar gestures), ToggleCursor/Interface/Debug/
Chat/IngameUi, Screenshot, all mutes, CameraClamp, Fly,
SpectateViewpoint, Accept/Decline invite (prompt dialog buttons are
tappable), GiveUp (Respawn-only death), Fullscreen, ZoomLock.
Chat: windowed with tabs (android5), opened from Bar > Chat or tap
chat feed; history scroll, text field + Android keyboard, Send/
close/Back restore cluster. Dead-only-Respawn unchanged.

Verification android6: 465,867,536 bytes, sha256
f9a43e920d9fee97619589cbd47546f38407d4fc8757150c776acfc45ccc0f74,
code 6 / 0.18.0-android6, zipalign OK, apksigner v3 same cert
2fc59574..., aapt2 minSdk29/arm64, resources.arsc + both .so +
assets Stored, 10 entries no dex, exports present, 413 undefined
symbols (same count as android5). Rollback veloren-android5.apk
sha 0464206f...1754. Installs over android5. NOT pushed/released.
Phone checks: tap talk, double-tap roll, swipe-up jump, hold attack,
pinch zoom, tap chat feed -> chat window tabs/type/send in server,
Bar themed two rows, edge swipe, hotbar swipe/long-press, hint line,
dead-only-Respawn, simultaneous joystick+look+attack.

## android7 — marked-up screenshot spec + keyboard preservation

APK: veloren.apk 465,818,384 bytes, code 7, 0.18.0-android7,
sha256 8214d256571c93e080d797e238784f0fc80e391092c3f8007e93733ecd74d0c4.
Installs over android6 (same keystore/cert 2fc59574...2208),
rollback veloren-android6.apk sha f9a43e92...0f74. Local only,
not pushed/released, Drive not mirrored. Branch fetched first:
tip unchanged 86ed399.

Removed (red X): bar Controls Cmd Sneak Glide Mount Stay Swap
Select Sit Crawl Dance Greet Walk AutoWalk FreeLook Camera;
cluster Block, Skill. Bar one row 10 items: Menu Chat Map Bag
Craft Diary Social Settings Trade Lantern (Sword in cluster,
Wield removed from bar, no duplicate).
New: Sneak/Glide buttons bottom-left 56x40dp, joystick spawns
at left-side touch with base clamped above button row;
double-tap joystick = Crawl toggle; glide button-only (full-
push glide gesture removed, run + spectate boost kept);
Sword button replaces Attack (sheathed tap=draw, drawn tap=
attack on tap-down/hold=held Primary, double-tap<380ms=sheath,
lit while drawn, state from client); hold still right >=350ms
<14dp = Block held (tick fires without move events), drag=look.
Visible closed 6 controls ~4.0% coverage dp3.5, bar open 16
controls 10.7%; zero overlap dp3.0/3.5/4.0 incl minimap/hotbar.
Hint + Settings>Controls updated. Dead-only-Respawn unchanged.

Keyboard/mouse/gamepad: diff vs branch tip touches only
touch.rs, hud/mod.rs Android-cfg overlay, controls.rs Android
gesture text, manifest, ANDROID.md. settings/control.rs
keybindings, game_input.rs, session/mod.rs, window.rs, run.rs,
controller mapping byte-identical. BT keyboard/mouse: same
winit KeyboardInput/MouseInput/wheel/mouse-motion path, mapped
in gameplay (cursor_grabbed flag); only interception is
pre-existing BrowserBack. Removed-from-touch actions remain
keyboard-reachable.

Verification: release build 5m35s, 2 pre-existing warnings;
zipalign -c -v -p 4 OK; apksigner v3 true same cert; aapt2
code 7/minSdk 29 (manifest)/target 34/arm64-v8a; resources.arsc
+ both .so + assets Stored; 10 entries, no dex; exports
android_main/ANativeActivity_onCreate; 413 undefined symbols
(same count as android6).
Phone checks: Sneak/Glide buttons, joystick spawn above them,
double-tap stick crawl in/out, Sword draw/attack/hold/sheath,
hold screen block vs drag look, bar single row, BT keyboard/
mouse if available, die -> only Respawn.
Desktop build/check: NOT run (James: "Don't build desktop, only
build android") — keyboard assurance is code audit only above.

## android8 (code 8, 0.18.0-android8, local only)

Sword-on-look-swipe: three paths closed. (1) Hold-still Block fired after
350ms and Block is an ability input, so pausing before a look swipe
auto-drew the sword; now 550ms long hold, and dragging after Block fires
cancels Block into look. (2) Sword button fired on touch-down, so a look
swipe starting on it drew/attacked; now fires on release tap (travel
<20dp) or 250ms still hold, swipe-away ignored. (3) Synthetic touch-as-mouse
events could map left-click to Primary if cursor still grabbed; synthetic
mouse never maps to GameInputs now. Gesture decisions logged at debug
target touch_gesture.

Tap = preferred prompted action (Event::TouchTapPreferred resolved in
session against interactables, nearest, tie Mount>Sit>Interact; Trade/
StayFollow/Primary excluded): chair/bed/steer Mount (sit/rest), campfire
Sit, NPC Talk, collect/open/read/craft/light/portal/pickup/help/pet
Interact. Tap while riding = unmount, while sitting = stand. Prompts say
"Tap Sit/Rest" on Android (Mount/Sit labels).

Action bar polish: Actions toggle pill with Veloren spellbook asset icon
(voxygen.element.ui.generic.buttons.spellbook), close_btn asset + hover
texture while open, esc_menu frame behind one-row 10-item bar.

APK 465,883,920 bytes sha256
269ba6fb03bab662f4783df6dca7c6d7187de4f1f4719fb54defdcf19c1f77f7.
Verified zipalign/apksigner v3 same cert/aapt2 code 8/Stored/413 undef.

## android9 (2026-12-31)

James: "All buttons solid, chat should be a speech bubble if that asset exists. Long hold on screen is still triggering sword. Single initial tap draws sword. Double tap puts it back. Hold on button swings it, long hold on screen blocks." + "For sword, all actions are performed on the button except long hold on screen to block" + make chat bubble in Veloren style if none exists.

- Solid buttons: every touch overlay alpha 1.0 (cluster, Sneak/Glide, bar, Actions/Close pill, bar frame, icons, joystick base/knob, Respawn). Pressed/lit still button_press texture.
- Chat icon: existing Veloren speech-bubble asset `voxygen.element.ui.chat.icons.say` (assets/voxygen/element/ui/chat/icons/say.png, 32x32) — no new asset, tarball unchanged/reused. Social differentiated with group_icon (people).
- Block-draw root cause: Block is an ability input (InputKind::Block is_ability), so common handle_wield auto-draws from sheathed — game design, also on keyboard Alt. Suppressing in common would need protocol/server change (official server authoritative), so touch long-hold now emits Block ONLY when sword already drawn (sword_drawn republished from client each frame); sheathed long-hold emits nothing, gesture consumed, drag still looks. Keyboard Alt-block unchanged. Gesture log: "long hold -> block (sword drawn)" / "long hold sheathed -> block suppressed, sword stays sheathed".
- Sword button only: single tap sheathed = draw; tap drawn = one swing; hold button = swing (fresh hold draws then held Primary; drawn hold = held Primary); double-tap = sheath. No other touch path emits Primary/Secondary/ToggleWield/Block-sheathed.
- APK code 9, 0.18.0-android9, 465,883,920 bytes, sha256 2797b5d04247df285f44ad02066e7fb92c98b78cbf3939fc453816c87f60a4ed. Installs over android8 (rollback veloren-android8.apk sha 269ba6fb...77f7), same cert 2fc59574...2208. Verified zipalign/apksigner v3/aapt2 code9 minSdk29 arm64/Stored resources.arsc+.so+assets/10 entries no dex/exports/413 undefined symbols. Build 13m21s, 3 warnings (2 pre-existing + 1 unused var from solid joystick).
- Phone checks: buttons solid/readable; chat speech bubble vs social people icon; sheathed long-hold does NOT draw; drawn long-hold blocks; tap draw, hold swing, double-tap sheath; die -> only Respawn.

## android10 (2027-01-01, local only)

James: "Maybe also a quick tap on the screen also swings sword when
it's out rather than long hold on button" + "All buttons should be
same style too". Screenshot showed action bar open as a huge solid
black rectangle, items invisible.

- Tap precedence (session TouchTapPreferred): riding/sitting tap
  deactivates; else prompted interactable in range wins
  (talk/sit/rest/collect); else sword drawn = quick tap swings
  (Primary pulse); else Interact no-op, sheathed tap never draws.
  Quick tap = <300ms, <14dp travel (existing tap classifier);
  double-tap roll unchanged (first tap acts, second rolls).
- Sword button: tap draw, double-tap sheath only; tap/hold while
  drawn do nothing; hold-button swing removed.
- Black bar cause: esc_menu frame texture centre is opaque black;
  android9 solid alpha made the full-width frame a black rectangle
  covering the row. Frame switched to diary_frame (transparent
  centre, wood border) drawn behind items; buttons stay solid.
- Same style all buttons: button/button_press textures, solid,
  Cyri 14, TEXT_COLOR, pressed/lit/open = button_press; wide
  buttons icon-left/label-right, square cluster icon-above/
  label-below; only size/shape differ by role.
- Gesture logging: touch_gesture lines were debug! and filtered
  out by the INFO log level (none in James's 4820-line log); now
  info! in touch.rs + session, rate naturally tap/hold events.
- APK code 10, 0.18.0-android10, 465,851,152 bytes, sha256
  193a243d6e9702c38f0c6796a00a3fdf7e11332e0c8e9ae8f7c39a8eba2a31ec.
  Installs over android9 (rollback veloren-android9.apk sha
  2797b5d0...a4ed), same cert 2fc59574...2208. Verified zipalign,
  apksigner v3, aapt2 code10/arm64, Stored resources.arsc+.so+
  assets, 10 entries no dex, exports, 413 undefined symbols.
  Release build 6m18s, 3 warnings (2 pre-existing + unused var).
- Phone checks: bar open items visible on diary frame; buttons
  one style; sword out + no prompt tap swings; tap near chair/
  NPC still sits/talks not swings; sheathed tap no draw; Sword
  tap draw/double sheath, hold does nothing; touch_gesture lines
  in veloren.log; die -> only Respawn.

## android11 (2027-01-01) — candidate, local only

APK code 11, 0.18.0-android11, 465,851,152 bytes, SHA-256
bf59bc53c183613ff2702fac0beff9465d658b5bb086c6c67f74b6cd63cbda1f.
Installs over android10 (rollback veloren-android10.apk kept).

- Enter-game screens mobile (Android cfg, 1560x720 UI units at
  3120x1440): main/login (440u server field, 380u wide/320u tall
  Multiplayer+Singleplayer, 200u side buttons), singleplayer
  world select (panels fill screen width — no fixed-aspect narrow
  column; 84u rows, 480u name field, 420u Play/New/Back, 48u
  sliders, options scrollable), servers (1040u card, 400u
  Back/Delete), credentials (460u fields, 72u submit), connecting
  (136u bottom bar, 68u trust buttons), character select/create
  (440-680u panels, 60-72u buttons, 52u small buttons, 48u
  sliders). All functions preserved. Deferred: credits screen,
  language list beyond row size, in-game windows (unchanged).
- Sword button: EVERY tap swings immediately — sheathed tap
  draws+swings, drawn tap swings, double-tap swings then
  sheathes (280ms delayed sheath, Primary held 200ms). Screen
  tap swing + long-hold block unchanged.
- Touch icons (real assets): Sneak=stealth_rating eye,
  Dodge=skill_dodge, Trade=coins1, Glide=crafting gliders icon
  (clearer than faint glider_bg), Respawn=campfire heal buff.
  Jump: no fitting asset exists — label-only. Menu keeps gear.
- Chat: grey box removed in gameplay. Transient feed top-left,
  last 6 messages, full opacity 6s, fade out by 9s, small
  per-line backing only, no tabs. Chat window (bar Chat / tap
  feed): tabs, persistent history (last 100 messages, session
  only — not saved across app restarts), scroll, text field +
  Send, close X top-right corner of tab row, Back closes.
- Logging: his veloren_198 log sessions end 2027-01-01T01:54Z,
  before android10 delivery (~08:53Z) — predates info-level
  touch_gesture logging, hence no lines. android11 keeps info.
- Verified: release 5m58s, 3 pre-existing warnings; zipalign
  -c -p 4 OK; apksigner v3, cert 2fc59574...2208; aapt2 code
  11/minSdk 29/arm64; resources.arsc/.so/assets Stored; 10
  entries, no dex; exports present; 413 undefined symbols.
- Phone checks: menu/world/server/character screens fit and
  tappable; Sword tap swings sheathed+drawn, double sheath;
  Sneak/Dodge/Trade/Glide icons visible; chat feed vanishes,
  window history persists, X closes; die -> only Respawn.

## android12 (2027-01-01)

James: "Make valoren style jump icon if there isn't one and remove
all text from buttons. Make chat only open keyboard when text input
field is selected by tap and make larger, maybe fullscreen with a
valoren styled window border for the x button and make sure it
works, wouldn't close this time"

- Jump icon created: `assets/voxygen/element/skills/skilltree/skill_jump.png`
  (24x24, leaping figure arms-up with gold motion arc on the
  skill_dodge stone gradient, same palette). Proper asset, so the
  tarball was repacked (398,996,920 bytes, +568 vs android11) and
  the extraction marker now carries an assets revision
  (`android12-assets1`): install-over re-extracts once, then skips.
- Icon-only touch buttons: all square, icon centred, no text —
  Actions/Close (spellbook/X), bar (Menu book, Chat bubble, Map,
  Bag, Craft anvil, Diary book, Social people, Settings gear,
  Trade coins, Lantern), Sneak eye, Glide glider, Dodge rolling
  figure, Jump new icon, Sword crossed swords, Respawn campfire,
  Tutorial spellbook. Icon guide in Settings > Controls.
  Zero overlap/offscreen measured 3120x1440 dp 3.0/3.5/4.0.
- Chat fullscreen window: diary_frame border, tabs, history fills
  screen, input row bottom, X 64u in border top-right drawn last
  floating. Opening chat no longer focuses the field — keyboard
  only when the text field is tapped ("Tap to type" hint). Send
  dismisses keyboard, window stays; X/Back/Escape/Chat toggle
  close. Touch overlay hidden while chat open; routing sends all
  chat-window touches to synthetic mouse (touch_chat_open).
  X root cause (android11): window only existed while the field
  was focused and unfocused taps belonged to gameplay controls;
  plus the transparent draggable_area covered the history and
  stole focus. Both removed on Android.
- Logging root cause found: `_guards` in app::init dropped on
  return, shutting down the non-blocking file writer after the
  ~1s startup burst — that is why no touch_gesture/chat/fps lines
  ever appeared in any phone log (sessions in veloren_201 end
  09:27Z, after android11 delivery, still startup-only). Guards
  now leaked for process lifetime on Android; chat open/close/X
  and gestures log at info.
- APK: code 12, 0.18.0-android12, 465,867,536 bytes, SHA-256
  cea98cfb4a2e579c00ca97f40fb3f4ffa46647a546ecf7ca5d724309caa99017.
  Installs over android11 (same keystore), rollback
  veloren-android11.apk kept. Local only, not pushed/released,
  Drive not mirrored. Release build 5m46s, 4 warnings (2
  pre-existing + tutorial_label unused on Android + pre-existing
  joystick active). zipalign/apksigner v3/aapt2/Stored/10
  entries/no dex/exports/413 undefined symbols verified;
  skill_jump.png confirmed inside the assets tarball.

## android13 (2027-01-01) — UI right-size, chat window, sheath fix

James: "gigantic insanely too large ui" (main menu/world select),
"Chat is terrible looking, please add window border like I asked
and x doesn't close", double-tap Sword button sheath stopped
working. Branch fork/android fetched: tip unchanged 86ed399.

- Enter-game UI right-sized (3120x1440, dp3.5, 1 UI unit = 2px =
  0.571dp). Root cause: neat_button height = width/2.6, so
  android11's 420u-wide buttons were 162u = ~92dp tall. Ratio now
  3.4; primary width 380u -> 112u = 64dp, secondary 300u -> 88u =
  50dp. Before -> after heights: Play/New/Back ~92dp -> Play 64,
  New/Back 50; Multiplayer/Singleplayer ~83 -> 64; side buttons
  (Servers/Languages/Credits/Quit) 44 -> 50; text fields 37 ->
  50dp (88u explicit height, textbox texture stretched); world
  rows 48 (kept, multiple rows visible); server rows 57 -> 48;
  credentials submit 41 -> 53; connecting cancel 33 -> 50, trust
  row 39 -> 53; character Enter/Spectate 41 -> 53, small buttons
  30 -> 48, name field 34 -> 50. Body/input text 28u (~16dp),
  titles 34-44u. Full-width panels/centred layout/scrollable
  lists kept; only proportions changed. Logo 330u -> 300u wide.
- In-game touch overlay unchanged/reasonable: Sword 60dp,
  Jump/Dodge/Sneak/Glide/Actions 48dp, bar cells <=56dp square,
  Respawn 72dp. No gameplay button shrunk.
- Chat window: opaque solid panel (was transparent; minimap/
  hotbar showed through), thick 28u esc_menu wood border bars on
  all four edges (diary_frame stretched fullscreen was a
  hairline), content inset 40u inside border, tabs 56u tall /
  All tab 130u wide / 20u font, X 84u in top-right. Minimap and
  skillbar/hotbar now hidden while Android chat is open — they
  painted over the chat and the minimap stole the X tap (log
  veloren_206: chat opened, no X/close line). Back/Escape close
  unchanged; keyboard only on field tap unchanged.
- Sword sheath root cause (log veloren_206): double-tap sheath
  fired repeatedly but sword stayed out. ToggleWield was a
  same-frame press+release pulse the game never samples; draw
  only worked via Primary auto-wield. ToggleWield now held
  150ms (tick releases, logged), sheath cancels pending Primary
  before toggling so nothing re-wields, double-tap window
  380 -> 550ms, every sword tap logs drawn/dt/double. Semantics:
  tap button swings every press (draw+swing sheathed),
  double-tap button swings then sheathes; double-tap screen
  stays roll.
- APK: code 13, 0.18.0-android13, 465,883,920 bytes, SHA-256
  88cc1067f6a441da5162c9289f3a81c6322aafaf2290a1e1f1d3b14ad3a1475f.
  Installs over android12 (same keystore/cert 2fc59574...2208,
  verified against android12 APK), rollback
  veloren-android12.apk kept (cea98cfb...9017). Local only, not
  pushed/released, Drive not mirrored. Release builds 5m55s +
  6m48s, 4 warnings (pre-existing). zipalign/apksigner v3/
  aapt2 code13/minSdk29/arm64/Stored resources.arsc+both .so+
  assets/10 entries/no dex/exports android_main+
  ANativeActivity_onCreate/413 undefined symbols verified.

## android14 (2027-01-01) — original menu sizes centred, chat border/X, sheath, roll

James: liked original start-game sizes, wanted horizontal + centred;
"still exploded"; chat no border, X doesn't work, transparency OK;
double-tap sword still doesn't sheath; double-tap screen roll sheathed
doesn't work.

- Enter-game UI: menu files + neat_button reverted to branch-tip
  (android10) sizes exactly — INPUT_WIDTH 230, neat ratio 2.6,
  Play/New/Back max 200u, logo 230u, rows 56u, fonts original.
  Layout only: world-select panels side by side in a centred 560u
  group; login columns fixed 400/340/260u centred as a 1020u group.
  Servers/credentials/connecting/char-select original (already
  centred/horizontal).
- Chat border: esc_menu is a plain black panel (avg RGB 0,0,0), so
  android13 edge bars rendered borderless. Now speech-bubble
  9-slice parchment pieces, 24u edges + corners; panel alpha 0.55.
- Chat X root cause: gameplay keeps cursor_grabbed; CursorMoved
  discarded synthetic touch position while grabbed, so conrod
  clicks landed at the stale cursor spot, never on the X.
  Synthetic touch mouse now always stores position.
- Sheath root cause: Unwield is a no-op outside Wielding state
  (common behavior default); sheath ToggleWield at +280ms landed
  mid-BasicMelee and was dropped, queued Primary re-wielded via
  handle_wield. Double-tap now sheath-only (no second swing),
  Primary released immediately, sheath at +350ms with retries
  every 400ms up to 3s until republished drawn=false (logged
  "sword sheathed confirmed").
- Roll root cause: double-tap Roll was a same-frame
  press+release pulse; StartInput+CancelInput cancel in the
  client queue before the character tick samples Roll. Dodge
  button held until release, hence worked. Roll and Crawl now
  held pulses (200ms, tick releases, logged).
- APK: code 14, 0.18.0-android14, 465,916,688 bytes, SHA-256
  ebe0ebb327c1a0d251159d079fa41bc2802af0c3a4af7e236bae27a811a52915.
  Installs over android13 (same cert 2fc59574...2208 verified
  against android13 APK), rollback veloren-android13.apk
  (88cc1067...475f). Local only, not pushed/released, Drive not
  mirrored. Release build 13m26s, 4 warnings; zipalign OK,
  apksigner v3, aapt2 code 14/minSdk 29/target 34/arm64-v8a,
  Stored resources.arsc/.so/assets, 10 entries, no dex, exports
  android_main/ANativeActivity_onCreate, 413 undefined symbols.

## android15 (2027-01-01, local only)
James: chat X "Does Not Close!!" (border visible); charcoal-grey
chat background, mostly opaque, game faintly visible.

- X root cause (definitive): HUD WinEvent::Ui gate dropped every
  Ui mouse event while cursor_grabbed && !typing. Gameplay keeps
  cursor grabbed with fullscreen chat open unfocused, so X, tabs
  and text field never received synthetic-mouse taps
  (android11-14). Gate now allows Ui events while Android chat
  window open.
- X handled in touch layer regardless: HUD publishes X rect
  (physical px) each maintain from chat.rs constants
  (84u size, 16u margin; at 3120x1440 = x 2920-3088, y 32-200,
  matching screenshot). Touch down+up inside rect closes via
  Escape InputUpdate (same as Back), consumes touch, logs
  "chat X tap (touch layer) -> closed" with coordinates. Every
  chat touch logged with phase/id/x/y/in_x/rect/typing (Moved
  throttled 1/30). Back also closes unfocused chat now.
- Chat panel charcoal grey rgba(0.16,0.16,0.17,0.90), parchment
  border kept, game faintly visible, text readable.
- APK: code 15, 0.18.0-android15, 465,883,920 bytes, SHA-256
  7caf67363eb9b1d9c86d4636f4f3979d647f6aa331b290cae8ef258eb396f5a0.
  Installs over android14 (same cert 2fc59574...2208), rollback
  veloren-android14.apk (ebe0ebb3...2915). Local only, not
  pushed/released, Drive not mirrored. Release build 6m21s,
  4 pre-existing warnings; zipalign OK, apksigner v3, aapt2
  code 15/minSdk 29/target 34/arm64-v8a, Stored
  resources.arsc/.so/assets, 10 entries, no dex, exports
  android_main/ANativeActivity_onCreate, 413 undefined symbols.

## android16 (2027-01-01) — long-hold Sword button sheathes

James: "Instead of double tap on sword icon to sheath, have it
be long hold on sword button". His android15 log proved chat X
closes (touch layer) and sheath confirmed drawn=false; both
preserved. Branch fetched first: fork/android tip unchanged at
86ed399, preserved. Snapshot /tmp/android15-tree.patch.

- Sword button: tap (release <500ms, <20dp travel) swings every
  press, sheathed tap draws+swings, rapid taps all swing; no
  double-tap sheath (last_sword_tap removed). Long hold 500ms
  still on the button sheathes when drawn, fired from tick
  while still holding (no swing on that press; release does
  nothing); sheathed long hold does nothing, never draws.
  Drag >=20dp cancels (swipe-away ignored). Sheath reuses
  android14 retry logic: Primary released first, ToggleWield
  attempt, retries every 400ms up to 3s until republished
  drawn=false, logged "sword long hold -> sheath" /
  "sword sheathed confirmed drawn=false". Modal/suspend
  teardown marks Sword pointers fired so release cannot
  swing/sheath.
- Hint "Sword: tap swing, long hold sheath"; Settings >
  Controls updated. Quick screen-tap swing, long-hold screen
  block (drawn), double-tap screen roll, chat X, dead-only-
  Respawn unchanged. Keyboard audit only, no desktop build:
  android16 edits touch touch.rs, hud hint/controls text,
  manifest only; keybinding table/input routing untouched.
- APK: code 16, 0.18.0-android16, 465,916,688 bytes, SHA-256
  d6cd1972b8bec17f66d6f5ca6f96a95420ddde6ab6f4b6af1ad74492c4929189.
  Installs over android15 (same cert 2fc59574...2208), rollback
  veloren-android15.apk (7caf6736...f5a0). Local only, not
  pushed/released, Drive not mirrored. Release build 7m16s,
  4 pre-existing warnings; zipalign OK, apksigner v3, aapt2
  code 16/minSdk 29/target 34/arm64-v8a, Stored
  resources.arsc/.so/assets, 10 entries, no dex, exports
  android_main/ANativeActivity_onCreate, 413 undefined symbols.

## android17 (2027-01-01) — tap jumps, Jump/Dodge buttons removed

James: "Ok getting better, now have a single tap on screen
trigger jump button control but we can now also then remove
the jump button itself and the roll button". His android16
log proved long-hold sheath + chat X close. Branch fetched:
fork/android tip unchanged at 86ed399, preserved. Snapshot
/tmp/android16-tree.patch.

- Single tap right side = Jump (Jump/SwimUp/WallJump, held
  200ms in session so the character tick samples it; release
  skipped if keyboard Space already held). Precedence:
  riding/sitting tap deactivates; prompted interactable in
  range wins (talk/sit/rest/collect); else tap jumps,
  including sword drawn — screen tap no longer swings,
  swing is Sword-button tap only. Chat-feed tap still opens
  chat. Double-tap screen = roll (first tap jumps/interacts).
- Jump and Dodge/Roll buttons removed; cluster is Sword
  only bottom-right (60dp, same position/style). Swipe-up
  jump removed (tap replaces it; swipe is look only).
  Coverage 3120x1440 closed: 2.11% dp3.0, 2.87% dp3.5,
  3.74% dp4.0; bar open 8.39/11.42/14.91%. Zero overlap by
  layout bounds/tests updated. Hint: "Tap: jump (sit/rest/
  talk near prompt) Double-tap: roll Long hold: block
  (sword out) Sword: tap swing, long hold sheath".
- Rollback note: android16 rollback was hardlinked and
  overwritten in place during first packaging; rebuilt from
  the android16 tree snapshot (same size/code/cert, SHA-256
  81f42833...e07b, not the original d6cd1972...9189).
- APK: code 17, 0.18.0-android17, 465,900,304 bytes, SHA-256
  a66134d8f4907f0353fc0620b2b186e11907310fb25a77a88238578b76e0efb2.
  Installs over android16 (same cert 2fc59574...2208), local
  only, not pushed/released, Drive not mirrored. Release
  build 5m31s, 4 pre-existing warnings; zipalign OK,
  apksigner v3, aapt2 code 17/minSdk 29/target 34/arm64-v8a,
  Stored resources.arsc/.so/assets, 10 entries, no dex,
  exports android_main/ANativeActivity_onCreate, 413
  undefined symbols (only weak copy_file_range class).
  Keyboard audit only: Space jump etc untouched.

## android18 (2027-01-01) — tap jump / double-tap roll, no jump on double

James: "Double tap to roll is now too hard to trigger", then
clarified: "I just want one tap to jump and a quick double
tap to roll it I don't want double tap to trigger jump
either". Android17 log: tap jump works, Roll held pulse
fired once. Branch fetched: fork/android tip unchanged at
86ed399, preserved. Rollback android17 copied (not
hardlinked), SHA verified after packaging unchanged.

- Disambiguation delay exactly 300ms: first tap with no
  prompt in range queues jump; second tap starting within
  300ms after first tap release holds the pending jump,
  and on release rolls (held pulse 350ms) with jump
  cancelled — double tap never jumps. No second tap: jump
  fires after 300ms. Second gesture drag/hold supersedes
  and cancels the queued jump. Modal/death cancels.
- Prompt taps immediate, no delay: session publishes
  prompt_in_range each tick from the same input_map +
  riding/sitting precedence tap resolution uses; prompt
  tap fires TouchTapPreferred at once. Chat-feed tap
  immediate. Tap forgiveness kept: tap<450ms, travel
  <24dp, no distance limit between taps (whole right
  side). Roll has no grounded gate in Idle (forced
  movement forward from facing/joystick); 350ms hold
  spans landing. Decisions logged: tap pending, second
  tap down, double tap gap_ms -> roll jump cancelled,
  single tap -> jump delay elapsed, prompt immediate.
- Trade-off: jump latency 300ms when no prompt nearby;
  two intended jumps in quick succession roll instead.
- APK: code 18, 0.18.0-android18, 465,883,920 bytes,
  SHA-256 742352135b4ced8f16e5fc13bab1a7e1da3e805bfd8b410ea1c20ac6981631cf.
  Installs over android17 (same cert 2fc59574...2208),
  local only, not pushed/released, Drive not mirrored.
  Release build 5m29s, 4 pre-existing warnings; zipalign
  OK, apksigner v3, aapt2 code 18/minSdk 29/target 34/
  arm64-v8a, Stored resources.arsc/.so/assets, 10
  entries, no dex, exports android_main/
  ANativeActivity_onCreate, 413 undefined symbols.
  Rollback veloren-android17.apk SHA-256 a66134d8...efb2
  verified unchanged. Keyboard audit only.

## android19 (2027-01-01) — jump more immediate, 150ms window

James: "Takes too long to jump, jump needs to feel more
immediate" (android18's 300ms disambiguation). Branch
fetched: fork/android tip unchanged at 86ed399, preserved.
Snapshot /tmp/android18-tree.patch. Rollback android18
copied (not hardlinked), SHA verified after packaging.

- Disambiguation window 300ms -> exactly 150ms
  (TAP_JUMP_DELAY_MS). Single tap jumps after 150ms;
  quick double tap (second tap starts within 150ms of
  first release) rolls with NO jump, pending jump held
  while second tap is down and cancelled on roll.
  Prompt taps and chat-feed taps still immediate.
  Forgiveness kept: tap<450ms, travel<24dp, no distance
  limit between taps, so roll stays triggerable at
  150ms. Decisions log the window: "tap -> jump pending
  150ms", "double tap gap_ms=.. window_ms=150 -> roll,
  jump cancelled", "single tap -> jump (150ms delay
  elapsed)".
- Trade-off: jump latency now 150ms when no prompt
  nearby; double tap must be quicker than android18.
- APK: code 19, 0.18.0-android19, 465,883,920 bytes,
  SHA-256 d8cedb5c3b92b9b6b13f54785840a6dd3b9ce83df834b53f0db20a085c0410ba.
  Installs over android18 (same cert 2fc59574...2208),
  local only, not pushed/released, Drive not mirrored.
  Release build 5m47s, 4 pre-existing warnings; zipalign
  OK, apksigner v3, aapt2 code 19/minSdk 29/target 34/
  arm64-v8a, Stored resources.arsc/.so/assets, 10
  entries, no dex, exports android_main/
  ANativeActivity_onCreate, 413 undefined symbols.
  Rollback veloren-android18.apk SHA-256 74235213...31cf
  verified unchanged. Keyboard audit only: android19
  edits touch touch.rs + manifests only; keybinding
  table/input routing untouched.

## android20 (2027-01-01)

- [veloren.apk](sandbox://workspace/your_files/veloren/veloren.apk) — versionCode 20, `0.18.0-android20`, 465,867,536 bytes, SHA-256 `80941086780f2ab2165800ab3914e0fd24eb90449bfe249444222dc2e99e9ec7`. Installs over android19 (same keystore/cert `2fc59574…2208`), data/assets kept. Rollback `veloren-android19.apk` copied (not hardlinked), SHA-256 `d8cedb5c…10ba` verified unchanged after packaging. Local only, not pushed/released, Drive not mirrored. Branch fetched first: `fork/android` tip unchanged at `86ed399`, preserved. Android19 tree snapshot `/tmp/android19-tree.patch`.
- **Tap-to-interact targeting (James):** prompted interactable triggers only when the tap lands on the object/character itself. Session projects every prompted candidate each tick (entity: Interpolated pos + Body height/2; block: VolumePos transform centre) via `proj_mat * view_mat * translation(-focus_trunc)` (same as HUD), publishes screen centre + radius from projected vertical extent; touch layer hit-tests with an **80dp minimum radius**, nearest centre wins. Hit fires that input immediately (`TouchTapPreferred(Some(input))`, stale prompt → jump); miss is a normal tap (jump after delay / double-tap roll) even near a prompt. Riding/sitting tap anywhere still stands/unmounts. Hit/miss logged: `tap prompt HIT/MISS … tap=(x,y) target=(x,y) dist_px radius_px`.
- **Jump delay 150ms → exactly 125ms** (James; his android19 double-tap gaps 101/116ms, roll needs quicker taps; gap vs `window_ms=125` logged).
- Hint: "Tap: jump  Tap object/person: talk/sit/rest …"; Controls text updated.
- Keyboard audit only, no desktop build; keybinding table/input routing untouched.
- Verification (exact APK): release build 5m43s, 4 pre-existing warnings; `zipalign -c -p 4` OK; `apksigner verify` v3 true, cert matches android19; `aapt2` code 20/minSdk 29/target 34/arm64-v8a; `resources.arsc`, both `.so`, assets tarball Stored; 10 entries, no dex; exports `android_main`/`ANativeActivity_onCreate`; 413 undefined symbols (same as android19).
- Phone checks: tap NPC/chair/campfire itself talks/sits/rests; tap elsewhere near them jumps instead; double-tap rolls without jumping (quicker now, 125ms); single tap jump feels immediate; sitting/riding tap anywhere stands/unmounts; Sword tap swings, long hold sheathes; chat X closes; die → only Respawn.

## android21 (2027-01-01)

- [veloren.apk](sandbox://workspace/your_files/veloren/veloren.apk) — versionCode 21, `0.18.0-android21`, 465,883,920 bytes, SHA-256 `854c25f54ca87edf86f2237ee3086757a9d09959cf7c5d378429d5378c6f68b5`. Installs over android20 (same keystore/cert `2fc59574…2208`), data/assets kept. Rollback `veloren-android20.apk` copied (not hardlinked), SHA-256 `80941086…9ec7` verified unchanged after packaging. Local only, not pushed/released, Drive not mirrored. Branch fetched first: `fork/android` tip unchanged at `86ed399`, preserved. Android20 tree snapshot `/tmp/android20-tree.patch`.
- **System/pickup messages fade (James):** loot scroller ("You picked up…") now matches chat toasts on Android — full 6s, fade out by 9s, then gone. Root cause they lingered: hover/auto-show refresh — the synthetic mouse parks at the last touch spot, and over the loot box that pinned messages at full alpha forever. Hover/auto-show ignored on Android. Chat toasts/history unchanged; quest/objective untouched (distinct).
- **Settings fullscreen (James):** frame fills screen inside 16u safe margin; tabs rail 260u left (9 tabs, 56u rows, all reachable), content fills the rest below title, own font sizes (readable, not exploded), each tab's scroll_kids area swipe-scrolls (vertical drag injected as mouse wheel; horizontal drags stay synthetic mouse for sliders). Close X 64u top-right, touch-layer hit-test (rect published by HUD from visual constants, like chat X), release inside closes via Escape, logged `settings X tap (touch layer) -> closed`. Minimap + skillbar/hotbar hidden while settings open; Ui gate exception so widgets receive taps even if cursor grab lags.
- **Jump delay 125ms → exactly 100ms** (James's call). Immediate-jump + cancel-on-double-tap investigated, rejected: jump is a server-side physics impulse (`handle_jump` emits `LocalEvent::Jump`), zeroing upward velocity client-side would desync. Disambiguation kept; his gaps 60–122ms typical ~100, held second tap still rolls; gap vs `window_ms=100` logged.
- Keyboard audit only, no desktop build; keybinding table/input routing untouched. Controls/chat/dead-only-Respawn unchanged.
- Verification (exact APK): release build 6m21s, 4 pre-existing warnings; `zipalign -c -p 4` OK; `apksigner verify` v3 true, cert `2fc59574…2208`; `aapt2` code 21/minSdk 29/target 34/arm64-v8a; `resources.arsc`, both `.so`, assets tarball Stored; 10 entries, no dex; exports `android_main`/`ANativeActivity_onCreate`; 413 undefined symbols (only weak `copy_file_range`, same as android20).
- Phone checks: pick up items — messages fade by ~9s; settings fills screen, X closes, all 9 tabs tappable, swipe scrolls content, sliders/checkboxes work, minimap/hotbar hidden; single tap jump snappier (100ms), quick double tap rolls no jump; chat X closes; die → only Respawn.

## android22 (2027-01-01)

- [veloren.apk](sandbox://workspace/your_files/veloren/veloren.apk) — versionCode 22, `0.18.0-android22`, 465,867,536 bytes, SHA-256 `f00fc89660b649ffcd0e55bcc07a11438f417d8fc3b41c62835368dd8dc2fc92`. Installs over android21 (same keystore/cert `2fc59574…2208`), data/assets kept. Rollback `veloren-android21.apk` copied (not hardlinked), SHA-256 `854c25f5…68b5` verified unchanged after packaging. Local only, not pushed/released, Drive not mirrored. Branch fetched first: `fork/android` tip unchanged at `86ed399`, preserved. Android21 tree snapshot `/tmp/android21-tree.patch`.
- **Standing rule (James): "Replicate desktop UI scaled for android for everything"** — every window keeps desktop layout/look, scaled to fill/use the phone screen, no redesign, no exploded text, no overflow, tappable targets, close X working. Enter-game screens keep original-size centred rule.
- **Settings overflow fixed:** frame texture's inner divider sits at ~25% of the stretched frame; tab rail was 260u so content crossed it. Rail now 25% of frame width (382u at 1560), tab buttons rail-32, content starts 24u right of rail entirely in right area (x 422..1532u, divider ~400u). X/tabs/scroll unchanged.
- **Crafting left half / Inventory right half (James):** crafting 764x704u at x8..772 (px 16..1544), inventory 764x704u at x788..1552 (px 1576..3104), 16u gap, zero overlap. Crafting category column inside left edge (56x48 tabs), recipes pane 300 wide rows 286x36+, ingredients pane 340 wide, saved drag pos ignored, drag disabled. Inventory grid 700 wide, 6 cols x 110u slots. Alone: inventory still right half, crafting left half. Hotbar/minimap hidden while bag/crafting/trade open.
- **Trade three panels (James's desktop reference):** merchant left x8..517, trade centre x525..1035, player right x1043..1552, all 704 tall, 8u gaps. Merchant/player grids 445 wide, 6 cols x ~67u slots; offer panes 220 wide, offer slots 52u; Accept/Decline 200x56; close X 56; amount input above buttons. Item drag between panels via synthetic-mouse touch drag (slot_manager Dragged -> TradeAction Add/Remove); tap-select then tap-target also works through same slot path; long-press right-click preserved while bag open. Tooltip on tap/hover as desktop.
- **Window audit:** Map 958x706 centred (0.797 scale, pinch zoom, close 44) and Diary 958x706 centred already desktop-scaled fit — kept. Social enlarged to 420x704 left panel full height, content scrolls. Esc menu 240x380 centred, buttons 210x50 — kept. Prompt dialog widened 276->440, buttons 48. Quest/dialogue 749x234 bottom, close 44 — kept. Character/gear is bag tab in right half. Deferred: group invite bars (small HUD elements, not windows), credits/language inner layouts (inside settings content area, scroll).
- Keyboard audit only, no desktop build; keybinding table/input routing untouched. Controls/chat/dead-only-Respawn unchanged.
- Verification (exact APK): release build 5m38s, 4 pre-existing warnings; `zipalign -c -p 4` OK; `apksigner verify` v3 true, cert `2fc59574…2208`; `aapt2` code 22/minSdk 29/target 34/arm64-v8a; `resources.arsc`, both `.so`, assets tarball Stored; 10 entries, no dex; exports `android_main`/`ANativeActivity_onCreate`; 413 undefined symbols.
- Phone checks: settings content right of divider, no overflow, X closes, tabs work; crafting+inventory halves no overlap, recipes readable, category tabs tappable, slots big, long-press works, close buttons work; trade three panels, drag item to offer and back, tap-select/tap-target, Accept/Decline, X declines/closes; social full-height; map/diary centred fit; die → only Respawn.

## android23 (2027-01-01)

- [veloren.apk](sandbox://workspace/your_files/veloren/veloren.apk) — versionCode 23, `0.18.0-android23`, 465,900,304 bytes, SHA-256 `f59223d0fa0fb2e9b5aaa478537ca5593b182dfc8a8191a22c9808a23ef34ab1`. Installs over android22 (same keystore/cert `2fc59574…2208`), data/assets kept. Rollback `veloren-android22.apk` copied (not hardlinked), SHA-256 `f00fc896…fc92` verified unchanged after packaging. Local only, not pushed/released, Drive not mirrored. Branch fetched first: `fork/android` tip unchanged at `86ed399`, preserved. Android22 tree snapshot `/tmp/android22-tree.patch`.
- **Window rule (James): "All windows get this same UI design, multi windows get split, windows by themselves made large like chat window and make sure there's no overlap or overflow anywhere in them"** (UI units, 1560x720 = 3120x1440px):
  - Crafting+Inventory split halves 764x704 each (crafting x8..772, inventory x788..1552). Crafting internal: categories 8..64, recipes pane 72..432 (360 wide), ingredients 440..756 (316); recipe text left-justified wrapped inside 346-wide button (was centred, clipped at pane edge in his screenshot); eye/search moved into title row, no overlap with first recipe.
  - Bag alone near-fullscreen 1544x704, 12 cols ~114u slots; with crafting/social/gear-split half 764 (6 cols 110u); trade third 509 (6 cols ~67u).
  - Trade three panels thirds (merchant/trade/player), unchanged from android22.
  - Social alone 1544x704, with bag left half 764; rows/search widened to window, no overflow.
  - Map alone 1544x704 (questlog rail 232 + map square 628), Diary alone 1544x704 (content 1198 centred, spellbook art scaled to fit 975x600), Settings fullscreen 1528x688, Chat fullscreen — all large like chat.
  - Esc menu large centred 560x640, buttons 480x72. Quest/dialogue full-width 1544x400 bottom, text 58%/topics 40% split, text wraps. Prompt dialog 62% width (~967) centred. Group invite/menu popup 520x320.
  - Character/gear = bag tab (split/full as bag). Loot/system messages are toasts, not windows. Deferred: none named; group member bars are HUD elements.
- **Enter-game screens horizontal, same element sizes (James):** world/map select panels widened (graphic aspect 276:367, ~542u wide each, group 1100 centred; single 550), New/Back side by side, text/buttons unchanged size. Login group widened 1020->1320 (columns 520/440/320), elements unchanged. Character select left column 322->460; creation already 3-column horizontal, unchanged.
- **Resume speed fix (James):** losing focus then returning ran insanely sped up. Root cause in `common/src/clock.rs`: huge tick_time across pause inflated average_dt/real_time, game_dt pinned at MAX 0.2s/frame for catch-up. Fix: `Clock::reset_after_pause()` on Suspended/Resumed/Focused, plus tick clamp discarding >0.5s gaps, busy time clamped; logged `clock dt clamp` / `clock reset after pause`. Normal speed immediately on return.
- **Keyboard only on tap (James):** credentials prompt no longer auto-focuses username on Android (was the auto keyboard on login); audit: server/character/world fields default unfocused, chat/search/trade-amount/settings focus only on tap, chat auto-focus already Android-gated. Dismiss on close/Back/submit unchanged.
- Keyboard audit only, no desktop build; keybinding table/input routing untouched. Controls/dead-only-Respawn unchanged.
- Verification (exact APK): release build, zipalign OK, apksigner v3 true cert `2fc59574…2208`, aapt2 code 23/minSdk 29/target 34/arm64-v8a, Stored resources.arsc/.so/assets, 10 entries, no dex, exports android_main/ANativeActivity_onCreate, 413 undefined symbols.
- Phone checks: crafting recipes fully readable no clip, ingredients pane fits; bag alone fullscreen, crafting+bag halves, trade thirds; social/map/diary/settings/chat large; esc/quest/prompt large; world select wider horizontal New/Back side by side, login wider, same text/button sizes; leave app and return — normal speed, log shows clock reset/clamp; login prompt no keyboard until field tapped, chat/search keyboard only on field tap; die → only Respawn.

## android24 (2027-01-01)

- [veloren.apk](sandbox://workspace/your_files/veloren/veloren.apk) — versionCode 24, `0.18.0-android24`, 465,900,304 bytes, SHA-256 `246c97d6e6c42d0c427240d33e9e79a9b2d7a737a40cff7d4a3618440e13b34d`. Installs over android23 (same keystore/cert `2fc59574…2208`), data/assets kept. Rollback `veloren-android23.apk` copied (not hardlinked), SHA-256 `f59223d0…4ab1` verified unchanged after packaging. Local only, not pushed/released, Drive not mirrored. Branch fetched first: `fork/android` tip unchanged at `86ed399`, preserved. Android23 tree snapshot `/tmp/android23-tree.patch`.
- **Main menu centred (James):** login columns equalised 440/440/440 (group 1340 centred), so Multiplayer/Singleplayer + server field column sits at exact screen centre; element sizes unchanged, error box fits column.
- **Native desktop window theme, no stretched frame art (James: "Resize all windows so they look normal, native and should be there"; "Keep veloren ui desktop theme on all windows including chat"):** shared `android_window_panel` 9-slice helper crops the diary_frame border (601x442, ~24u edges/corners, undistorted at any window size) over an opaque charcoal panel. Applied to Social (was stretched/transparent/broken), Settings, Map, Diary, and Chat (replaces parchment speech-bubble border; fullscreen/tabs/X/keyboard-on-tap/toasts kept, alpha 0.90). Crafting/bag/trade/esc/quest/prompt audited: aspects near natural art, left as-is.
- **Social window rebuilt:** opaque panel, title/search/list/online-count/PvP/invite inside border, list no longer under search row, X top-right.
- **Overlays hidden behind any open window:** group health bars, skillbar/hotbar, buffs, loot scroller, minimap all gated while chat/bag/crafting/trade/social/diary/map/esc/quest/group/prompt/settings open (diary screenshot showed minimap + health over window). Tradeoff: group invite hidden while a window is open.
- **Map hint bar inside window:** map square shortened, Recenter/drag/mode/hint row inside bottom edge (was clipped below window).
- **Text-input tap fix (James; log `veloren_247_7jq4.log`):** repeated chat input-row taps (y 1250-1360px) never set typing — conrod TextEdit rect was only the text line at the top of the 80u row. Whole input row (minus Send) now touch-layer hit-tested like chat X: tap logs `chat input row tap (touch layer) -> focus request`, HUD focuses chat field (focus passes to TextEdit), keyboard follows focus sync; TextEdit hit height enlarged to row. HUD Ui gate extended to every open Android window so search/trade/settings fields receive taps. Crafting search, trade amount, settings label fields enlarged to 40u hit height on Android. Every menu/window tap release logged with coords; focus/keyboard transitions already logged. No auto-keyboard anywhere (android23 rule kept).
- Keyboard audit only, no desktop build; keybinding table/input routing untouched. Controls/dead-only-Respawn/resume clamp unchanged.
- Verification (exact APK): release build 5m36s, 5 warnings (pre-existing + unused panel ids); `zipalign -c -p 4` OK; `apksigner verify` v3 true, cert `2fc59574…2208`; `aapt2` code 24/minSdk 29/target 34/arm64-v8a; `resources.arsc`, both `.so`, assets tarball Stored; 10 entries, no dex; exports `android_main`/`ANativeActivity_onCreate`; 413 undefined symbols; chat-input log strings present in shipped `.so`.
- Phone checks: main menu Multiplayer/Singleplayer centred; social opaque, list/search/invite/online count in place, X closes; diary/map/settings/chat desktop frame undistorted, no minimap/health/hotbar over windows; map hint row visible inside; chat desktop theme, X/tabs work, tap input row anywhere -> keyboard + typing + Send; tap login/server, character name, social/crafting search, trade amount, settings label fields -> keyboard + typing, no keyboard before tap; leave/return normal speed; die → only Respawn.

## android25 (2027-01-01) — window fit/visibility/X + pinch like Zeetures
- Candidate: code 25, `0.18.0-android25`, 465,933,072 bytes, SHA-256 `a986ea97c827581b741dbaae321acafdf03170c5545c581081318b31e726ec62`. Local only, not pushed/released, Drive not mirrored. Branch fetched first: tip unchanged `86ed399`, preserved. Android24 snapshot `/tmp/android24-tree.patch`; rollback `veloren-android24.apk` copied, SHA `246c97d6…b34d` verified after packaging.
- Dim windows root cause: android24 9-slice panel children inherited conrod parent-chain depth and rendered OVER content (alpha 0.97 centre), greying Map/Diary/Social. Panel now depth -10, behind all content; content full brightness.
- Every window X closes: HUD publishes touch-layer X rects for map/diary/social/bag/crafting/trade (72u top-right of each window region, split corners distinct, no rect overlap); run.rs hit-tests before map/chat routing, release inside closes via Escape, logged `window X tap (touch layer) -> closed window=<name>`. Chat/settings X unchanged.
- Map areas fit: quest rail + map + filters + bottom hint/Recenter row all inside frame (map/quest height frame-120, bottom row margin 40).
- Inventory alone: 10 cols x 4 rows ~141u slots fill window height (was 12 cols, huge empty bottom).
- No-overlap audit (pairwise bounds, 1560x720 UI units): crafting+bag halves, trade thirds, map quests/map/filters/bottom/X/title, bag-alone header/grid, closed HUD controls — no overlaps (X inside its own window header excluded as intended containment).
- Pinch like Zeetures: camera pinch smooth ratio (delta=100*(1/ratio-1), camera distance scales 1/ratio, spread=zoom in), map pinch ratio at midpoint; first/last pinch touches inert (both pointers fired, pending jump cancelled, remaining map finger never resumes pan); release leaves zoom. Logged pinch start/scale/end for camera and map.
- Keyboard audit only, no desktop build. Controls/dead-only-Respawn/keyboard-on-tap unchanged.
- Verification (exact APK): release builds 11m53s + 9m45s pinch rebuild, 5 warnings; zipalign OK; apksigner v3 true same cert; aapt2 code 25/target 34/arm64-v8a; resources.arsc/both .so/assets Stored; 10 entries no dex; exports present; 413 undefined symbols; window-X/pinch log strings in shipped .so.
- Phone checks: Map/Diary/Social bright, quests/filters/bottom row all showing, X closes every window (log window=<name>); inventory alone fills; pinch camera + map smooth ratio, no jump/roll/look from pinch fingers, zoom stays on release; die -> only Respawn.

## android26 (2027-01-01) — dim overlay REMOVED
- Candidate: code 26, `0.18.0-android26`, 465,916,688 bytes, SHA-256 `38977b06d5c2e3f4d80d80d87127d0446a64baaccbfa3c2bf481d141fa42d73d`. Local only, not pushed/released, Drive not mirrored. Branch fetched first: tip unchanged `86ed399`, preserved. Android25 snapshot `/tmp/android25-tree.patch`; rollback `veloren-android25.apk` copied, SHA `a986ea97…ec62` verified after packaging.
- James: "wtf is this shit over the content" — android25 depth -10 did NOT fix the dim Map/Settings/Players. `android_window_panel` deleted entirely (fn + all 5 call sites: Map, Diary, Settings, Social, Chat). Map/Diary/Settings keep their native desktop bg+frame textures (already drawn under the panel). Social restored to native social_bg/social_frame textures at Android size/pos. Chat: plain charcoal backing rect (alpha 0.90) + native diary_frame border image (centre fully transparent), both set before tabs/messages/input.
- Code audit: no ImageFrame/filled translucent rect over content in any of the five windows; remaining fill rects are transparent anchors or chat's set-first backing. Content full brightness as android23.
- X touch-layer, no-overlap, pinch, controls, dead-only-Respawn, keyboard-on-tap unchanged. Keyboard audit only, no desktop build.
- Verification (exact APK): release build 10m15s, 5 warnings; zipalign OK; apksigner v3 true, cert `2fc59574…2208` matching android25; aapt2 code 26/minSdk 29/target 34/arm64-v8a; resources.arsc/both .so/assets Stored; 10 entries no dex; exports present; 413 undefined symbols.
- Phone checks: Map/Diary/Settings/Social/Chat bright, no dim overlay; X closes every window; pinch smooth; die -> only Respawn.

## android27 (2027-01-01) — social native proportions + overlap fixes
- Candidate: code 27, `0.18.0-android27`, 465,933,072 bytes, SHA-256 `25c26ceb02fb846e5336a61de0ecad220102777bb09f5569123e087588c035a3`. Local only, not pushed/released, Drive not mirrored. Branch fetched first: tip unchanged `86ed399`, preserved. Android26 snapshot `/tmp/android26-tree.patch`; rollback `veloren-android26.apk` copied, SHA `38977b06…73d` verified after packaging. James approved proceeding despite execution-risk check.
- James: "I still see elements overlapping, social window is exploded view and needs fixing". Social was 1544x704 alone — native 310x460 frame art stretched 5x wide vs 1.5x tall. Now native aspect scaled uniformly to full height: 474x704, centred alone, centred in left half with bag. Title/search/list/online/PvP/invite/X inside; X touch rect follows new geometry.
- Overlaps fixed: social list ran 4u under footer row (height -164 -> -168, ends exactly at footer top); map content area ran under filter rail (width frame-256 -> frame-476, map side capped frame-496, clear of quest rail and filters).
- Overlap audit (pairwise bounds, 1560x720): social header/search/list/footer, map quest/map/filters/X, diary content/sections, settings rail/content/tabs, crafting categories/recipes/ingredients/eye/search, bag/trade headers (title shadow offset is native design), chat tabs/X/input — no other overlaps found.
- Bright native backgrounds, no overlay (android26), pinch, controls, dead-only-Respawn unchanged. Keyboard audit only, no desktop build; edits touch social.rs/map.rs/hud mod X rect/manifests only.
- Verification (exact APK): release build 10m12s, 5 warnings; zipalign OK; apksigner v3 true cert `2fc59574…2208`; aapt2 code 27/target 34/arm64-v8a; resources.arsc/both .so/assets Stored; 10 entries no dex; exports present; 413 undefined symbols.
- Phone checks: social natural proportions centred, not exploded, X closes, search/invite/PvP/online in place; map filters clear of map; no overlapping elements anywhere; die -> only Respawn.

## android28 (2027-01-01) — responsive UI sizing/layout overhaul
- Candidate: code 28, `0.18.0-android28`, 465,982,224 bytes, SHA-256 `d700b96717eccd2b9f7941df9a405451afc9e160afe4b2b5d590e9b96fa3251a`. Built locally, delivered in chat first, then same APK attached to GitHub release (James: no GitHub Actions build; GitHub Actions disabled for the repo so pushing cannot trigger a build; token lacks workflow scope to edit the workflow file). Rollback `veloren-android27.apk` copied, SHA `25c26ceb…35a3` verified after packaging. James approved proceeding despite execution-risk check.
- Responsive scaling (`voxygen/src/ui/responsive.rs`): scale factor from actual available size + density + aspect with safe-area rect, clamped so ~96u buttons stay >=44dp and ~32u text >=14sp, scaled resolution bounded; replaces height-only RelativeToWindow on Android. On 3120x1440 factor is exactly 2.0 (1560x720 units) — settled window geometry unchanged. Window/column/clamp helpers never overlap or leave the safe rect.
- Persisted Android settings (Interface settings, old files migrate + normalize on load): UI scale, HUD scale, text size, touch-control size/opacity/offset, left-handed layout (mirrors controls + joystick side). Defaults preserve android27 exactly (solid buttons, right-handed).
- Window overflow floors removed/clamped to window: bag, crafting, map, diary, quest, social, trade, esc menu, group, prompt dialog. Every interface evaluated against the android23-27 window rules (desktop theme, split/single-large, no overlap, X touch-layer, keyboard only on input tap); settled gesture controls unchanged, no Jump/Dodge/Skill buttons re-added.
- Layout tests: 360x800, 393x873, 412x915, 640x360, 800x360, 1280x720, 1920x1080 plus phone densities/insets, rotation/resize, invalid-input normalization — 5/5 pass. Android release compile 10m10s, 5 pre-existing warnings. Desktop audit only (James: don't build desktop).
- Verification (exact APK): zipalign OK; apksigner v3 true, cert `2fc59574…2208` matching android27 (tree keystore mismatch caught and repackaged with the correct keystore); aapt2 code 28/minSdk 29/target 34/arm64-v8a; resources.arsc/both .so/assets Stored; 10 entries, no dex; exports present; 413 undefined symbols. Full assets intact, no streaming/removal.
- Phone checks: windows bright/native/no overlap, social centred, X closes, pinch smooth, Settings > Interface Android UI sliders work and persist, left-handed mirrors, die -> only Respawn.

## android29 (2027-01-01, local only)
Whole-screen pinch exactly like Zeetures + live surface/insets binding, DPI/atlas caps, controller-unsupported non-fatal. Code 29, SHA-256 `4650c943…7c08`. Not pushed/released.

## android30 (2027-01-01) — 5-bug spec + layout architecture
Code 30, `0.18.0-android30`, 465,867,536 bytes, SHA-256
`e70de003766add4533cc226d12e4e05d8e917838c9f45510a6799a78033da378`.
Local APK first, same file then GitHub release; no Actions build.
Rollback android29 SHA `4650c943…7c08`. Cert `2fc59574…2208`.
- Touch: `dispatch_touch_mouse` in run.rs — CursorMoved (physical
  px; conrod/iced divide by scale_factor) before every synthetic
  MouseInput, Started/Moved/Ended/Cancelled; map pinch-cancel and
  bag long-press included. Controller unsupported non-fatal.
- Immersive: manifest cutout shortEdges; apply_immersive_fullscreen
  (FULLSCREEN|LAYOUT_IN_SCREEN|LAYOUT_INSET_DECOR|KEEP_SCREEN_ON)
  on start and every resume. Responsive scale unchanged (720
  logical height on S24 Ultra, safe-area bound).
- Keyboard: focus-driven show/hide (only on input tap), IME commit
  text/Enter/Backspace (incl. backspace-as-text) to conrod + iced.
- wgpu: formats unchanged; Fifo default, Mailbox selectable in
  Settings (presets no longer override); no VK_EXT_memory_budget /
  DRM extension assumptions (default thresholds None).
- Layout system (ui/responsive.rs): inventory_grid dynamic
  columns/slot (alone 11, half 7, trade 6; slot >=88u where width
  allows), diary_layout (nav/content/book/page/XP from frame),
  window/column/clamp helpers; Diary nav 64u, character values in
  fixed left-page column (no spine crossing); diagnostics debug!
  only. Layout tests 8/8 standalone (resolutions/scenes bounds;
  no emulator render claimed — phone screenshots are visual proof).
- Paths unchanged. Settled gestures/windows preserved; no
  D-pad/Jump/Attack/Roll/Interact buttons re-added.
- Verification: release builds 10m19s + 10m55s, 6 warnings;
  zipalign OK, apksigner v3 same cert, aapt2 code 30/min29/
  target34/arm64, Stored resources.arsc/.so/assets, 10 entries,
  no dex, exports present, 413 undefined symbols.

## android31 (test branch)
Fresh mobile design system in voxygen/src/ui/mobile.rs
(viewport tiers, 4dp spacing, type ramp, chrome tokens,
stack/row/grid solvers, diary geometry by allocation) —
remade differently from the android branch responsive
helpers, which are untouched. Code 31.

android32 (test): visibly new Veloren-themed presentation —
warm stone/gold/parchment tints over Veloren textures, inset
sheet windows (28u), 72%-width inventory sheet with larger
slots, horizontal diary section nav, proportional crafting
panes, warm chat sheet, gold touch buttons. Code 32.
