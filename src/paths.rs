//! Dónde guarda tsword sus cosas.
//!
//! - Datos (módulos instalados, con la misma estructura que una biblioteca
//!   SWORD: `mods.d/` y `modules/`): `~/.local/share/tsword/`
//! - Caché (catálogos descargados de los repositorios):
//!   `~/.cache/tsword/`
//!
//! `TSWORD_HOME` reemplaza ambos por `<dir>/data` y `<dir>/cache`.

use std::path::PathBuf;

fn home_override() -> Option<PathBuf> {
    std::env::var_os("TSWORD_HOME").map(PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    home_override()
        .map(|h| h.join("data"))
        .or_else(|| dirs::data_dir().map(|d| d.join("tsword")))
        .unwrap_or_else(|| PathBuf::from(".tsword/data"))
}

/// Las versiones anteriores se llamaban `console-word`: si sus carpetas
/// existen y las nuevas no, se mueven (módulos, estado y resaltados).
pub fn migrate_old_dirs() {
    if home_override().is_some() {
        return;
    }
    let pairs = [
        (dirs::data_dir(), data_dir()),
        (dirs::cache_dir(), cache_dir()),
    ];
    for (base, new) in pairs {
        let Some(old) = base.map(|d| d.join("console-word")) else { continue };
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}

pub fn cache_dir() -> PathBuf {
    home_override()
        .map(|h| h.join("cache"))
        .or_else(|| dirs::cache_dir().map(|d| d.join("tsword")))
        .unwrap_or_else(|| PathBuf::from(".tsword/cache"))
}
