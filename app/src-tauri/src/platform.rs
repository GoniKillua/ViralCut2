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

pub fn open_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("разрешены только http/https ссылки".to_string());
    }
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .status()
        .map_err(|e| format!("не удалось открыть ссылку {trimmed}: {e}"))?;

    #[cfg(not(target_os = "windows"))]
    let status = {
        let mut command = opener();
        command.arg(trimmed);
        command
            .status()
            .map_err(|e| format!("не удалось открыть ссылку {trimmed}: {e}"))?
    };

    if status.success() {
        Ok(())
    } else {
        Err(format!("система не открыла ссылку {trimmed}"))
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
