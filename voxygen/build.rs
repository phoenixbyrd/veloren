#[cfg(windows)]
fn main() {
    //Set executable logo with winres here:
    let mut res = winres::WindowsResource::new();
    res.set_icon("../assets/voxygen/logo.ico");
    res.compile().expect("failed to build executable logo.");
}

#[cfg(not(windows))]
fn main() {
    // Android: native deps (shaderc) need the NDK C++ runtime.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        if let Ok(ndk) = std::env::var("ANDROID_NDK_HOME")
            .or_else(|_| std::env::var("ANDROID_NDK_ROOT"))
        {
            println!(
                "cargo:rustc-link-search=native={ndk}/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/aarch64-linux-android"
            );
        }
        println!("cargo:rustc-link-arg=-Wl,--no-as-needed");
        println!("cargo:rustc-link-arg=-lc++_shared");
    }
}
