//! Application entry shared by desktop and Android. GlobalState is built
//! lazily on first `Resumed` (required on Android, harmless on desktop).
use crate::{
    GlobalState, audio::AudioFrontend, cli, panic_handler, profile::Profile, run,
    scene::terrain::SpriteRenderContext,
    settings::{AudioOutput, Settings, get_fps},
    window::Window,
};
use chrono::Utc;
use common::clock::Clock;
use i18n::LocalizationHandle;
#[cfg(feature = "singleplayer")]
use crate::singleplayer::SingleplayerState;
use std::{path::PathBuf, sync::Arc};
use tracing::{info, warn};
#[cfg(feature = "egui-ui")]
use crate::ui::egui::EguiState;

pub fn run_desktop() {
    let event_loop = winit::event_loop::EventLoop::new().unwrap();
    run::run(event_loop);
}

#[cfg(target_os = "android")]
pub fn run_android(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let event_loop = winit::event_loop::EventLoop::builder()
        .with_android_app(app)
        .build()
        .unwrap();
    run::run(event_loop);
}

pub fn build_global_state(
    active: &winit::event_loop::ActiveEventLoop,
) -> GlobalState {
    use clap::Parser;
    let args = cli::Args::parse();
    let userdata_dir = common_base::userdata_dir();
    let logs_dir = std::env::var_os("VOXYGEN_LOGS")
        .map(PathBuf::from)
        .unwrap_or_else(|| userdata_dir.join("voxygen").join("logs"));
    let now = Utc::now();
    #[cfg(target_os = "android")]
    let log_filename = "veloren.log".to_string();
    #[cfg(not(target_os = "android"))]
    let log_filename = format!("{}_voxygen.log", now.format("%Y-%m-%d"));
    let guards = common_frontend::init_stdout(Some((&logs_dir, &log_filename)));
    // Keep the non-blocking log writer alive for the process lifetime.
    std::mem::forget(guards);
    info!("Using userdata dir at: {}", userdata_dir.display());
    let config_dir = std::env::var_os("VOXYGEN_CONFIG")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .unwrap_or_else(|| userdata_dir.join("voxygen"));
    let mut settings = Settings::load(&config_dir);
    settings.display_warnings();
    #[cfg(target_os = "android")]
    crate::settings::apply_android_presets(&mut settings);
    panic_handler::set_panic_hook(log_filename, logs_dir);
    use common::consts::MIN_RECOMMENDED_TOKIO_THREADS;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let cores = num_cpus::get();
    let tokio_runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads((cores / 4).max(MIN_RECOMMENDED_TOKIO_THREADS))
            .thread_name_fn(|| {
                static ATOMIC_ID: AtomicUsize = AtomicUsize::new(0);
                format!("tokio-voxygen-{}", ATOMIC_ID.fetch_add(1, Ordering::SeqCst))
            })
            .build()
            .unwrap(),
    );
    let mut audio = match settings.audio.output {
        AudioOutput::Off => AudioFrontend::no_audio(),
        AudioOutput::Automatic => AudioFrontend::new(
            settings.audio.num_sfx_channels,
            settings.audio.num_ui_channels,
            settings.audio.subtitles,
            false,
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
    let profile = Profile::load(&config_dir);
    let mut i18n = LocalizationHandle::load(&settings.language.selected_language)
        .unwrap_or_else(|error| {
            warn!(?error, "Impossible to load language: default English");
            i18n::REFERENCE_LANG.clone_into(&mut settings.language.selected_language);
            LocalizationHandle::load_expect(&settings.language.selected_language)
        });
    i18n.set_english_fallback(settings.language.use_english_fallback);
    let (mut window, ()) = Window::new(&settings, &tokio_runtime, active)
        .unwrap_or_else(|e| panic!("Failed to create window!: {:?}", e));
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
    GlobalState {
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
        args,
    }
}
