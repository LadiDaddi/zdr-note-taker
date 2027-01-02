use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex as StdMutex;
// Removed unused import

// Performance optimization: Conditional logging macros for hot paths
#[cfg(debug_assertions)]
macro_rules! perf_debug {
    ($($arg:tt)*) => {
        log::debug!($($arg)*)
    };
}

#[cfg(not(debug_assertions))]
macro_rules! perf_debug {
    ($($arg:tt)*) => {};
}

#[cfg(debug_assertions)]
macro_rules! perf_trace {
    ($($arg:tt)*) => {
        log::trace!($($arg)*)
    };
}

#[cfg(not(debug_assertions))]
macro_rules! perf_trace {
    ($($arg:tt)*) => {};
}

// Make these macros available to other modules
pub(crate) use perf_debug;
pub(crate) use perf_trace;

// Re-export async logging macros for external use (removed due to macro conflicts)

// Declare audio module
pub mod api;
pub mod ask;
pub mod audit;
pub mod audio;
pub mod config;
pub mod database;
pub mod dictation;
mod guard;
pub mod items;
mod moved;
pub mod notes;
pub mod notifications;
pub mod onboarding;
pub mod parakeet_engine;
pub mod policy;
pub mod privacy;
pub mod records;
pub mod scratchpad;
pub mod speakers;
pub mod state;
pub mod tray;
mod update;
pub mod utils;
pub mod vault;

use audio::{list_audio_devices, AudioDevice, trigger_audio_permission};
use log::{error as log_error, info as log_info};
use notifications::commands::NotificationManagerState;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::RwLock;

type SplitLogger = (log::LevelFilter, Box<dyn log::Log>);

enum StartupLogDestination {
    Persistent(PathBuf),
    Stream,
}

fn startup_log_directory(app_data_dir: &Path) -> PathBuf {
    #[cfg(debug_assertions)]
    {
        app_data_dir.join("logs-dev")
    }

    #[cfg(not(debug_assertions))]
    {
        app_data_dir.join("logs")
    }
}

fn acquire_startup_logger<T, E>(
    app_data_dir: Option<PathBuf>,
    mut acquire: impl FnMut(StartupLogDestination) -> Result<T, E>,
) -> Result<(T, bool), E> {
    if let Some(app_data_dir) = app_data_dir {
        if let Ok(logger) = acquire(StartupLogDestination::Persistent(
            startup_log_directory(&app_data_dir),
        )) {
            return Ok((logger, true));
        }
    }

    acquire(StartupLogDestination::Stream).map(|logger| (logger, false))
}

fn log_builder(
    targets: Vec<tauri_plugin_log::Target>,
    verbose: bool,
) -> tauri_plugin_log::Builder {
    let builder = tauri_plugin_log::Builder::new()
        .targets(targets)
        .rotation_strategy({
            #[cfg(debug_assertions)]
            {
                tauri_plugin_log::RotationStrategy::KeepSome(10)
            }
            #[cfg(not(debug_assertions))]
            {
                tauri_plugin_log::RotationStrategy::KeepSome(5)
            }
        })
        .max_file_size(10_000_000)
        .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
        .format(|out, message, record| {
            let line = utils::bounded_log_line(format_args!(
                "[{}][{}][{}][{}:{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                record.level(),
                record.target(),
                record.file().unwrap_or("unknown"),
                record.line().unwrap_or(0),
                message
            ));
            out.finish(format_args!("{}", line))
        });

    if verbose {
        builder
            .level(log::LevelFilter::Info)
            .level_for("app_lib", log::LevelFilter::Debug)
    } else {
        builder
            .level(log::LevelFilter::Warn)
            .level_for("app_lib", log::LevelFilter::Info)
    }
}

fn split_startup_logger<R: Runtime>(
    app: &AppHandle<R>,
    app_data_dir: Option<PathBuf>,
    verbose: bool,
) -> Result<(SplitLogger, bool), tauri_plugin_log::Error> {
    acquire_startup_logger(app_data_dir, |destination| {
        let targets = match destination {
            StartupLogDestination::Persistent(path) => {
                #[cfg(debug_assertions)]
                {
                    vec![
                        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
                            path,
                            file_name: None,
                        }),
                    ]
                }
                #[cfg(not(debug_assertions))]
                {
                    vec![tauri_plugin_log::Target::new(
                        tauri_plugin_log::TargetKind::Folder {
                            path,
                            file_name: None,
                        },
                    )]
                }
            }
            StartupLogDestination::Stream => {
                #[cfg(debug_assertions)]
                {
                    vec![tauri_plugin_log::Target::new(
                        tauri_plugin_log::TargetKind::Stdout,
                    )]
                }
                #[cfg(not(debug_assertions))]
                {
                    vec![tauri_plugin_log::Target::new(
                        tauri_plugin_log::TargetKind::Stderr,
                    )]
                }
            }
        };
        let (_, level, logger) = log_builder(targets, verbose).split(app)?;
        Ok((level, logger))
    })
}
static RECORDING_FLAG: AtomicBool = AtomicBool::new(false);

static ONNX_RUNTIME_INIT_ERROR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn ensure_onnx_runtime_available() -> anyhow::Result<()> {
    if let Some(error) = ONNX_RUNTIME_INIT_ERROR.get() {
        anyhow::bail!("{error}");
    }

    Ok(())
}

fn catch_onnx_runtime_init<F, E>(init: F) -> Result<(), String>
where
    F: FnOnce() -> Result<(), E>,
    E: std::fmt::Display,
{
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(init)) {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("unknown panic");
            Err(format!("ONNX Runtime initialization panicked: {message}"))
        }
    }
}

fn record_onnx_runtime_failure(error: String) {
    log::error!("{error}");
    let _ = ONNX_RUNTIME_INIT_ERROR.set(error);
}

#[cfg(test)]
mod onnx_runtime_tests {
    use super::catch_onnx_runtime_init;

    #[test]
    fn catch_onnx_runtime_init_converts_errors_and_panics() {
        assert!(catch_onnx_runtime_init(|| Ok::<(), &str>(())).is_ok());
        assert_eq!(
            catch_onnx_runtime_init(|| Err::<(), _>("initializer error")),
            Err("initializer error".to_string())
        );

        let error = catch_onnx_runtime_init(|| -> Result<(), &str> {
            panic!("synthetic loader panic");
        })
        .unwrap_err();
        assert!(error.contains("synthetic loader panic"));
    }
}

// Global language preference storage (default to "auto-translate" for automatic translation to English)
static LANGUAGE_PREFERENCE: std::sync::LazyLock<StdMutex<String>> =
    std::sync::LazyLock::new(|| StdMutex::new("auto-translate".to_string()));

#[derive(Debug, Deserialize)]
struct RecordingArgs {
    save_path: String,
}

#[derive(Debug, Serialize, Clone)]
struct TranscriptionStatus {
    chunks_in_queue: usize,
    is_processing: bool,
    last_activity_ms: u64,
}

#[tauri::command]
async fn start_recording<R: Runtime>(
    app: AppHandle<R>,
    mic_device_name: Option<String>,
    system_device_name: Option<String>,
    meeting_name: Option<String>,
) -> Result<(), String> {
    log_info!(
        "Recording start requested; microphone_configured={}, system_audio_configured={}, meeting_name_configured={}",
        mic_device_name.is_some(),
        system_device_name.is_some(),
        meeting_name.is_some()
    );

    if is_recording().await {
        return Err("Recording already in progress".to_string());
    }

    // Call the actual audio recording system with meeting name
    match audio::recording_commands::start_recording_with_devices_and_meeting(
        app.clone(),
        mic_device_name,
        system_device_name,
        meeting_name.clone(),
    )
    .await
    {
        Ok(_) => {
            RECORDING_FLAG.store(true, Ordering::SeqCst);
            tray::update_tray_menu(&app);

            log_info!("Recording started successfully");

            // Show recording started notification through NotificationManager
            // This respects user's notification preferences
            let notification_manager_state = app.state::<NotificationManagerState<R>>();
            if let Err(e) = notifications::commands::show_recording_started_notification(
                &app,
                &notification_manager_state,
                meeting_name.clone(),
            )
            .await
            {
                log_error!(
                    "Failed to show recording started notification: {}",
                    e
                );
            } else {
                log_info!("Successfully showed recording started notification");
            }

            Ok(())
        }
        Err(e) => {
            log_error!("Failed to start audio recording: {}", e);
            Err(format!("Failed to start recording: {}", e))
        }
    }
}

#[tauri::command]
async fn stop_recording<R: Runtime>(app: AppHandle<R>, args: RecordingArgs) -> Result<audio::recording_commands::StopOutcome, String> {
    log_info!("Attempting to stop recording...");

    // Call the actual audio recording system to stop
    match audio::recording_commands::stop_recording(
        app.clone(),
        audio::recording_commands::RecordingArgs {
            save_path: args.save_path.clone(),
        },
    )
    .await
    {
        Ok(audio::recording_commands::StopOutcome::Stopped) => {
            RECORDING_FLAG.store(false, Ordering::SeqCst);
            tray::update_tray_menu(&app);

            // Create the save directory if it doesn't exist
            if let Some(parent) = std::path::Path::new(&args.save_path).parent() {
                if !parent.exists() {
                    log_info!("Creating directory: {:?}", parent);
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        let err_msg = format!("Failed to create save directory: {}", e);
                        log_error!("{}", err_msg);
                        return Err(err_msg);
                    }
                }
            }

            // Show recording stopped notification through NotificationManager
            // This respects user's notification preferences
            let notification_manager_state = app.state::<NotificationManagerState<R>>();
            if let Err(e) = notifications::commands::show_recording_stopped_notification(
                &app,
                &notification_manager_state,
            )
            .await
            {
                log_error!(
                    "Failed to show recording stopped notification: {}",
                    e
                );
            } else {
                log_info!("Successfully showed recording stopped notification");
            }

            Ok(audio::recording_commands::StopOutcome::Stopped)
        }
        Ok(outcome) => Ok(outcome),
        Err(e) => {
            log_error!("Failed to stop audio recording: {}", e);
            // Still update the flag even if stopping failed
            RECORDING_FLAG.store(false, Ordering::SeqCst);
            tray::update_tray_menu(&app);
            Err(format!("Failed to stop recording: {}", e))
        }
    }
}

#[tauri::command]
async fn is_recording() -> bool {
    audio::recording_commands::is_recording().await
}

#[tauri::command]
fn get_transcription_status() -> TranscriptionStatus {
    TranscriptionStatus {
        chunks_in_queue: 0,
        is_processing: false,
        last_activity_ms: 0,
    }
}

// Audio level monitoring commands
#[tauri::command]
async fn start_audio_level_monitoring<R: Runtime>(
    app: AppHandle<R>,
    device_names: Vec<String>,
) -> Result<(), String> {
    log_info!(
        "Starting audio level monitoring for devices: {:?}",
        device_names
    );

    audio::simple_level_monitor::start_monitoring(app, device_names)
        .await
        .map_err(|e| format!("Failed to start audio level monitoring: {}", e))
}

#[tauri::command]
async fn stop_audio_level_monitoring() -> Result<(), String> {
    log_info!("Stopping audio level monitoring");

    audio::simple_level_monitor::stop_monitoring()
        .await
        .map_err(|e| format!("Failed to stop audio level monitoring: {}", e))
}

// Analytics commands are now handled by analytics::commands module

#[tauri::command]
async fn get_audio_devices() -> Result<Vec<AudioDevice>, String> {
    list_audio_devices()
        .await
        .map_err(|e| format!("Failed to list audio devices: {}", e))
}

#[tauri::command]
async fn trigger_microphone_permission() -> Result<bool, String> {
    trigger_audio_permission()
        .map_err(|e| format!("Failed to trigger microphone permission: {}", e))
}

#[tauri::command]
async fn start_recording_with_devices_and_meeting<R: Runtime>(
    app: AppHandle<R>,
    mic_device_name: Option<String>,
    system_device_name: Option<String>,
    meeting_name: Option<String>,
) -> Result<(), String> {
    log_info!(
        "Recording start requested; microphone_configured={}, system_audio_configured={}, meeting_name_configured={}",
        mic_device_name.is_some(),
        system_device_name.is_some(),
        meeting_name.is_some()
    );
    let meeting_name_for_notification = meeting_name.clone();
    let recording_result = if mic_device_name.is_none() && system_device_name.is_none() {
        audio::recording_commands::start_recording_with_meeting_name(app.clone(), meeting_name)
            .await
    } else {
        audio::recording_commands::start_recording_with_devices_and_meeting(
            app.clone(),
            mic_device_name,
            system_device_name,
            meeting_name,
        )
        .await
    };

    match recording_result {
        Ok(_) => {
            log_info!("Recording started successfully via tauri command");

            // Show recording started notification through NotificationManager
            // This respects user's notification preferences
            let notification_manager_state = app.state::<NotificationManagerState<R>>();
            if let Err(e) = notifications::commands::show_recording_started_notification(
                &app,
                &notification_manager_state,
                meeting_name_for_notification.clone(),
            )
            .await
            {
                log_error!(
                    "Failed to show recording started notification: {}",
                    e
                );
            }

            Ok(())
        }
        Err(e) => {
            log_error!("Failed to start recording via tauri command: {}", e);
            Err(e)
        }
    }
}

#[tauri::command]
async fn set_language_preference(language: String) -> Result<(), String> {
    let mut lang_pref = LANGUAGE_PREFERENCE
        .lock()
        .map_err(|e| format!("Failed to set language preference: {}", e))?;
    log_info!("Setting language preference to: {}", language);
    *lang_pref = language;
    Ok(())
}

// Internal helper function to get language preference (for use within Rust code)
pub fn get_language_preference_internal() -> Option<String> {
    LANGUAGE_PREFERENCE.lock().ok().map(|lang| lang.clone())
}

pub fn run() {
    guard::no_crash_dumps();
    #[cfg(windows)]
    audio::com_guard::keep_com_running();

    let mut context = tauri::generate_context!();
    let id = moved::settle_id(&context.config().identifier);
    context.config_mut().identifier = id;

    let mut builder = tauri::Builder::default();

    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            #[cfg(target_os = "linux")]
            if dictation::command(&args) {
                return;
            }
            log_info!(
                "Second app instance requested; argument_count={}, cwd_present={}",
                args.len(),
                !cwd.is_empty()
            );

            tray::focus_main_window(app);
        }));
    }

    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_log::Builder::new().skip_logger().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(Arc::new(RwLock::new(
            None::<notifications::manager::NotificationManager<tauri::Wry>>,
        )) as NotificationManagerState<tauri::Wry>)
        .manage(audio::init_system_audio_state())
        .setup(|_app| {
            let verbose = cfg!(debug_assertions)
                || std::env::var("ZDR_DEBUG_LOG")
                    .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
            let app_data_dir = _app.path().app_data_dir().ok();
            match split_startup_logger(_app.handle(), app_data_dir, verbose) {
                Ok(((level, logger), persistent)) => {
                    if tauri_plugin_log::attach_logger(level, logger).is_err() || !persistent {
                        eprintln!("ZDR Note Taker logging is unavailable or degraded.");
                    }
                }
                Err(_) => eprintln!("ZDR Note Taker logging is unavailable or degraded."),
            }

            log::info!("Starting application...");

            // Load only the bundled copy. The system may hold another version.
            let runtime = if cfg!(target_os = "windows") {
                "onnxruntime.dll"
            } else if cfg!(target_os = "macos") {
                "../Frameworks/libonnxruntime.dylib"
            } else {
                "libonnxruntime.so"
            };
            match _app.path().resource_dir().map(|folder| folder.join(runtime)) {
                Ok(runtime_path) => {
                    match catch_onnx_runtime_init(|| {
                        ort::init_from(runtime_path.to_string_lossy().into_owned())
                            .with_telemetry(false)
                            .commit()
                            .map(|_| ())
                    }) {
                        Ok(()) => log::info!(
                            "Initialized bundled ONNX Runtime from {}",
                            runtime_path.display()
                        ),
                        Err(error) => record_onnx_runtime_failure(format!(
                            "Failed to initialize bundled ONNX Runtime from {}: {}",
                            runtime_path.display(),
                            error
                        )),
                    }
                }
                Err(error) => record_onnx_runtime_failure(format!(
                    "Failed to resolve bundled ONNX Runtime resource: {}",
                    error
                )),
            };
            log::info!("Application setup complete");

            // Initialize system tray
            if let Err(e) = tray::create_tray(_app.handle()) {
                log::error!("Failed to create system tray: {}", e);
            }

            // Initialize notification system with proper defaults
            log::info!("Initializing notification system...");
            let app_for_notif = _app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let notif_state = app_for_notif.state::<NotificationManagerState<tauri::Wry>>();
                match notifications::commands::initialize_notification_manager(app_for_notif.clone()).await {
                    Ok(manager) => {
                        // Set default consent and permissions on first launch
                        if let Err(e) = manager.set_consent(true).await {
                            log::error!("Failed to set initial consent: {}", e);
                        }
                        if let Err(e) = manager.request_permission().await {
                            log::error!("Failed to request initial permission: {}", e);
                        }

                        // Store the initialized manager
                        let mut state_lock = notif_state.write().await;
                        *state_lock = Some(manager);
                        log::info!("Notification system initialized with default permissions");
                    }
                    Err(e) => {
                        log::error!("Failed to initialize notification manager: {}", e);
                    }
                }
            });

            // Initialize database (handles first launch detection and conditional setup)
            tauri::async_runtime::block_on(async {
                database::setup::initialize_database_on_startup(&_app.handle()).await
            })
            .unwrap_or_else(|e| log::error!("The database was not opened: {e}"));
            let app_for_cleaning = _app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    records::clean_up(&app_for_cleaning).await;
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            });

            // Set Parakeet models directory
            parakeet_engine::commands::set_models_directory(&_app.handle());

            privacy::models::set_directory(_app.handle());
            privacy::load_setting(_app.handle());
            dictation::start(_app.handle());
            items::marks::start(_app.handle());

            // Initialize Parakeet engine on startup, then check every model file.
            let app_for_models = _app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = parakeet_engine::commands::parakeet_init().await {
                    log::error!("Failed to initialize Parakeet engine on startup: {}", e);
                }
                let _ = tokio::task::spawn_blocking(privacy::models::check_installed).await;
                let engine = parakeet_engine::commands::PARAKEET_ENGINE.lock().unwrap().clone();
                if let Some(engine) = engine {
                    engine.check_installed().await;
                }
                log::info!("Model files checked");
                // On the very first start there is no database yet, and no model to load.
                if app_for_models.try_state::<state::AppState>().is_some() {
                    dictation::preload(&app_for_models).await;
                }
            });

            // Trigger system audio permission request on startup (similar to microphone permission)
            // #[cfg(target_os = "macos")]
            // {
            //     tauri::async_runtime::spawn(async {
            //         if let Err(e) = audio::permissions::trigger_system_audio_permission() {
            //             log::warn!("Failed to trigger system audio permission: {}", e);
            //         }
            //     });
            // }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    if let Err(e) = window.hide() {
                        log::error!("Failed to hide main window on close request: {}", e);
                    } else {
                        log::info!("Main window hidden to tray on close request");
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            start_recording,
            stop_recording,
            is_recording,
            get_transcription_status,
            parakeet_engine::commands::parakeet_init,
            parakeet_engine::commands::parakeet_get_available_models,
            parakeet_engine::commands::parakeet_load_model,
            parakeet_engine::commands::parakeet_get_current_model,
            parakeet_engine::commands::parakeet_is_model_loaded,
            parakeet_engine::commands::parakeet_has_available_models,
            parakeet_engine::commands::parakeet_validate_model_ready,
            parakeet_engine::commands::parakeet_get_models_directory,
            parakeet_engine::commands::parakeet_download_model,
            parakeet_engine::commands::parakeet_retry_download,
            parakeet_engine::commands::parakeet_cancel_download,
            parakeet_engine::commands::parakeet_delete_corrupted_model,
            parakeet_engine::commands::open_parakeet_models_folder,
            get_audio_devices,
            trigger_microphone_permission,
            start_recording_with_devices_and_meeting,
            start_audio_level_monitoring,
            stop_audio_level_monitoring,
            audio::recording_commands::pause_recording,
            audio::recording_commands::resume_recording,
            audio::recording_commands::get_recording_state,
            audio::recording_commands::get_transcript_history,
            audio::recording_commands::get_recording_meeting_name,
            audio::recording_commands::get_active_audio_output,
            api::api_get_meetings,
            api::api_search_transcripts,
            api::api_get_transcript_config,
            api::api_save_transcript_config,
            api::api_get_meeting,
            api::api_get_meeting_metadata,
            api::api_get_meeting_transcripts,
            api::api_save_meeting_title,
            api::api_save_transcript,
            audio::recording_preferences::get_recording_preferences,
            audio::recording_preferences::set_recording_preferences,
            audio::recording_preferences::get_current_audio_backend,
            audio::recording_preferences::set_audio_backend,
            audio::recording_preferences::get_audio_backend_info,
            privacy::models::safety_models_status,
            privacy::models::safety_models_download,
            privacy::models::answer_model_status,
            privacy::models::answer_model_download,
            ask::ask_meeting,
            ask::ask_all_meetings,
            items::get_meeting_items,
            items::tag_meeting,
            items::save_item,
            items::add_item,
            items::add_typed_item,
            items::add_item_part,
            items::get_open_items,
            items::get_decisions,
            items::get_brief,
            items::get_people,
            items::name_speaker,
            items::rename_person,
            items::set_me,
            items::delete_person,
            items::projects::get_projects,
            items::projects::get_meeting_projects,
            items::projects::get_outline,
            items::projects::add_project,
            items::projects::move_project,
            items::projects::rename_project,
            items::projects::delete_project,
            items::projects::set_meeting_project,
            items::get_recap,
            items::draft_recap_email,
            items::marks::mark_important,
            items::marks::note_while_recording,
            ask::stop_asking,
            ask::prepare_meeting,
            ask::stop_preparing,
            privacy::cleanup::clean_saved_meetings,
            privacy::get_name_removal,
            privacy::set_name_removal,
            dictation::get_dictation,
            dictation::set_dictation,
            dictation::get_last_dictation,
            scratchpad::get_dictations,
            scratchpad::delete_dictations,
            scratchpad::get_scratch_notes,
            scratchpad::add_scratch_note,
            scratchpad::save_scratch_note,
            scratchpad::delete_scratch_note,
            notes::get_typed_notes,
            notes::save_typed_notes,
            notes::get_notes_setting,
            notes::set_notes_enabled,
            notes::change_notes_folder,
            notes::delete_note_files,
            notes::open_notes_folder,
            set_language_preference,
            notifications::commands::get_notification_settings,
            notifications::commands::set_notification_settings,
            audio::permissions::trigger_system_audio_permission_command,
            records::api_delete_meeting,
            records::delete_everything,
            records::set_hold,
            records::get_hold,
            records::get_retention,
            records::count_expired,
            records::set_retention,
            records::export_record,
            records::count_leftovers,
            records::delete_leftovers,
            records::recovery_put,
            records::recovery_add_line,
            records::recovery_list,
            records::recovery_lines,
            records::recovery_delete,
            audit::get_activity,
            audit::export_activity,
            update::check_for_update,
            policy::get_policy,
            policy::acknowledge_recording,
            database::setup::get_database_lock,
            database::setup::unlock_database,
            database::setup::start_over,
            database::setup::get_protection,
            database::setup::get_recovery_key,
            database::commands::check_first_launch,
            database::commands::initialize_fresh_database,
            database::commands::get_database_directory,
            database::commands::open_database_folder,
            onboarding::get_onboarding_status,
            onboarding::save_onboarding_status_cmd,
            onboarding::complete_onboarding,
            #[cfg(target_os = "macos")]
            utils::open_system_settings,
            audio::import::select_and_validate_audio_command,
            audio::import::validate_audio_file_command,
            audio::import::start_import_audio_command,
            audio::import::cancel_import_command,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|_app_handle, event| {
            match event {
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => {
                    tray::focus_main_window(_app_handle);
                }
                tauri::RunEvent::Exit => {
                    log::info!("Application exiting, cleaning up resources...");
                    ask::shut_down();
                    tauri::async_runtime::block_on(async {
                        // Clean up database connection and checkpoint WAL
                        if let Some(app_state) = _app_handle.try_state::<state::AppState>() {
                            log::info!("Starting database cleanup...");
                            if let Err(e) = app_state.db_manager.cleanup().await {
                                log::error!("Failed to cleanup database: {}", e);
                            } else {
                                log::info!("Database cleanup completed successfully");
                            }
                        } else {
                            log::warn!("AppState not available for database cleanup (likely first launch)");
                        }

                    });
                    log::info!("Application cleanup complete");
                }
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{acquire_startup_logger, startup_log_directory, StartupLogDestination};
    use std::cell::RefCell;

    #[test]
    fn logging_startup_falls_back_when_log_path_is_a_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        let app_data_dir = temp_dir.path().join("app-data");
        std::fs::write(&app_data_dir, "").unwrap();
        let attempts = RefCell::new(Vec::new());

        let logger = acquire_startup_logger(Some(app_data_dir), |destination| match destination {
            StartupLogDestination::Persistent(path) => {
                attempts.borrow_mut().push("persistent");
                std::fs::create_dir_all(path).map(|_| "persistent")
            }
            StartupLogDestination::Stream => {
                attempts.borrow_mut().push("stream");
                Ok("stream")
            }
        })
        .unwrap();

        assert_eq!(logger, ("stream", false));
        assert_eq!(*attempts.borrow(), ["persistent", "stream"]);
    }

    #[test]
    fn logging_startup_uses_persistent_sink_when_writable() {
        let temp_dir = tempfile::tempdir().unwrap();
        let app_data_dir = temp_dir.path().join("app-data");
        let expected_log_dir = startup_log_directory(&app_data_dir);

        let logger = acquire_startup_logger(Some(app_data_dir), |destination| match destination {
            StartupLogDestination::Persistent(path) => {
                std::fs::create_dir_all(&path)?;
                Ok::<_, std::io::Error>(path)
            }
            StartupLogDestination::Stream => unreachable!("stream fallback was not needed"),
        })
        .unwrap();

        assert!(logger.1);
        assert_eq!(logger.0, expected_log_dir);
        assert!(logger.0.is_dir());
    }

    #[test]
    fn logging_startup_handles_missing_data_dir() {
        let logger = acquire_startup_logger(None, |destination| match destination {
            StartupLogDestination::Persistent(_) => unreachable!("no persistent path was provided"),
            StartupLogDestination::Stream => Ok::<_, std::io::Error>("stream"),
        })
        .unwrap();

        assert_eq!(logger, ("stream", false));
    }
}
