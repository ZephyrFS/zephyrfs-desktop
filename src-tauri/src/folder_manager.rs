use anyhow::{Context, Result};
use dirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use sysinfo::{System, SystemExt, DiskExt};
use tauri::command;
use fs2::free_space;

/// Safe storage configuration for volunteers
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeStorageConfig {
    /// User-selected folder path (NO partitioning)
    pub folder_path: PathBuf,
    /// Maximum storage to allocate in bytes
    pub max_size_bytes: u64,
    /// Warning threshold (80% by default)
    pub warn_at_percent: f32,
    /// Auto cleanup enabled
    pub auto_cleanup_enabled: bool,
}

/// Current storage status
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStatus {
    /// Currently used storage in bytes
    pub used_bytes: u64,
    /// Total allocated storage in bytes
    pub total_allocated_bytes: u64,
    /// Usage percentage
    pub usage_percent: f32,
    /// Number of chunks stored
    pub chunks_count: u32,
    /// Available space on disk
    pub disk_available_bytes: u64,
    /// Is approaching warning threshold
    pub needs_attention: bool,
}

/// Storage folder validation result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderValidation {
    pub is_valid: bool,
    pub error_message: Option<String>,
    pub available_space_bytes: u64,
    pub recommended_max_size: u64,
    pub warnings: Vec<String>,
}

impl Default for SafeStorageConfig {
    fn default() -> Self {
        let default_folder = dirs::document_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
            .join("ZephyrFS-Storage");

        Self {
            folder_path: default_folder,
            max_size_bytes: 10 * 1024 * 1024 * 1024, // 10GB default
            warn_at_percent: 80.0,
            auto_cleanup_enabled: true,
        }
    }
}

/// Tauri command to get default storage suggestions
#[command]
pub fn get_default_storage_suggestions() -> Result<Vec<PathBuf>, String> {
    let mut suggestions = Vec::new();

    // Documents folder (safest)
    if let Some(docs) = dirs::document_dir() {
        suggestions.push(docs.join("ZephyrFS-Storage"));
    }

    // Desktop folder (visible)
    if let Some(desktop) = dirs::desktop_dir() {
        suggestions.push(desktop.join("ZephyrFS-Storage"));
    }

    // Home folder (traditional)
    if let Some(home) = dirs::home_dir() {
        suggestions.push(home.join("ZephyrFS-Storage"));
    }

    // Downloads folder (temporary files area)
    if let Some(downloads) = dirs::download_dir() {
        suggestions.push(downloads.join("ZephyrFS-Storage"));
    }

    Ok(suggestions)
}

/// Tauri command to validate a selected folder
#[command]
pub fn validate_storage_folder(folder_path: String) -> Result<FolderValidation, String> {
    let path = PathBuf::from(&folder_path);
    let mut warnings = Vec::new();

    // Check if path exists or can be created
    let parent = path.parent().unwrap_or(&path);
    if !parent.exists() {
        return Ok(FolderValidation {
            is_valid: false,
            error_message: Some("Parent directory does not exist".to_string()),
            available_space_bytes: 0,
            recommended_max_size: 0,
            warnings,
        });
    }

    // Check disk space
    let available_space = match free_space(parent) {
        Ok(space) => space,
        Err(e) => {
            return Ok(FolderValidation {
                is_valid: false,
                error_message: Some(format!("Cannot check disk space: {}", e)),
                available_space_bytes: 0,
                recommended_max_size: 0,
                warnings,
            });
        }
    };

    // Safety checks
    let path_str = folder_path.to_lowercase();

    // Warn about system directories
    if path_str.contains("/system") || path_str.contains("\\system32") ||
       path_str.contains("/usr") || path_str.contains("/bin") ||
       path_str.contains("program files") {
        warnings.push("This appears to be a system directory. Please choose a safer location.".to_string());
    }

    // Warn about root directories
    if path == PathBuf::from("/") || path == PathBuf::from("C:\\") {
        return Ok(FolderValidation {
            is_valid: false,
            error_message: Some("Cannot use root directory for storage".to_string()),
            available_space_bytes: 0,
            recommended_max_size: 0,
            warnings,
        });
    }

    // Recommend conservative storage size (max 50% of available space)
    let recommended_max = (available_space as f64 * 0.5) as u64;
    let recommended_max = std::cmp::min(recommended_max, 100 * 1024 * 1024 * 1024); // Max 100GB

    // Check minimum space requirement (1GB)
    if available_space < 1024 * 1024 * 1024 {
        warnings.push("Less than 1GB available space. Consider choosing a different location.".to_string());
    }

    Ok(FolderValidation {
        is_valid: true,
        error_message: None,
        available_space_bytes: available_space,
        recommended_max_size: recommended_max,
        warnings,
    })
}

/// Tauri command to create storage folder safely
#[command]
pub async fn create_storage_folder(config: SafeStorageConfig) -> Result<bool, String> {
    // Ensure the folder exists
    if !config.folder_path.exists() {
        std::fs::create_dir_all(&config.folder_path)
            .map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    // Create subdirectory structure
    let chunks_dir = config.folder_path.join("chunks");
    let metadata_dir = config.folder_path.join("metadata");
    let logs_dir = config.folder_path.join("logs");
    let config_dir = config.folder_path.join("config");

    std::fs::create_dir_all(&chunks_dir)
        .map_err(|e| format!("Failed to create chunks directory: {}", e))?;
    std::fs::create_dir_all(&metadata_dir)
        .map_err(|e| format!("Failed to create metadata directory: {}", e))?;
    std::fs::create_dir_all(&logs_dir)
        .map_err(|e| format!("Failed to create logs directory: {}", e))?;
    std::fs::create_dir_all(&config_dir)
        .map_err(|e| format!("Failed to create config directory: {}", e))?;

    // Save configuration
    let config_file = config_dir.join("storage_config.json");
    let config_json = serde_json::to_string_pretty(&config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;

    std::fs::write(&config_file, config_json)
        .map_err(|e| format!("Failed to write config file: {}", e))?;

    // Create README file for transparency
    let readme_content = format!(
        r#"# ZephyrFS Storage Folder

This folder contains encrypted chunks from the ZephyrFS network.

## What's stored here:
- `/chunks/` - Encrypted file chunks (completely unreadable)
- `/metadata/` - Local indexing information
- `/logs/` - Activity logs for transparency
- `/config/` - Configuration files

## Safety Information:
- All files in /chunks/ are encrypted and cannot be read by this computer
- No personal information from other users is stored here
- You can safely delete this entire folder to stop participating
- Storage limit: {} GB

## Created: {}

For more information, visit: https://zephyrfs.org
"#,
        config.max_size_bytes / (1024 * 1024 * 1024),
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
    );

    std::fs::write(config.folder_path.join("README.txt"), readme_content)
        .map_err(|e| format!("Failed to write README: {}", e))?;

    Ok(true)
}

/// Tauri command to get current storage status
#[command]
pub fn get_storage_status(folder_path: String) -> Result<StorageStatus, String> {
    let path = PathBuf::from(&folder_path);

    if !path.exists() {
        return Err("Storage folder does not exist".to_string());
    }

    // Calculate used space by scanning chunks directory
    let chunks_dir = path.join("chunks");
    let mut used_bytes = 0u64;
    let mut chunks_count = 0u32;

    if chunks_dir.exists() {
        match std::fs::read_dir(&chunks_dir) {
            Ok(entries) => {
                for entry in entries {
                    if let Ok(entry) = entry {
                        if let Ok(metadata) = entry.metadata() {
                            if metadata.is_file() {
                                used_bytes += metadata.len();
                                chunks_count += 1;
                            }
                        }
                    }
                }
            }
            Err(_) => return Err("Cannot read chunks directory".to_string()),
        }
    }

    // Get disk available space
    let disk_available_bytes = free_space(&path)
        .map_err(|e| format!("Cannot check disk space: {}", e))?;

    // Load configuration to get total allocated
    let config_file = path.join("config").join("storage_config.json");
    let total_allocated_bytes = if config_file.exists() {
        match std::fs::read_to_string(&config_file) {
            Ok(content) => {
                match serde_json::from_str::<SafeStorageConfig>(&content) {
                    Ok(config) => config.max_size_bytes,
                    Err(_) => 10 * 1024 * 1024 * 1024, // Default 10GB
                }
            }
            Err(_) => 10 * 1024 * 1024 * 1024, // Default 10GB
        }
    } else {
        10 * 1024 * 1024 * 1024 // Default 10GB
    };

    let usage_percent = if total_allocated_bytes > 0 {
        (used_bytes as f64 / total_allocated_bytes as f64 * 100.0) as f32
    } else {
        0.0
    };

    let needs_attention = usage_percent > 80.0 || disk_available_bytes < 1024 * 1024 * 1024; // < 1GB

    Ok(StorageStatus {
        used_bytes,
        total_allocated_bytes,
        usage_percent,
        chunks_count,
        disk_available_bytes,
        needs_attention,
    })
}

/// Tauri command to safely remove all storage data
#[command]
pub async fn remove_storage_data(folder_path: String, confirm: bool) -> Result<bool, String> {
    if !confirm {
        return Err("Confirmation required to remove storage data".to_string());
    }

    let path = PathBuf::from(&folder_path);

    if !path.exists() {
        return Ok(true); // Already doesn't exist
    }

    // Safety check - ensure this looks like a ZephyrFS storage folder
    let readme_path = path.join("README.txt");
    if !readme_path.exists() {
        return Err("This doesn't appear to be a ZephyrFS storage folder".to_string());
    }

    // Remove the entire directory
    std::fs::remove_dir_all(&path)
        .map_err(|e| format!("Failed to remove storage directory: {}", e))?;

    Ok(true)
}

/// Format bytes to human-readable string
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_index = 0;

    while size >= 1024.0 && unit_index < UNITS.len() - 1 {
        size /= 1024.0;
        unit_index += 1;
    }

    if unit_index == 0 {
        format!("{} {}", size as u64, UNITS[unit_index])
    } else {
        format!("{:.2} {}", size, UNITS[unit_index])
    }
}