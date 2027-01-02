# Veloren on Android — fresh packaging (test-fresh)

Fresh Android packaging written from the desktop base (`584be0cc`), without
reading or copying the existing android branch. This directory is packaging
only: it does not build Rust and does not change game code.

## Contents

| File | Purpose |
|---|---|
| `AndroidManifest.xml` | `com.james.veloren`, versionCode 34, versionName `0.18.0-android34`, minSdk 29, targetSdk 34 |
| `res/values/themes.xml` | Fullscreen no-title theme, black window, `shortEdges` cutout |
| `res/mipmap-*/ic_launcher.png` | Launcher icons (48–192 px) rendered from `assets/voxygen/logo.ico`'s 256 px frame |
| `build-apk.sh` | Packs assets, links, aligns, signs, verifies the APK |

## How the APK is assembled

```
android/build-apk.sh <path-to-libveloren_voxygen.so> [output.apk]
# or: VELOREN_SO=<path> android/build-apk.sh
```

1. `assets/` is packed into an uncompressed, deterministic tar
   (top-level `assets/` directory inside the tar).
2. `aapt2 compile` + `aapt2 link` build the manifest/resources APK against
   the android-34 platform.
3. Three entries are added **stored** (zip `-0`, no compression):
   `lib/arm64-v8a/libveloren_voxygen.so`,
   `lib/arm64-v8a/libc++_shared.so` (from the NDK sysroot), and
   `assets/assets.tar`.
4. `zipalign -f -p 4` page-aligns the native libraries, which together with
   stored entries and `extractNativeLibs="false"` lets Android load the
   `.so` files directly from the APK without extracting them.
5. `apksigner` signs with v2+v3 (no v1/v4) using the existing keystore at
   `~/workspace/veloren-android-port/android/veloren.keystore`, passwords
   read from `veloren-keystore.env` beside it and passed via `env:`
   references — never printed, never on a command line. Same key as the
   current install, so the APK installs over it. `VELOREN_KEY_ALIAS` can
   pin the alias; unset, apksigner uses the keystore's single key.
6. Verification: `apksigner verify --verbose --print-certs`,
   `zipalign -c -p 4`, presence check for the five required entries,
   `aapt2 dump badging`, size + SHA-256 printed.

SDK/NDK/build-tools are auto-detected (`~/android-sdk`, build-tools 34.0.0
preferred, newest NDK) and overridable via `ANDROID_HOME`,
`ANDROID_NDK_HOME`, `BUILD_TOOLS_VERSION`. Intermediates land in
`android/build/` and are deleted afterwards unless `KEEP_BUILD=1`
(they contain a second full copy of the assets tar).

## Runtime contract (native side must provide)

Packaging alone does not make the desktop code run on Android. The `.so`
handed to `build-apk.sh` must satisfy:

- **Entry point.** The activity is `android.app.NativeActivity` with
  `android.app.lib_name=veloren_voxygen`, so the library must export
  `ANativeActivity_onCreate` (winit's android-activity backend does this).
  The script warns if the symbol is missing. `voxygen` already builds as a
  `cdylib`, which yields `libveloren_voxygen.so` for
  `aarch64-linux-android`.
- **Assets.** The game cannot read `assets/` from the APK directly. On
  first run (and whenever versionCode changes) the native side must stream
  `assets/assets.tar` out of the APK (via `AAssetManager`), extract it into
  the app's internal files dir, and point the game's asset loading at the
  extracted `assets/` tree. Extraction must be atomic enough that a killed
  first run re-extracts instead of using a half-written tree (extract to a
  temp dir, rename, stamp with versionCode).
- **Immersive mode.** The theme starts the window fullscreen and draws into
  the cutout (`shortEdges`), but hiding the navigation bar and re-hiding it
  after an edge swipe is a runtime call
  (`WindowInsetsController` / `systemUiVisibility`) the native side owns.
- **Orientation/config.** `sensorLandscape`; rotation, resize, keyboard,
  density and uiMode changes are delivered via `configChanges` instead of
  recreating the activity, so the native side must handle surface resize.
- **Writable data.** Saves/config belong in the internal files dir (or
  app-specific external dir), never next to the APK. No storage permission
  is requested.
- **Network.** `INTERNET` + `ACCESS_NETWORK_STATE` for multiplayer;
  `WAKE_LOCK` so the CPU does not sleep mid-game. No other permissions.

## Audit notes / known gaps

- **arm64 only.** No `armeabi-v7a`/`x86_64` library is packaged; 32-bit and
  emulator-x86 devices cannot install. Deliberate: the target phone is
  arm64, and each extra ABI would add a full game library to the APK.
- **APK size.** `assets/` is ~483 MB and both the tar and its zip entry are
  stored uncompressed, so the APK is roughly that size plus the game
  library. Stored entries are what make `extractNativeLibs=false` and
  streaming extraction work; compressing `assets.tar` (gzip inside a stored
  entry) would shrink the download at the cost of CPU during first-run
  extraction. Not done here — a product decision, not a packaging default.
- **No Java/Kotlin code** (`hasCode="false"`). Anything needing the Android
  framework beyond NativeActivity (notifications, file pickers, billing)
  would require adding a small Java/Kotlin layer and a dex build step.
- **No adaptive icon.** Legacy mipmap PNGs only; launchers that mask icons
  will crop/scale them. An adaptive icon needs a foreground/background pair
  designed for the safe zone, which the square logo is not.
- **No `<uses-feature>` declarations.** Vulkan/OpenGL ES are not declared,
  so the APK installs on devices whose GPU the renderer may not support;
  the renderer must fail gracefully there. Declaring
  `android.hardware.vulkan.level` would filter installs instead.
- **targetSdk 34 behaviours to expect:** exact-alarm/notification rules do
  not apply (none used); per-app language and predictive back are opt-in
  and not enabled; the back button goes to the native activity.
- **Backup/data-extraction rules** are the platform defaults (cloud backup
  of app data allowed). If saves should be excluded or included explicitly,
  add `android:dataExtractionRules` / `fullBackupContent`.
- **Signing continuity** depends on the keystore outside this repo
  (`~/workspace/veloren-android-port/android/`). It is intentionally not
  copied into the worktree; losing it means future builds cannot install
  over existing ones.
- **Unverified here:** no Rust was built and no APK was signed in this
  pass, so first real build must confirm the `.so` exports
  `ANativeActivity_onCreate`, links `libc++_shared.so` (or doesn't need
  it), and that the extracted-assets path matches what the game opens.
