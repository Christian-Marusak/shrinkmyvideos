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
        .run(|_app, event| {
            // macOS and Linux have no job object: end the running ffmpeg processes ourselves
            if let tauri::RunEvent::Exit = event {
                sys::kill_adopted();
            }
        });
}
