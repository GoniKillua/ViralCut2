//! Платформенные мелочи: открыть папку в Finder/Explorer.

use std::path::Path;
use std::process::Command;

pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("папка не найдена: {}", path.display()));
    }
    let mut command = opener();
    command.arg(path);
    let status = command
        .status()
        .map_err(|e| format!("не удалось открыть папку {}: {e}", path.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("система не открыла папку {}", path.display()))
    }
}

#[cfg(target_os = "macos")]
fn opener() -> Command {
    Command::new("open")
}

#[cfg(target_os = "windows")]
fn opener() -> Command {
    Command::new("explorer")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn opener() -> Command {
    Command::new("xdg-open")
}
