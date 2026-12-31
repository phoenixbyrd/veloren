#!/usr/bin/env bash
# Build, align, sign and verify the Veloren Android APK (pure NativeActivity).
#
# Usage:
#   ./build-apk.sh [path-to-libveloren_voxygen.so]
# Default .so: ../target/aarch64-linux-android/release/libveloren_voxygen.so
# Output:      ./veloren.apk next to this script (override: OUTPUT_APK=...)
#
# APK layout produced:
#   AndroidManifest.xml                      (package com.james.veloren)
#   resources.arsc                           Stored (aapt2 -0 arsc)
#   res/mipmap-*/ic_launcher.png             from ../assets/voxygen/logo.ico
#   lib/arm64-v8a/libveloren_voxygen.so      Stored + page-aligned
#                                            (extractNativeLibs=false, zipalign -p)
#   assets/veloren-assets.tar.gz             Stored (aapt2 -0 gz, no recompression)
#   (no classes.dex - android:hasCode="false", framework NativeActivity)
#
# Assets tarball: contents of ../assets/ at the tar root
# (voxygen/, common/, world/, server/, credits.ron), excluding test/.
# The Rust side should open the APK asset named exactly
# "veloren-assets.tar.gz" (AAssetManager_open) and extract it so those
# top-level dirs land where the asset loader expects them.
#
# Env overrides:
#   OUTPUT_APK=/path.apk     where to write the signed APK
#   ASSETS_TAR=/path.tar.gz  reuse this prebuilt tarball instead of tarring
#   REUSE_ASSETS=1           reuse build/veloren-assets.tar.gz if it exists
#   SKIP_ASSETS=1            tiny placeholder tarball (packaging tests only)
#   ALLOW_DUMMY_SO=1         accept an empty/non-ELF .so (packaging tests only)
#   BUILD_TOOLS=/path        default ~/android-sdk/build-tools/35.0.0
#   ANDROID_JAR=/path        default ~/android-sdk/platforms/android-34/android.jar
#   VELOREN_KEYSTORE_PASSWORD / VELOREN_KEY_PASSWORD
#                            signing passwords; if unset they are read from
#                            veloren-keystore.env (mode 600) next to this
#                            script, generating keystore + passwords on
#                            first run. Passwords are never printed and
#                            never passed on a command line (env: refs).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VELOREN_DIR="$(dirname "$SCRIPT_DIR")"
ASSETS_SRC="$VELOREN_DIR/assets"
BUILD_DIR="$SCRIPT_DIR/build"
OUTPUT_APK="${OUTPUT_APK:-$SCRIPT_DIR/veloren.apk}"
SO_PATH="${1:-$VELOREN_DIR/target/aarch64-linux-android/release/libveloren_voxygen.so}"
BUILD_TOOLS="${BUILD_TOOLS:-$HOME/android-sdk/build-tools/35.0.0}"
ANDROID_JAR="${ANDROID_JAR:-$HOME/android-sdk/platforms/android-34/android.jar}"
AAPT2="$BUILD_TOOLS/aapt2"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"
KEYSTORE="$SCRIPT_DIR/veloren.keystore"
KEYSTORE_ENV="$SCRIPT_DIR/veloren-keystore.env"
KEY_ALIAS="veloren"

log() { printf '\n==> %s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

# --- toolchain -------------------------------------------------------------
# apksigner/keytool need a JDK; it is not on PATH in this sandbox.
if [ -z "${JAVA_HOME:-}" ]; then
    for d in "$HOME"/jdk/*/; do
        if [ -x "${d}bin/java" ]; then JAVA_HOME="${d%/}"; break; fi
    done
fi
[ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/java" ] \
    || die "no JDK found (set JAVA_HOME)"
export JAVA_HOME
export PATH="$JAVA_HOME/bin:$PATH"
KEYTOOL="$JAVA_HOME/bin/keytool"

for tool in "$AAPT2" "$ZIPALIGN" "$APKSIGNER" "$KEYTOOL"; do
    [ -x "$tool" ] || die "missing tool: $tool"
done
[ -f "$ANDROID_JAR" ] || die "missing android.jar: $ANDROID_JAR"
command -v zip >/dev/null || die "missing zip (Info-ZIP)"
command -v python3 >/dev/null || die "missing python3"

# --- native library --------------------------------------------------------
[ -f "$SO_PATH" ] || die "native library not found: $SO_PATH (build it first, or pass its path as \$1)"
if [ "${ALLOW_DUMMY_SO:-0}" != "1" ]; then
    [ -s "$SO_PATH" ] || die "native library is empty: $SO_PATH (ALLOW_DUMMY_SO=1 for packaging tests)"
    # ELF magic + AArch64 e_machine (183 = 0xB7, little-endian at offset 18).
    python3 - "$SO_PATH" <<'PY' || die "native library is not an AArch64 ELF: $SO_PATH"
import struct, sys
with open(sys.argv[1], "rb") as f:
    head = f.read(20)
sys.exit(0 if head[:4] == b"\x7fELF" and struct.unpack("<H", head[18:20])[0] == 183 else 1)
PY
else
    echo "WARNING: ALLOW_DUMMY_SO=1 - skipping .so sanity checks (test APK only)"
fi
log "Native library: $SO_PATH ($(du -h "$SO_PATH" | cut -f1))"

mkdir -p "$BUILD_DIR" "$(dirname "$OUTPUT_APK")"

# --- launcher icons --------------------------------------------------------
# Source: the square 256x256 logo.ico shipped in the game assets
# (element/v_logo.png is 346x111, wrong shape for a launcher icon).
generate_icons() {
    python3 - "$ASSETS_SRC/voxygen/logo.ico" "$SCRIPT_DIR/res" <<'PY'
import os, sys
try:
    from PIL import Image
except ImportError:
    sys.exit(3)  # caller decides whether pre-generated icons suffice
src, res = sys.argv[1], sys.argv[2]
im = Image.open(src)
im.size = (256, 256)  # largest frame in the .ico
im = im.convert("RGBA")
for density, px in [("mdpi", 48), ("hdpi", 72), ("xhdpi", 96),
                    ("xxhdpi", 144), ("xxxhdpi", 192)]:
    d = os.path.join(res, f"mipmap-{density}")
    os.makedirs(d, exist_ok=True)
    im.resize((px, px), Image.LANCZOS).save(os.path.join(d, "ic_launcher.png"))
print("icons generated from", src)
PY
}
log "Launcher icons"
if ! generate_icons; then
    if [ -f "$SCRIPT_DIR/res/mipmap-xxxhdpi/ic_launcher.png" ]; then
        echo "WARNING: python3 PIL unavailable; using pre-generated res/mipmap-*/ic_launcher.png"
    else
        die "python3 PIL unavailable and no pre-generated icons in res/"
    fi
fi

# --- assets tarball --------------------------------------------------------
ASSETS_TAR_PATH="$BUILD_DIR/veloren-assets.tar.gz"
if [ -n "${ASSETS_TAR:-}" ]; then
    [ -f "$ASSETS_TAR" ] || die "ASSETS_TAR not found: $ASSETS_TAR"
    ASSETS_TAR_PATH="$ASSETS_TAR"
    log "Reusing prebuilt assets tarball: $ASSETS_TAR_PATH"
elif [ "${SKIP_ASSETS:-0}" = "1" ]; then
    echo "WARNING: SKIP_ASSETS=1 - placeholder assets (test APK only)"
    printf 'placeholder - real build packs ../veloren/assets here\n' \
        > "$BUILD_DIR/PLACEHOLDER.txt"
    tar -czf "$ASSETS_TAR_PATH" -C "$BUILD_DIR" PLACEHOLDER.txt
elif [ "${REUSE_ASSETS:-0}" = "1" ] && [ -f "$ASSETS_TAR_PATH" ]; then
    log "Reusing existing assets tarball (REUSE_ASSETS=1): $ASSETS_TAR_PATH"
else
    [ -d "$ASSETS_SRC" ] || die "assets dir not found: $ASSETS_SRC"
    log "Packing assets from $ASSETS_SRC (excluding test/, gzip -1)"
    # Deterministic-ish: sorted names, zero owners, fixed mtime, gzip -n.
    tar --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime='UTC 2020-01-01' \
        --exclude='./test' --exclude='./test/*' \
        -cf - -C "$ASSETS_SRC" . \
        | gzip -1 -n > "$ASSETS_TAR_PATH.tmp"
    mv "$ASSETS_TAR_PATH.tmp" "$ASSETS_TAR_PATH"
fi
echo "assets tarball: $ASSETS_TAR_PATH ($(du -h "$ASSETS_TAR_PATH" | cut -f1))"

# --- stage + link ----------------------------------------------------------
ASSETS_STAGE="$BUILD_DIR/assets-stage"
LIB_STAGE="$BUILD_DIR/apk-stage"
rm -rf "$ASSETS_STAGE" "$LIB_STAGE"
mkdir -p "$ASSETS_STAGE" "$LIB_STAGE/lib/arm64-v8a"
# Hardlink when possible so the ~400 MB tarball is not copied again.
ln -f "$ASSETS_TAR_PATH" "$ASSETS_STAGE/veloren-assets.tar.gz" 2>/dev/null \
    || cp "$ASSETS_TAR_PATH" "$ASSETS_STAGE/veloren-assets.tar.gz"
ln -f "$SO_PATH" "$LIB_STAGE/lib/arm64-v8a/libveloren_voxygen.so" 2>/dev/null \
    || cp "$SO_PATH" "$LIB_STAGE/lib/arm64-v8a/libveloren_voxygen.so"
# libveloren_voxygen.so NEEDEDs libc++_shared.so (shaderc/glslang C++);
# it is not a system library, so bundle the NDK copy beside it.
NDK_ROOT="${ANDROID_NDK_ROOT:-$HOME/android-sdk/ndk/28.2.13676358}"
CXX_SHARED="$NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so"
[ -f "$CXX_SHARED" ] || die "libc++_shared.so not found under NDK: $CXX_SHARED"
cp "$CXX_SHARED" "$LIB_STAGE/lib/arm64-v8a/libc++_shared.so"

log "aapt2 compile + link"
"$AAPT2" compile --dir "$SCRIPT_DIR/res" -o "$BUILD_DIR/compiled_res.zip"
# -0 gz: assets tarball stored, never recompressed. -0 arsc: resources.arsc
# stored (required for direct mmap). -0 png: icons stored (already compressed).
"$AAPT2" link \
    -o "$BUILD_DIR/unsigned.apk" \
    -I "$ANDROID_JAR" \
    --manifest "$SCRIPT_DIR/AndroidManifest.xml" \
    -A "$ASSETS_STAGE" \
    -0 gz -0 arsc -0 png \
    "$BUILD_DIR/compiled_res.zip"

# aapt2 has no lib/ input; add the .so stored (extractNativeLibs=false).
log "Adding native library (stored)"
( cd "$LIB_STAGE" && zip -0 -X -q "$BUILD_DIR/unsigned.apk" \
      lib/arm64-v8a/libveloren_voxygen.so \
      lib/arm64-v8a/libc++_shared.so )

log "zipalign (-p: page-align stored .so)"
"$ZIPALIGN" -f -p 4 "$BUILD_DIR/unsigned.apk" "$BUILD_DIR/aligned.apk"
"$ZIPALIGN" -c -v -p 4 "$BUILD_DIR/aligned.apk" | tail -n 3

# --- keystore --------------------------------------------------------------
if [ -z "${VELOREN_KEYSTORE_PASSWORD:-}" ] && [ -f "$KEYSTORE_ENV" ]; then
    # Own mode-600 file written by this script; safe to source.
    # shellcheck disable=SC1090
    . "$KEYSTORE_ENV"
fi
if [ ! -f "$KEYSTORE" ]; then
    if [ -z "${VELOREN_KEYSTORE_PASSWORD:-}" ]; then
        VELOREN_KEYSTORE_PASSWORD="$(openssl rand -base64 24 | tr -d '/+=' | head -c 32)"
        VELOREN_KEY_PASSWORD="$VELOREN_KEYSTORE_PASSWORD"
        ( umask 077
          printf "VELOREN_KEYSTORE_PASSWORD='%s'\nVELOREN_KEY_PASSWORD='%s'\n" \
              "$VELOREN_KEYSTORE_PASSWORD" "$VELOREN_KEY_PASSWORD" > "$KEYSTORE_ENV" )
        chmod 600 "$KEYSTORE_ENV"
        echo "generated signing passwords -> $KEYSTORE_ENV (mode 600)"
    fi
    : "${VELOREN_KEY_PASSWORD:=$VELOREN_KEYSTORE_PASSWORD}"
    export VELOREN_KEYSTORE_PASSWORD VELOREN_KEY_PASSWORD
    log "Generating keystore $KEYSTORE (alias $KEY_ALIAS)"
    "$KEYTOOL" -genkeypair -keystore "$KEYSTORE" -alias "$KEY_ALIAS" \
        -keyalg RSA -keysize 4096 -validity 10000 -storetype PKCS12 \
        -dname "CN=Veloren Android, O=James, C=US" \
        -storepass:env VELOREN_KEYSTORE_PASSWORD \
        -keypass:env VELOREN_KEY_PASSWORD
fi
[ -n "${VELOREN_KEYSTORE_PASSWORD:-}" ] \
    || die "keystore exists but no password: set VELOREN_KEYSTORE_PASSWORD or restore $KEYSTORE_ENV"
: "${VELOREN_KEY_PASSWORD:=$VELOREN_KEYSTORE_PASSWORD}"
export VELOREN_KEYSTORE_PASSWORD VELOREN_KEY_PASSWORD

# --- sign ------------------------------------------------------------------
log "Signing -> $OUTPUT_APK"
"$APKSIGNER" sign \
    --ks "$KEYSTORE" --ks-key-alias "$KEY_ALIAS" \
    --ks-pass env:VELOREN_KEYSTORE_PASSWORD \
    --key-pass env:VELOREN_KEY_PASSWORD \
    --v1-signing-enabled false \
    --v2-signing-enabled true \
    --v3-signing-enabled true \
    --v4-signing-enabled false \
    --out "$OUTPUT_APK" "$BUILD_DIR/aligned.apk"

# --- verify ----------------------------------------------------------------
log "Verify: zipalign"
"$ZIPALIGN" -c -v -p 4 "$OUTPUT_APK" | tail -n 3

log "Verify: apksigner"
"$APKSIGNER" verify --verbose --print-certs "$OUTPUT_APK"

log "Verify: badging"
"$AAPT2" dump badging "$OUTPUT_APK"

log "Verify: stored entries (resources.arsc, .so, assets tarball)"
unzip -v "$OUTPUT_APK" resources.arsc
python3 - "$OUTPUT_APK" <<'PY'
import sys, zipfile
must_store = ["resources.arsc",
              "lib/arm64-v8a/libveloren_voxygen.so",
              "lib/arm64-v8a/libc++_shared.so",
              "assets/veloren-assets.tar.gz"]
with zipfile.ZipFile(sys.argv[1]) as z:
    names = z.namelist()
    for name in must_store:
        if name not in names:
            sys.exit(f"MISSING from APK: {name}")
        info = z.getinfo(name)
        if info.compress_type != zipfile.ZIP_STORED:
            sys.exit(f"NOT STORED (compress_type={info.compress_type}): {name}")
        print(f"Stored OK: {name} ({info.file_size} bytes)")
    if any(n.endswith(".dex") for n in names):
        sys.exit("unexpected classes.dex in a hasCode=false APK")
    print("No classes.dex (hasCode=false) OK")
    print(f"{len(names)} entries total")
PY

log "Done: $OUTPUT_APK ($(du -h "$OUTPUT_APK" | cut -f1))"
sha256sum "$OUTPUT_APK"
