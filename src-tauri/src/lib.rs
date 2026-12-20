//! ShrinkMyVideos – core. All modules except `commands` are independent of Tauri and can be tested on their own.

pub mod analyze;
pub mod cache;
mod commands;
pub mod encoder;
pub mod finalize;
pub mod probe;
pub mod queue;
pub mod recovery;
pub mod scanner;
pub mod sys;
pub mod tools;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::init,
            commands::scan,
            commands::cancel_scan,
            commands::start,
            commands::stop,
            commands::export_log,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start the application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // closing the window while encoding: let the queue stop and delete its unfinished files
                app.state::<commands::AppState>().shutdown();
                // macOS and Linux have no job object: end whatever ffmpeg is still running ourselves
                sys::kill_adopted();
            }
        });
}
