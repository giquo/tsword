//! Dónde guarda console-word sus cosas.
//!
//! - Datos (módulos instalados, con la misma estructura que una biblioteca
//!   SWORD: `mods.d/` y `modules/`): `~/.local/share/console-word/`
//! - Caché (catálogos descargados de los repositorios):
//!   `~/.cache/console-word/`
//!
//! `CONSOLE_WORD_HOME` reemplaza ambos por `<dir>/data` y `<dir>/cache`.

use std::path::PathBuf;

fn home_override() -> Option<PathBuf> {
    std::env::var_os("CONSOLE_WORD_HOME").map(PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    home_override()
        .map(|h| h.join("data"))
        .or_else(|| dirs::data_dir().map(|d| d.join("console-word")))
        .unwrap_or_else(|| PathBuf::from(".console-word/data"))
}

pub fn cache_dir() -> PathBuf {
    home_override()
        .map(|h| h.join("cache"))
        .or_else(|| dirs::cache_dir().map(|d| d.join("console-word")))
        .unwrap_or_else(|| PathBuf::from(".console-word/cache"))
}
