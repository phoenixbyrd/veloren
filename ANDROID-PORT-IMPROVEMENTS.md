# Android port improvements — android6

This note documents the Android-only touch HUD and GitHub Actions build added
on the `android` branch. The desktop controls and desktop UI paths are not
changed by this work.

## Touch controls

The previous Android overlay exposed a large collection of small buttons at
once. The revised layout uses a compact hierarchy:

- **Left thumb:** floating movement joystick, with analog walk/run speed.
- **Right thumb:** drag anywhere in the open right-side play area to look.
  Two look fingers retain pinch-to-zoom.
- **Primary action cluster:** Attack, Jump, Skill, Dodge, and Interact.
- **Top utility row:** Menu, Chat, Map, Bag, and More/Close.
- **More panel:** 44 secondary actions are split into four pages of 11,
  displayed in a 4-column grid with a dedicated Next control. Sneak and Glide
  are available here rather than occupying permanent screen space.
- **Existing skill bar:** its touch hit targets remain invisible overlays, so
  the game's existing skill bar remains the source of truth.
- **Death and text-entry states:** the existing Respawn-only and chat-typing
  routing rules are preserved.

All controls still emit the existing `GameInput`, `AnalogGameInput`, and
window events. This is a layout and discoverability redesign, not a parallel
combat/input implementation.

Regression tests cover the five primary actions, the four secondary pages,
screen bounds, and a clear central play area.

## Assets and install size

The full game asset archive remains bundled in the APK and extracted on first
launch. This change does **not** introduce streaming assets, asset downloads,
asset reductions, or placeholder content. The existing large install and
first-run extraction are intentional.

## Android lifecycle safety

Surface recreation now validates the recreated surface before resuming
rendering. If Android returns a zero-sized window, surface creation fails, or
the new surface no longer supports the pipeline format, rendering stays
suspended instead of attempting to render against an invalid swapchain. A
later Android resume can retry.

## GitHub Actions APK builds

Workflow: `.github/workflows/android-apk.yml`

- Runs on pushes to `android` and supports manual `workflow_dispatch`.
- Builds the ARM64 `libveloren_voxygen.so` using the repository's pinned
  `nightly-2026-06-13` toolchain, Android API 29 target, and NDK
  `28.2.13676358`.
- Packages the full asset archive using `android/build-apk.sh`.
- Runs zip alignment, APK signature, badging, and stored-entry checks from
  the existing packaging script.
- Uploads `veloren-android-arm64.apk` and `SHA256SUMS.txt` as a 30-day
  Actions artifact.

### Stable APK signing

For APKs to install as updates over one another, CI must use the same signing
key each time. Configure these repository Actions secrets:

- `VELOREN_ANDROID_KEYSTORE_BASE64`: base64-encoded PKCS#12 keystore file.
- `VELOREN_ANDROID_KEYSTORE_PASSWORD`: keystore password.
- `VELOREN_ANDROID_KEY_PASSWORD`: optional private-key password; if omitted,
  the keystore password is used.

If the stable keystore secrets are not configured, the packaging script
creates a temporary signing key for that CI run. Such an APK is suitable for
testing, but a later build will have a different signing identity and Android
will not install it as an in-place update. Preserve the keystore securely;
never commit it to the repository.
