#!/usr/bin/env bash
# Fresh Android packaging for Veloren (test-fresh branch).
#
# Takes an already-built arm64 libveloren_voxygen.so, packs the repo's
# assets/ tree as assets/assets.tar inside the APK, bundles the NDK's
# libc++_shared.so, links resources with aapt2, stores every added entry
# uncompressed (required for extractNativeLibs=false), page-aligns with
# zipalign, signs with apksigner, and verifies the result.
#
# Usage:
#   android/build-apk.sh <path-to-libveloren_voxygen.so> [output.apk]
#   VELOREN_SO=<path> android/build-apk.sh
#
# Environment overrides:
#   VELOREN_SO          built .so path (alternative to $1)
#   VELOREN_APK_OUT     output APK path (alternative to $2)
#   ANDROID_HOME / ANDROID_SDK_ROOT   SDK root (default: ~/android-sdk)
#   ANDROID_NDK_HOME / NDK_HOME       NDK root (default: newest under SDK)
#   BUILD_TOOLS_VERSION build-tools version (default: 34.0.0, else newest)
#   VELOREN_KEYSTORE    keystore path
#                       (default: ~/workspace/veloren-android-port/android/veloren.keystore)
#   VELOREN_KEYSTORE_ENV  env file with VELOREN_KEYSTORE_PASSWORD /
#                       VELOREN_KEY_PASSWORD (default: veloren-keystore.env
#                       next to the keystore). Values are never printed.
#   VELOREN_KEY_ALIAS   key alias (default: unset; apksigner then uses the
#                       keystore's single key entry)
#   KEEP_BUILD=1        keep intermediates under android/build/
#
# This script does not build Rust. See ANDROID.md for how the .so is built
# and for the runtime contract (NativeActivity entry point, assets.tar
# extraction) the native side must satisfy.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BUILD_DIR="$SCRIPT_DIR/build"
STAGE_DIR="$BUILD_DIR/stage"

VERSION_NAME="0.18.0-android34"
LIB_NAME="libveloren_voxygen.so"
ABI="arm64-v8a"

log() { printf '[build-apk] %s\n' "$*"; }
die() { printf '[build-apk] ERROR: %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------- inputs
SO_PATH="${1:-${VELOREN_SO:-}}"
[ -n "$SO_PATH" ] || die "no .so given: pass it as \$1 or set VELOREN_SO"
[ -f "$SO_PATH" ] || die ".so not found: $SO_PATH"
SO_PATH="$(cd "$(dirname "$SO_PATH")" && pwd)/$(basename "$SO_PATH")"
if [ "$(basename "$SO_PATH")" != "$LIB_NAME" ]; then
    log "note: input is $(basename "$SO_PATH"); it will be packaged as $LIB_NAME (manifest lib_name=veloren_voxygen)"
fi
# Refuse an obviously wrong-architecture library before packaging it.
if command -v file >/dev/null 2>&1; then
    SO_FILE_DESC="$(file -b "$SO_PATH")"
    case "$SO_FILE_DESC" in
        *aarch64*|*ARM64*|*"ARM aarch64"*) ;;
        *) die ".so does not look like an aarch64 ELF: $SO_FILE_DESC" ;;
    esac
fi
# NativeActivity needs ANativeActivity_onCreate exported by the library
# (provided by winit's android-activity backend). Warn, don't fail: the
# symbol check is a packaging sanity check, not a build gate.
if command -v nm >/dev/null 2>&1; then
    if ! nm -D --defined-only "$SO_PATH" 2>/dev/null | grep -q ' ANativeActivity_onCreate$'; then
        log "WARNING: $LIB_NAME does not export ANativeActivity_onCreate; NativeActivity will fail to start it"
    fi
fi

OUT_APK="${2:-${VELOREN_APK_OUT:-$BUILD_DIR/veloren-$VERSION_NAME.apk}}"
mkdir -p "$(dirname "$OUT_APK")"
OUT_APK="$(cd "$(dirname "$OUT_APK")" && pwd)/$(basename "$OUT_APK")"

for tool in tar zip unzip sha256sum; do
    command -v "$tool" >/dev/null 2>&1 || die "required tool not on PATH: $tool"
done
[ -d "$ROOT_DIR/assets" ] || die "assets/ tree not found at $ROOT_DIR/assets"

# ---------------------------------------------------------------- SDK/NDK
SDK_ROOT="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/android-sdk}}"
[ -d "$SDK_ROOT" ] || die "Android SDK not found at $SDK_ROOT (set ANDROID_HOME)"

BT_VERSION="${BUILD_TOOLS_VERSION:-34.0.0}"
if [ ! -x "$SDK_ROOT/build-tools/$BT_VERSION/aapt2" ]; then
    BT_VERSION="$(ls "$SDK_ROOT/build-tools" 2>/dev/null | sort -V | tail -n 1)"
fi
BUILD_TOOLS="$SDK_ROOT/build-tools/$BT_VERSION"
for tool in aapt2 zipalign apksigner; do
    [ -x "$BUILD_TOOLS/$tool" ] || die "$tool not found in $BUILD_TOOLS"
done
ANDROID_JAR="$SDK_ROOT/platforms/android-34/android.jar"
[ -f "$ANDROID_JAR" ] || die "android-34 platform not found: $ANDROID_JAR"
log "SDK: $SDK_ROOT (build-tools $BT_VERSION)"

NDK_ROOT="${ANDROID_NDK_HOME:-${NDK_HOME:-}}"
if [ -z "$NDK_ROOT" ]; then
    NDK_ROOT="$(ls -d "$SDK_ROOT"/ndk/* 2>/dev/null | sort -V | tail -n 1 || true)"
fi
[ -n "$NDK_ROOT" ] && [ -d "$NDK_ROOT" ] || die "Android NDK not found (set ANDROID_NDK_HOME)"
case "$(uname -s)" in
    Linux)  HOST_TAG="linux-x86_64" ;;
    Darwin) HOST_TAG="darwin-x86_64" ;;
    *)      die "unsupported build host: $(uname -s)" ;;
esac
LIBCXX="$NDK_ROOT/toolchains/llvm/prebuilt/$HOST_TAG/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so"
[ -f "$LIBCXX" ] || die "libc++_shared.so not found in NDK: $LIBCXX"
log "NDK: $NDK_ROOT"

# apksigner is a Java program and execs `java` from PATH; make sure a JDK
# is reachable there even if only JAVA_HOME (or ~/jdk) is configured.
if ! command -v java >/dev/null 2>&1; then
    if [ -z "${JAVA_HOME:-}" ]; then
        for cand in "$HOME"/jdk/*/; do
            if [ -x "${cand}bin/java" ]; then
                JAVA_HOME="${cand%/}"
                break
            fi
        done
    fi
    if [ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/java" ]; then
        export JAVA_HOME
        PATH="$JAVA_HOME/bin:$PATH"
        export PATH
    fi
fi
command -v java >/dev/null 2>&1 || die "java not found on PATH or under ~/jdk (apksigner needs it)"

# ---------------------------------------------------------------- signing
# Same keystore as the existing install, so the APK installs over it.
# Passwords come from the env file next to the keystore and are passed to
# apksigner via env: references; they are never echoed or put on a
# command line.
KEYSTORE="${VELOREN_KEYSTORE:-$HOME/workspace/veloren-android-port/android/veloren.keystore}"
KEYSTORE_ENV="${VELOREN_KEYSTORE_ENV:-$(dirname "$KEYSTORE")/veloren-keystore.env}"
[ -f "$KEYSTORE" ] || die "keystore not found: $KEYSTORE (set VELOREN_KEYSTORE)"
if [ -z "${VELOREN_KEYSTORE_PASSWORD:-}" ] || [ -z "${VELOREN_KEY_PASSWORD:-}" ]; then
    [ -f "$KEYSTORE_ENV" ] || die "keystore env file not found: $KEYSTORE_ENV"
    set -a
    # shellcheck disable=SC1090
    . "$KEYSTORE_ENV"
    set +a
fi
[ -n "${VELOREN_KEYSTORE_PASSWORD:-}" ] || die "VELOREN_KEYSTORE_PASSWORD is not set"
[ -n "${VELOREN_KEY_PASSWORD:-}" ] || die "VELOREN_KEY_PASSWORD is not set"
export VELOREN_KEYSTORE_PASSWORD VELOREN_KEY_PASSWORD

# ---------------------------------------------------------------- build
rm -rf "$BUILD_DIR"
mkdir -p "$STAGE_DIR/lib/$ABI" "$STAGE_DIR/assets"

log "packing assets/ -> assets.tar (uncompressed tar; stored in APK)"
# Deterministic tar: sorted names, zeroed ownership/mtimes. The tar holds a
# top-level assets/ directory; the runtime extracts it into the app's files
# dir on first run / version change (see ANDROID.md).
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='@0' \
    -cf "$STAGE_DIR/assets/assets.tar" -C "$ROOT_DIR" assets

cp "$SO_PATH" "$STAGE_DIR/lib/$ABI/$LIB_NAME"
cp "$LIBCXX" "$STAGE_DIR/lib/$ABI/libc++_shared.so"

log "compiling resources with aapt2"
"$BUILD_TOOLS/aapt2" compile --dir "$SCRIPT_DIR/res" -o "$BUILD_DIR/res.zip"

log "linking APK with aapt2"
"$BUILD_TOOLS/aapt2" link \
    -I "$ANDROID_JAR" \
    --manifest "$SCRIPT_DIR/AndroidManifest.xml" \
    -o "$BUILD_DIR/base.apk" \
    "$BUILD_DIR/res.zip"

log "adding native libs + assets.tar (stored, no compression)"
cp "$BUILD_DIR/base.apk" "$BUILD_DIR/unsigned.apk"
# -0 store, -X strip extra fields. Stored entries are required so the
# native libs can be loaded straight from the APK (extractNativeLibs=false)
# and assets.tar can be streamed out without an inflate step.
(cd "$STAGE_DIR" && zip -0 -X -q "$BUILD_DIR/unsigned.apk" \
    "lib/$ABI/$LIB_NAME" \
    "lib/$ABI/libc++_shared.so" \
    "assets/assets.tar")

log "zipalign (page-aligning native libs)"
"$BUILD_TOOLS/zipalign" -f -p 4 "$BUILD_DIR/unsigned.apk" "$BUILD_DIR/aligned.apk"

log "signing with apksigner"
SIGN_ARGS=(
    sign
    --ks "$KEYSTORE"
    --ks-pass env:VELOREN_KEYSTORE_PASSWORD
    --key-pass env:VELOREN_KEY_PASSWORD
    --v1-signing-enabled false
    --v2-signing-enabled true
    --v3-signing-enabled true
    --v4-signing-enabled false
    --out "$OUT_APK"
)
if [ -n "${VELOREN_KEY_ALIAS:-}" ]; then
    SIGN_ARGS+=(--ks-key-alias "$VELOREN_KEY_ALIAS")
fi
"$BUILD_TOOLS/apksigner" "${SIGN_ARGS[@]}" "$BUILD_DIR/aligned.apk"

# ---------------------------------------------------------------- verify
log "verifying signature"
"$BUILD_TOOLS/apksigner" verify --verbose --print-certs "$OUT_APK"

log "verifying alignment"
"$BUILD_TOOLS/zipalign" -c -p 4 "$OUT_APK"

log "verifying package contents"
APK_LISTING="$(unzip -l "$OUT_APK")"
for entry in \
    "AndroidManifest.xml" \
    "resources.arsc" \
    "lib/$ABI/$LIB_NAME" \
    "lib/$ABI/libc++_shared.so" \
    "assets/assets.tar"
do
    printf '%s\n' "$APK_LISTING" | grep -q " $entry\$" \
        || die "APK is missing entry: $entry"
done
"$BUILD_TOOLS/aapt2" dump badging "$OUT_APK" | head -n 5

log "done: $OUT_APK"
ls -lh "$OUT_APK"
sha256sum "$OUT_APK"

if [ "${KEEP_BUILD:-0}" != "1" ]; then
    # Intermediates include a second full copy of assets.tar; drop them
    # unless asked to keep them. Never delete the output APK itself.
    rm -rf "$STAGE_DIR" "$BUILD_DIR/res.zip" "$BUILD_DIR/base.apk" \
        "$BUILD_DIR/unsigned.apk" "$BUILD_DIR/aligned.apk"
fi
