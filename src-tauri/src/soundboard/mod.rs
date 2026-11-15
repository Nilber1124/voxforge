//! Sound library: importing files into the managed library directory,
//! decoding them for the engine, and keeping the directory consistent.

pub mod decoder;

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

pub const DEFAULT_COLORS: [&str; 8] =
    ["#8b5cf6", "#22d3ee", "#a78bfa", "#2dd4bf", "#f472b6", "#60a5fa", "#fbbf24", "#34d399"];

/// Picks a stable color for a new sound.
pub fn color_for(seed: usize) -> &'static str {
    DEFAULT_COLORS[seed % DEFAULT_COLORS.len()]
}

/// Human name from a file name: "air_horn-01.mp3" -> "Air horn 01".
pub fn display_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Sonido");
    let cleaned: String = stem.chars().map(|c| if c == '_' || c == '-' { ' ' } else { c }).collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = cleaned.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Sonido".into(),
    }
    .chars()
    .take(60)
    .collect()
}

/// Copies `src` into `library` under a unique, safe file name.
pub fn copy_into_library(src: &Path, library: &Path) -> AppResult<String> {
    std::fs::create_dir_all(library)?;
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| AppError::invalid("El archivo no tiene extensión."))?;
    let file_name = format!("{}.{ext}", uuid::Uuid::new_v4().simple());
    let dest = library.join(&file_name);
    std::fs::copy(src, &dest)?;
    Ok(file_name)
}

pub fn library_path(library: &Path, file_name: &str) -> AppResult<PathBuf> {
    // Never allow path traversal from stored names.
    if file_name.contains('/') || file_name.contains("..") {
        return Err(AppError::invalid("Nombre de archivo de biblioteca no válido."));
    }
    Ok(library.join(file_name))
}

/// Total size in bytes and file count of the library directory.
pub fn library_usage(library: &Path) -> (u64, usize) {
    let Ok(entries) = std::fs::read_dir(library) else { return (0, 0) };
    entries
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()))
        .fold((0, 0), |(b, n), m| (b + m.len(), n + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(display_name(Path::new("/x/air_horn-01.mp3")), "Air horn 01");
        assert_eq!(display_name(Path::new("bruh.wav")), "Bruh");
    }

    #[test]
    fn rejects_traversal() {
        assert!(library_path(Path::new("/lib"), "../etc/passwd").is_err());
        assert!(library_path(Path::new("/lib"), "a/b.mp3").is_err());
        assert!(library_path(Path::new("/lib"), "abc.mp3").is_ok());
    }
}
