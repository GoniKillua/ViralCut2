//! Встроенные офлайн-библиотеки (второе видео 9:16 и фоновая музыка) и управление временным кэшем.

use crate::subs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinLibraryItem {
    pub path: String,
    pub title: String,
    pub tag: String,
    pub duration: f64,
    pub builtin: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestLibraryEntry {
    file: String,
    title: String,
    tag: String,
    duration: f64,
}

fn find_builtin_library_dir() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("VIRALCUT2_LIBRARY_DIR") {
        let p = PathBuf::from(raw);
        if p.join("library.json").is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for rel in ["../Resources/library", "Resources/library", "library"] {
                let cand = exe_dir.join(rel);
                if cand.join("library.json").is_file() {
                    return Some(cand);
                }
            }
            let mut cur = Some(exe_dir);
            for _ in 0..7 {
                let Some(dir) = cur else { break };
                for sub in ["app/src-tauri/resources/library", "resources/library"] {
                    let cand = dir.join(sub);
                    if cand.join("library.json").is_file() {
                        return Some(cand);
                    }
                }
                cur = dir.parent();
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for sub in ["app/src-tauri/resources/library", "resources/library"] {
            let cand = cwd.join(sub);
            if cand.join("library.json").is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn load_builtin_library() -> Vec<BuiltinLibraryItem> {
    let Some(dir) = find_builtin_library_dir() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(dir.join("library.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<ManifestLibraryEntry>>(&raw) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|e| {
            let full = dir.join(&e.file);
            if !full.is_file() {
                return None;
            }
            let canon = std::fs::canonicalize(&full).unwrap_or(full);
            Some(BuiltinLibraryItem {
                path: canon.to_string_lossy().into_owned(),
                title: e.title,
                tag: e.tag,
                duration: e.duration,
                builtin: true,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinMusicItem {
    pub path: String,
    pub title: String,
    pub subtitle: String,
    pub duration: f64,
    pub builtin: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestMusicEntry {
    file: String,
    title: String,
    subtitle: String,
    duration: f64,
}

fn find_builtin_music_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for rel in ["../Resources/music", "Resources/music", "music"] {
                let cand = exe_dir.join(rel);
                if cand.join("music.json").is_file() {
                    return Some(cand);
                }
            }
            let mut cur = Some(exe_dir);
            for _ in 0..7 {
                let Some(dir) = cur else { break };
                for sub in ["app/src-tauri/resources/music", "resources/music"] {
                    let cand = dir.join(sub);
                    if cand.join("music.json").is_file() {
                        return Some(cand);
                    }
                }
                cur = dir.parent();
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for sub in ["app/src-tauri/resources/music", "resources/music"] {
            let cand = cwd.join(sub);
            if cand.join("music.json").is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn load_builtin_music() -> Vec<BuiltinMusicItem> {
    let Some(dir) = find_builtin_music_dir() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(dir.join("music.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<ManifestMusicEntry>>(&raw) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|e| {
            let full = dir.join(&e.file);
            if !full.is_file() {
                return None;
            }
            let canon = std::fs::canonicalize(&full).unwrap_or(full);
            Some(BuiltinMusicItem {
                path: canon.to_string_lossy().into_owned(),
                title: e.title,
                subtitle: e.subtitle,
                duration: e.duration,
                builtin: true,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub bytes: u64,
    pub files: usize,
}

fn cache_dirs_list() -> Vec<PathBuf> {
    let tmp = std::env::temp_dir();
    let mut dirs = vec![tmp.join("viralcut2-proxy"), tmp.join("viralcut2-wave")];
    if let Ok(subs_dir) = subs::ensure_cache_dir() {
        dirs.push(subs_dir);
    }
    dirs
}

pub fn compute_cache_info() -> CacheStats {
    let mut bytes = 0u64;
    let mut files = 0usize;
    for dir in cache_dirs_list() {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        bytes = bytes.saturating_add(meta.len());
                        files += 1;
                    }
                }
            }
        }
    }
    CacheStats { bytes, files }
}

pub fn run_clear_cache() -> CacheStats {
    for dir in cache_dirs_list() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }
    compute_cache_info()
}
