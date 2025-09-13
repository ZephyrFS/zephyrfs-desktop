// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
mod folder_manager;

use folder_manager::{
    get_default_storage_suggestions,
    validate_storage_folder,
    create_storage_folder,
    get_storage_status,
    remove_storage_data
};

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            get_default_storage_suggestions,
            validate_storage_folder,
            create_storage_folder,
            get_storage_status,
            remove_storage_data
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
