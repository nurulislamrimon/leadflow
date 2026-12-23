//! Desktop shell: window, plugins, startup and the IPC boundary. All behaviour
//! lives in `leadflow-core`.

mod ai_commands;
mod commands;

use std::{
    collections::HashMap,
    fs::OpenOptions,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use leadflow_core::{
    CancellationToken, SqlitePool,
    ai::{providers::Secrets, secrets::OsSecretStore},
    db,
};
use tauri::{Manager, RunEvent};
use tracing_subscriber::EnvFilter;

pub struct AppState {
    pub pool: SqlitePool,
    pub data_dir: PathBuf,
    /// The CSV file the user picked. Kept here so the webview never handles paths.
    pub import_file: Mutex<Option<PathBuf>>,
    pub secrets: Secrets,
    /// Running AI requests, so the UI can stop them by the id it chose.
    pub running: Mutex<HashMap<String, CancellationToken>>,
}

/// Why the database could not be opened, shown by the UI instead of a silent exit.
pub struct StartupError(pub Option<String>);

const MAX_LOG: u64 = 5 * 1024 * 1024;

fn init_logging(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("leadflow.log");
    let oversized = path.metadata().is_ok_and(|m| m.len() > MAX_LOG);
    if oversized {
        std::fs::rename(&path, dir.join("leadflow.old.log"))?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_env("LEADFLOW_LOG").unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")))
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .init();
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        // Must be first: a second launch focuses the running window, so two
        // processes never work on the same database.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let mut data_dir = app.path().app_data_dir()?;
            // Development builds can run against throwaway data.
            if cfg!(debug_assertions)
                && let Some(dir) = std::env::var_os("LEADFLOW_DATA_DIR")
            {
                data_dir = dir.into();
            }
            if let Err(error) = app
                .path()
                .app_log_dir()
                .map_err(Into::into)
                .and_then(|dir| init_logging(&dir).map_err(Box::<dyn std::error::Error>::from))
            {
                eprintln!("logging is unavailable: {error}");
            }
            match tauri::async_runtime::block_on(db::open(&data_dir.join("leadflow.db"))) {
                Ok(pool) => {
                    tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
                    app.manage(AppState {
                        pool,
                        data_dir,
                        import_file: Mutex::new(None),
                        secrets: Arc::new(OsSecretStore),
                        running: Mutex::default(),
                    });
                    app.manage(StartupError(None));
                }
                Err(error) => {
                    tracing::error!(?error, "could not open the database");
                    app.manage(StartupError(Some(error.to_string())));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::settings_get,
            commands::settings_update,
            commands::records_list,
            commands::record_get,
            commands::record_save,
            commands::record_custom_values,
            commands::records_bulk,
            commands::stages_list,
            commands::stages_save,
            commands::stage_totals,
            commands::lookups_get,
            commands::custom_field_create,
            commands::custom_field_delete,
            commands::segments_list,
            commands::segment_save,
            commands::segment_delete,
            commands::activity_timeline,
            commands::activity_recent,
            commands::tasks_open,
            commands::activity_add,
            commands::activity_delete,
            commands::task_set_done,
            commands::attachments_list,
            commands::attachment_add,
            commands::attachment_save_as,
            commands::attachment_delete,
            commands::csv_pick,
            commands::csv_import,
            commands::csv_export,
            commands::overview_get,
            commands::search,
            ai_commands::providers_list,
            ai_commands::provider_save,
            ai_commands::provider_delete,
            ai_commands::provider_test,
            ai_commands::models_list,
            ai_commands::model_save,
            ai_commands::model_delete,
            ai_commands::model_set_default,
            ai_commands::model_try,
            ai_commands::ai_cancel,
            ai_commands::ai_usage,
        ])
        .build(tauri::generate_context!())
        .expect("the application window could not be created");

    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(state) = app.try_state::<AppState>()
        {
            // Checkpoints the write-ahead log.
            tauri::async_runtime::block_on(state.pool.close());
        }
    });
}
