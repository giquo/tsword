//! Traducciones de la interfaz. Los textos viven en `locales/<idioma>.ftl`
//! (formato simple `clave = texto`, con `{nombre}` como marcador) y se
//! incrustan en el binario.

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().get(..2)? {
            "es" => Some(Lang::Es),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

struct Catalog {
    lang: Lang,
    es: HashMap<&'static str, String>,
    en: HashMap<&'static str, String>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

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

/// Idioma de la interfaz: el pedido con `--ui-lang`, si no
/// `CONSOLE_WORD_LANG`, y español por defecto.
pub fn init(explicit: Option<&str>) {
    let lang = explicit
        .and_then(Lang::parse)
        .or_else(|| std::env::var("CONSOLE_WORD_LANG").ok().as_deref().and_then(Lang::parse))
        .unwrap_or(Lang::Es);
    let _ = CATALOG.set(Catalog {
        lang,
        es: parse(include_str!("../locales/es.ftl")),
        en: parse(include_str!("../locales/en.ftl")),
    });
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| Catalog {
        lang: Lang::Es,
        es: parse(include_str!("../locales/es.ftl")),
        en: parse(include_str!("../locales/en.ftl")),
    })
}

pub fn lang() -> Lang {
    catalog().lang
}

/// Texto traducido para `key`; si falta en el idioma actual se usa el
/// español, y si tampoco existe, la clave misma.
pub fn t(key: &str) -> String {
    let c = catalog();
    let primary = match c.lang {
        Lang::Es => &c.es,
        Lang::En => &c.en,
    };
    primary
        .get(key)
        .or_else(|| c.es.get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

/// Como [`t`], reemplazando cada `{nombre}` por su valor.
pub fn tf(key: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut s = t(key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), &value.to_string());
    }
    s
}
