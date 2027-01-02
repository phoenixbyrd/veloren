//! Fresh Android entry for the test branch (desktop base).
#![allow(unsafe_code)]
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use winit::platform::android::activity::AndroidApp;

pub static APP: OnceLock<AndroidApp> = OnceLock::new();
const ASSET_MARKER: &str = "android34-assets1";

fn log_line(msg: &str) {
    let _ = fs::create_dir_all("/sdcard/Download");
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/sdcard/Download/veloren.log")
    {
        let _ = writeln!(f, "[android34] {msg}");
        let _ = f.flush();
    }
}

fn install_panic_logger() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_line(&format!("PANIC: {info}"));
        prev(info);
    }));
}

/// Streaming ustar extraction (assets.tar produced by packaging script).
/// Never holds the whole ~486 MB tar in memory: headers and file bodies are
/// copied in chunks, so first-run extraction cannot OOM the process.
fn untar_stream<R: Read>(reader: &mut R, dest: &Path) -> io::Result<u64> {
    let mut files = 0u64;
    let mut hdr = [0u8; 512];
    loop {
        match reader.read_exact(&mut hdr) {
            Ok(()) => {},
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
        if hdr.iter().all(|b| *b == 0) {
            break;
        }
        let name = String::from_utf8_lossy(&hdr[0..100])
            .trim_end_matches('\0')
            .to_string();
        let prefix = String::from_utf8_lossy(&hdr[345..500])
            .trim_end_matches('\0')
            .to_string();
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let size_str = String::from_utf8_lossy(&hdr[124..136])
            .trim()
            .trim_end_matches('\0')
            .to_string();
        let size = u64::from_str_radix(size_str.trim(), 8).unwrap_or(0);
        let typeflag = hdr[156];
        let padded = size.div_ceil(512) * 512;
        let mut body = reader.by_ref().take(padded);
        if !path.is_empty() && !path.contains("..") {
            let out = dest.join(&path);
            if typeflag == b'5' {
                fs::create_dir_all(&out)?;
                io::copy(&mut body, &mut io::sink())?;
            } else if typeflag == b'0' || typeflag == 0 {
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut file = fs::File::create(&out)?;
                let mut limited = body.by_ref().take(size);
                io::copy(&mut limited, &mut file)?;
                // Drain padding (and any shortfall) to the next header.
                io::copy(&mut body, &mut io::sink())?;
                files += 1;
            } else {
                io::copy(&mut body, &mut io::sink())?;
            }
        } else {
            io::copy(&mut body, &mut io::sink())?;
        }
    }
    Ok(files)
}

fn extract_assets(app: &AndroidApp, internal: &Path) -> PathBuf {
    let assets_dir = internal.join("assets");
    let marker = internal.join(ASSET_MARKER);
    if marker.exists() && assets_dir.join("common/canary.canary").exists() {
        log_line("assets already extracted, skipping");
        return assets_dir;
    }
    log_line("extracting assets (first run, streaming)");
    let manager = app.asset_manager();
    let mut opened = manager.open(&std::ffi::CString::new("assets.tar").unwrap());
    match opened.as_mut() {
        Some(asset) => {
            let tmp = internal.join("assets.tmp");
            let _ = fs::remove_dir_all(&tmp);
            let _ = fs::create_dir_all(&tmp);
            match untar_stream(asset, &tmp) {
                Ok(files) => {
                    let _ = fs::remove_dir_all(&assets_dir);
                    // tar contains top-level assets/ or files directly
                    let inner = tmp.join("assets");
                    let renamed = if inner.exists() {
                        fs::rename(&inner, &assets_dir)
                    } else {
                        fs::rename(&tmp, &assets_dir)
                    };
                    match renamed {
                        Ok(()) => {
                            let _ = fs::write(&marker, b"ok");
                            log_line(&format!("assets extracted files={files}"));
                        },
                        Err(e) => log_line(&format!("assets rename failed: {e}")),
                    }
                },
                Err(e) => log_line(&format!("untar failed: {e}")),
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
    // Log before anything that can fail, so a startup crash always leaves
    // evidence in Download/veloren.log.
    log_line("android_main start");
    install_panic_logger();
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
        // ASSETS_PATH (common/assets) reads VELOREN_ASSETS; the
        // VELOREN_ASSETS_OVERRIDE var is only an overlay on top of a
        // default assets dir that does not exist on Android, and setting
        // only the override panicked with "Asset directory not found"
        // (android33 startup crash).
        std::env::set_var("VELOREN_ASSETS", &assets);
        std::env::remove_var("VELOREN_ASSETS_OVERRIDE");
        std::env::set_var("WGPU_BACKEND", "vulkan");
        std::env::set_var("VOXYGEN_LOGS", "/sdcard/Download");
    }
    log_line(&format!(
        "start internal={} assets={}",
        internal.display(),
        assets.display()
    ));
    let _ = APP.set(app.clone());
    crate::app::run_android(app);
}
