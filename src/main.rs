use flexi_logger::{
    Cleanup, Criterion, Duplicate, FileSpec, Logger, Naming, colored_detailed_format,
    detailed_format,
};
use gpui_kit::{
    App, AppContext, Bounds, SharedString, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use gpui_apple_music_demo::{
    app::{MusicApp, ThemeMode},
    resources::assets::AppAssets,
    services::config::LoadedClientConfig,
    services::session::SessionStore,
};
use std::{fs, process::ExitCode};

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    configure_process();
    gpui_apple_music_demo::runtime::init();

    let loaded_config = match LoadedClientConfig::load_default() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Unable to load Romus configuration: {error:#}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = initialize_logger(&loaded_config) {
        eprintln!("Unable to initialize Romus logging: {error:#}");
        return ExitCode::FAILURE;
    }
    gpui_apple_music_demo::i18n::set_language(loaded_config.config.language.resolve());
    log::info!(
        "loaded local player config from {}",
        loaded_config.path.display()
    );
    let session_store = match SessionStore::load_default() {
        Ok(store) => store,
        Err(error) => {
            eprintln!("Unable to initialize Romus session storage: {error:#}");
            return ExitCode::FAILURE;
        }
    };

    let theme_mode = ThemeMode::from_preference(loaded_config.config.theme);
    let color_type = theme_mode.color_type();

    gpui_kit::application()
        .with_assets(AppAssets::new())
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            dtk_gpui::theme::DtkTheme::init_with_size_mode(
                cx,
                color_type,
                dtk_gpui::theme::SizeMode::from_env(),
            );
            dtk_gpui::icons::DtkIconState::init(cx);
            cx.set_global(loaded_config.clone());
            cx.set_global(session_store.clone());
            gpui_apple_music_demo::ui::feedback::init(cx);
            gpui_apple_music_demo::ui::menu::init(cx);

            let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(SharedString::from("Romus")),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    // The DTK window shell draws its own title bar; the
                    // surface must be transparent so the rounded corners are
                    // not filled by an opaque client background.
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Transparent,
                    app_id: Some("romus".to_owned()),
                    window_min_size: Some(size(px(900.), px(600.))),
                    ..Default::default()
                },
                move |window, cx| {
                    window.set_window_title("Romus");
                    cx.new(|cx| MusicApp::new(window, theme_mode, cx))
                },
            )
            .expect("failed to open Romus");
            cx.activate(true);
        });
    ExitCode::SUCCESS
}

#[cfg(target_os = "linux")]
fn configure_process() {
    configure_audio_identity();
    // Keep glibc from creating a new 64 MiB-aligned arena for every thread.
    // Freed image-decode buffers otherwise stay resident in dozens of arenas
    // long after a page has been closed.
    // SAFETY: Called before the runtime, logger or any other thread starts.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
}

#[cfg(target_os = "linux")]
fn configure_audio_identity() {
    const PROPERTIES: &str = r#"application.name = "Romus demo"
application.id = "romus"
application.icon-name = "multimedia-player"
node.description = "Romus demo"
media.name = "Music"
media.role = "Music""#;

    let configured = std::env::var("PIPEWIRE_ALSA").unwrap_or_default();
    let configured = configured.trim();
    let configured = configured
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(configured);
    // SAFETY: Called from main before the runtime, logger, or audio threads are started.
    unsafe {
        std::env::set_var("PIPEWIRE_ALSA", format!("{PROPERTIES}\n{configured}"));
    }
}

fn initialize_logger(config: &LoadedClientConfig) -> anyhow::Result<()> {
    let log_directory = config.log_directory()?;
    fs::create_dir_all(&log_directory)?;
    let duplicate = if config.config.logging.console {
        Duplicate::All
    } else {
        Duplicate::None
    };
    Logger::try_with_env_or_str(&config.config.logging.filter)?
        .log_to_file(
            FileSpec::default()
                .directory(log_directory)
                .basename("romus"),
        )
        .duplicate_to_stdout(duplicate)
        .format_for_stdout(colored_detailed_format)
        .format_for_files(detailed_format)
        .set_palette("196;208;40;39;244".to_string())
        .rotate(
            Criterion::Size(config.config.logging.max_file_size_bytes),
            Naming::Numbers,
            Cleanup::KeepLogFiles(config.config.logging.retained_files),
        )
        .start()?;
    Ok(())
}
