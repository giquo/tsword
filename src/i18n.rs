//! Traducciones de la interfaz. Los textos viven en `locales/<idioma>.ftl`
//! (formato simple `clave = texto`, con `{nombre}` como marcador) y se
//! incrustan en el binario.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Es,
    Pt,
    Fr,
    It,
    De,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::En, Lang::Es, Lang::Pt, Lang::Fr, Lang::It, Lang::De];

    pub fn code(self) -> &'static str {
        ["en", "es", "pt", "fr", "it", "de"][self as usize]
    }

    /// El nombre del idioma, en ese idioma.
    pub fn name(self) -> &'static str {
        ["English", "Español", "Português", "Français", "Italiano", "Deutsch"][self as usize]
    }

    /// Por el código, o un locale que empiece por él (`pt_BR.UTF-8`).
    pub fn parse(s: &str) -> Option<Lang> {
        let code = s.get(..2)?.to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// El del sistema, según las variables de siempre; inglés si no es
    /// ninguno de los que hay.
    pub fn system() -> Lang {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty())
            .and_then(|v| Lang::parse(&v))
            .unwrap_or(Lang::En)
    }

    fn source(self) -> &'static str {
        match self {
            Lang::En => include_str!("../locales/en.ftl"),
            Lang::Es => include_str!("../locales/es.ftl"),
            Lang::Pt => include_str!("../locales/pt.ftl"),
            Lang::Fr => include_str!("../locales/fr.ftl"),
            Lang::It => include_str!("../locales/it.ftl"),
            Lang::De => include_str!("../locales/de.ftl"),
        }
    }
}

/// El idioma en uso (su índice en `Lang::ALL`); `:lang` lo cambia.
static CURRENT: AtomicU8 = AtomicU8::new(Lang::Es as u8);
static CATALOGS: OnceLock<[HashMap<&'static str, String>; 6]> = OnceLock::new();

fn parse(src: &'static str) -> HashMap<&'static str, String> {
    let mut map = HashMap::new();
    for line in src.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim(), v.trim().replace("\\n", "\n"));
        }
    }
    map
}

fn catalog(lang: Lang) -> &'static HashMap<&'static str, String> {
    &CATALOGS.get_or_init(|| Lang::ALL.map(|l| parse(l.source())))[lang as usize]
}

/// Idioma de la interfaz: el pedido con `--ui-lang`, si no `TSWORD_LANG`,
/// y si no el guardado (o el del sistema).
pub fn init(explicit: Option<&str>, saved: Lang) {
    let lang = explicit
        .and_then(Lang::parse)
        .or_else(|| std::env::var("TSWORD_LANG").ok().as_deref().and_then(Lang::parse))
        .unwrap_or(saved);
    set(lang);
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

/// Texto traducido para `key`; si falta en el idioma actual se usa el
/// inglés, y si tampoco existe, la clave misma.
pub fn t(key: &str) -> String {
    catalog(lang()).get(key).or_else(|| catalog(Lang::En).get(key)).cloned().unwrap_or_else(|| key.to_string())
}

/// Como [`t`], reemplazando cada `{nombre}` por su valor.
pub fn tf(key: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut s = t(key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), &value.to_string());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<&str> {
        let mut found: Vec<&str> = s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_language_has_every_text() {
        let en = catalog(Lang::En);
        for lang in Lang::ALL {
            let other = catalog(lang);
            for (key, text) in en {
                let Some(translated) = other.get(key) else { panic!("{}: falta {key}", lang.code()) };
                // `{a-z}` no es un marcador, pero debe seguir igual.
                assert_eq!(placeholders(translated), placeholders(text), "{}: {key}", lang.code());
            }
            for key in other.keys() {
                assert!(en.contains_key(key), "{}: sobra {key}", lang.code());
            }
        }
    }
}
