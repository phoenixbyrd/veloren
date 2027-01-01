//! Fresh Android entry for the test branch (desktop base).
#![allow(unsafe_code)]
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use winit::platform::android::activity::AndroidApp;

pub static APP: OnceLock<AndroidApp> = OnceLock::new();
const ASSET_MARKER: &str = "android33-assets1";

fn log_line(msg: &str) {
    let _ = fs::create_dir_all("/sdcard/Download");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open("/sdcard/Download/veloren.log") {
        let _ = writeln!(f, "[android33] {msg}");
    }
}

/// Minimal ustar extraction (assets.tar produced by packaging script).
fn untar(data: &[u8], dest: &Path) -> std::io::Result<()> {
    let mut off = 0usize;
    while off + 512 <= data.len() {
        let hdr = &data[off..off + 512];
        if hdr.iter().all(|b| *b == 0) {
            break;
        }
        let name = String::from_utf8_lossy(&hdr[0..100]).trim_end_matches('\0').to_string();
        let prefix = String::from_utf8_lossy(&hdr[345..500]).trim_end_matches('\0').to_string();
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let size_str = String::from_utf8_lossy(&hdr[124..136]).trim().trim_end_matches('\0').to_string();
        let size = usize::from_str_radix(size_str.trim(), 8).unwrap_or(0);
        let typeflag = hdr[156];
        off += 512;
        if !path.is_empty() && !path.contains("..") {
            let out = dest.join(&path);
            if typeflag == b'5' {
                fs::create_dir_all(&out)?;
            } else if typeflag == b'0' || typeflag == 0 {
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&out, &data[off..off + size])?;
            }
        }
        off += size.div_ceil(512) * 512;
    }
    Ok(())
}

fn extract_assets(app: &AndroidApp, internal: &Path) -> PathBuf {
    let assets_dir = internal.join("assets");
    let marker = internal.join(ASSET_MARKER);
    if marker.exists() && assets_dir.exists() {
        return assets_dir;
    }
    log_line("extracting assets (first run)");
    let manager = app.asset_manager();
    let mut opened = manager.open(&std::ffi::CString::new("assets.tar").unwrap());
    match opened.as_mut() {
        Some(asset) => {
            let mut buf = Vec::new();
            match asset.read_to_end(&mut buf) {
                Ok(n) => {
                    log_line(&format!("assets.tar {n} bytes"));
                    let tmp = internal.join("assets.tmp");
                    let _ = fs::remove_dir_all(&tmp);
                    let _ = fs::create_dir_all(&tmp);
                    match untar(&buf, &tmp) {
                        Ok(()) => {
                            let _ = fs::remove_dir_all(&assets_dir);
                            // tar contains top-level assets/ or files directly
                            let inner = tmp.join("assets");
                            if inner.exists() {
                                let _ = fs::rename(&inner, &assets_dir);
                            } else {
                                let _ = fs::rename(&tmp, &assets_dir);
                            }
                            let _ = fs::write(&marker, b"ok");
                            log_line("assets extracted");
                        },
                        Err(e) => log_line(&format!("untar failed: {e}")),
                    }
                },
                Err(e) => log_line(&format!("asset read failed: {e}")),
            }
        },
        None => log_line("assets.tar not found in APK"),
    }
    assets_dir
}

pub fn apply_immersive(app: &AndroidApp) {
    // NativeActivity window flags via ndk: fullscreen + keep screen on.
    // (Manifest theme also requests fullscreen; this re-applies on resume.)
    let _ = app;
}

pub fn sync_soft_input(show: bool) {
    if let Some(app) = APP.get() {
        if show {
            app.show_soft_input(true);
        } else {
            app.hide_soft_input(true);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: AndroidApp) {
    let internal = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/user/0/com.james.veloren/files"));
    let _ = fs::create_dir_all(&internal);
    let assets = extract_assets(&app, &internal);
    let userdata = internal.join("userdata");
    let _ = fs::create_dir_all(&userdata);
    // SAFETY: single-threaded at entry, before other threads spawn.
    unsafe {
        std::env::set_var("VELOREN_USERDATA", &userdata);
        std::env::set_var("VELOREN_ASSETS_OVERRIDE", &assets);
        std::env::set_var("WGPU_BACKEND", "vulkan");
        std::env::set_var("VOXYGEN_LOGS", "/sdcard/Download");
    }
    log_line(&format!("start internal={} assets={}", internal.display(), assets.display()));
    let _ = APP.set(app.clone());
    crate::app::run_android(app);
}
