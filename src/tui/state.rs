//! Lo que la TUI recuerda entre sesiones (`<datos>/state.txt`): versiones,
//! distribución de los paneles, posiciones, foco, panel Strong, marcadores,
//! historial de saltos y opciones. Formato `clave=valor`.
//!
//! Se guarda mientras la TUI está abierta (cuando algo cambia) y al salir,
//! así que también sobrevive a cerrar la ventana de la terminal.

use crate::i18n::Lang;
use std::collections::BTreeMap;
use std::fs;

use crate::paths;

/// Dónde va el panel del diccionario (`:set dict=…`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DictPos {
    #[default]
    Right,
    Left,
    Bottom,
}

impl DictPos {
    pub fn parse(s: &str) -> Option<DictPos> {
        match s {
            "derecha" | "right" => Some(DictPos::Right),
            "izquierda" | "left" => Some(DictPos::Left),
            "abajo" | "bottom" => Some(DictPos::Bottom),
            _ => None,
        }
    }

    /// Cómo se guarda.
    fn key(self) -> &'static str {
        match self {
            DictPos::Right => "right",
            DictPos::Left => "left",
            DictPos::Bottom => "bottom",
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Saved {
    /// Módulos abiertos (uno por panel).
    pub modules: Vec<String>,
    /// Distribución de los paneles (ver `split::Node::encode`).
    pub layout: Option<String>,
    /// Panel con foco.
    pub focus: usize,
    /// Posición de los paneles enlazados, como `OSIS.capítulo.versículo`.
    pub pos: Option<String>,
    /// Posición de cada panel suelto (`free.N=`), por índice en `modules`.
    pub free: BTreeMap<usize, String>,
    /// Primera línea visible de cada panel (`scroll.N=`).
    pub scroll: BTreeMap<usize, usize>,
    /// Palabra bajo el cursor en el panel con foco.
    pub word: Option<usize>,
    pub strongs: bool,
    /// Diccionario fijo en pantallas anchas.
    pub dict: bool,
    pub dict_pos: DictPos,
    /// Diccionario Strong elegido con `:dict`: un módulo o `*` (todos); sin
    /// él, los del idioma de la interfaz.
    pub dictionary: Option<String>,
    /// Consultar si hay versiones nuevas; cuándo se hizo, qué se encontró y
    /// de cuál ya se avisó.
    pub check_updates: bool,
    pub update_checked: Option<u64>,
    pub update_latest: Option<String>,
    pub update_told: Option<String>,
    /// Clave del tema de colores.
    pub theme: Option<String>,
    /// Idioma de la interfaz.
    pub lang: Option<String>,
    /// Comandos escritos con `:`, del más antiguo al último.
    pub commands: Vec<String>,
    /// Entrada abierta en el panel Strong: números, palabra y desplazamiento.
    pub strong: Vec<String>,
    pub strong_word: Option<String>,
    pub strong_scroll: usize,
    pub marks: BTreeMap<char, String>,
    /// Historial de saltos (`Ctrl-o` / `Ctrl-i`) y dónde se está en él.
    pub jumps: Vec<String>,
    pub jump_idx: usize,
    /// Última búsqueda con `/` (`true`) o `?` (`false`).
    pub search: Option<(String, bool)>,
}

fn path() -> std::path::PathBuf {
    paths::data_dir().join("state.txt")
}

fn list(v: &str) -> Vec<String> {
    v.split(',').map(str::to_string).filter(|m| !m.is_empty()).collect()
}

pub fn parse(text: &str) -> Saved {
    let mut s = Saved { dict: true, check_updates: true, ..Default::default() };
    let mut search_forward = true;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "modules" => s.modules = list(&v),
            "layout" => s.layout = Some(v),
            "focus" => s.focus = v.parse().unwrap_or(0),
            "pos" => s.pos = Some(v),
            "word" => s.word = v.parse().ok(),
            "strongs" => s.strongs = v == "1",
            "dict" => s.dict = v == "1",
            "update.check" => s.check_updates = v == "1",
            "update.checked" => s.update_checked = v.parse().ok(),
            "update.latest" => s.update_latest = Some(v),
            "update.told" => s.update_told = Some(v),
            "dict.pos" => s.dict_pos = DictPos::parse(&v).unwrap_or_default(),
            "theme" => s.theme = Some(v),
            "lang" => s.lang = Some(v),
            "command" => s.commands.push(v),
            "dict.module" => s.dictionary = Some(v),
            "strong" => s.strong = list(&v),
            "strong.word" => s.strong_word = Some(v),
            "strong.scroll" => s.strong_scroll = v.parse().unwrap_or(0),
            "jumps" => s.jumps = list(&v),
            "jump_idx" => s.jump_idx = v.parse().unwrap_or(0),
            // La búsqueda se guarda tal cual, con sus espacios.
            "search" => s.search = Some((line.split_once('=').map(|x| x.1).unwrap_or("").to_string(), true)),
            "search.forward" => search_forward = v == "1",
            k => {
                if let Some(i) = k.strip_prefix("free.").and_then(|i| i.parse().ok()) {
                    s.free.insert(i, v);
                } else if let Some(i) = k.strip_prefix("scroll.").and_then(|i| i.parse().ok()) {
                    s.scroll.insert(i, v.parse().unwrap_or(0));
                } else if let Some(c) = k.strip_prefix("mark.").and_then(|m| m.chars().next()) {
                    s.marks.insert(c, v);
                }
            }
        }
    }
    if let Some(q) = &mut s.search {
        q.1 = search_forward;
    }
    s
}

/// El idioma guardado. Sin él: español si ya se usaba tsword (era el único
/// por defecto), y si es la primera vez, el del sistema.
pub fn language(s: &Saved) -> Lang {
    let used = || path().exists();
    s.lang.as_deref().and_then(Lang::parse).unwrap_or_else(|| if used() { Lang::Es } else { Lang::system() })
}

pub fn load() -> Saved {
    parse(&fs::read_to_string(path()).unwrap_or_default())
}

pub fn encode(s: &Saved) -> String {
    let mut out = String::from("# tsword: estado de la TUI\n");
    let mut put = |k: &str, v: &dyn std::fmt::Display| out.push_str(&format!("{k}={v}\n"));
    put("modules", &s.modules.join(","));
    if let Some(l) = &s.layout {
        put("layout", l);
    }
    put("focus", &s.focus);
    if let Some(p) = &s.pos {
        put("pos", p);
    }
    for (i, p) in &s.free {
        put(&format!("free.{i}"), p);
    }
    for (i, n) in &s.scroll {
        put(&format!("scroll.{i}"), n);
    }
    if let Some(w) = s.word {
        put("word", &w);
    }
    put("strongs", &u8::from(s.strongs));
    put("dict", &u8::from(s.dict));
    put("update.check", &u8::from(s.check_updates));
    if let Some(n) = s.update_checked {
        put("update.checked", &n);
    }
    if let Some(v) = &s.update_latest {
        put("update.latest", v);
    }
    if let Some(v) = &s.update_told {
        put("update.told", v);
    }
    put("dict.pos", &s.dict_pos.key());
    if let Some(d) = &s.dictionary {
        put("dict.module", d);
    }
    if let Some(t) = &s.theme {
        put("theme", t);
    }
    if let Some(l) = &s.lang {
        put("lang", l);
    }
    for c in &s.commands {
        put("command", c);
    }
    if !s.strong.is_empty() {
        put("strong", &s.strong.join(","));
        if let Some(w) = &s.strong_word {
            put("strong.word", w);
        }
        put("strong.scroll", &s.strong_scroll);
    }
    for (c, p) in &s.marks {
        put(&format!("mark.{c}"), p);
    }
    if !s.jumps.is_empty() {
        put("jumps", &s.jumps.join(","));
        put("jump_idx", &s.jump_idx);
    }
    if let Some((q, fwd)) = &s.search
        && !q.contains('\n')
    {
        put("search", q);
        put("search.forward", &u8::from(*fwd));
    }
    out
}

/// Escribe el estado; primero en un archivo temporal, para no dejar uno a
/// medias si el programa muere a mitad de camino.
pub fn write(text: &str) {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("txt.tmp");
    if fs::write(&tmp, text).is_ok() {
        let _ = fs::rename(&tmp, &p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Saved {
            modules: vec!["RVR1960".into(), "KJV".into()],
            layout: Some("c(0,1)".into()),
            focus: 1,
            pos: Some("John.3.16".into()),
            word: Some(4),
            strongs: true,
            dict: false,
            check_updates: false,
            update_checked: Some(1_700_000_000),
            update_latest: Some("0.0.9".into()),
            update_told: Some("0.0.9".into()),
            dict_pos: DictPos::Left,
            dictionary: Some("Strong-ES".into()),
            theme: Some("bosque".into()),
            strong: vec!["G26".into(), "G25".into()],
            strong_word: Some("amor".into()),
            strong_scroll: 3,
            jumps: vec!["Gen.1.1".into(), "Rom.8.28".into()],
            jump_idx: 1,
            search: Some(("de tal manera ".into(), false)),
            ..Default::default()
        };
        s.free.insert(1, "Rom.11.33".into());
        s.scroll.insert(0, 12);
        s.marks.insert('a', "Ps.23.1".into());
        assert_eq!(parse(&encode(&s)), s);
    }

    #[test]
    fn old_files_still_load() {
        let s = parse("modules=RVR1960\npos=Rom.9.23\nstrongs=0\n");
        assert_eq!(s.modules, ["RVR1960"]);
        assert_eq!(s.layout, None);
        assert_eq!(s.focus, 0);
        assert!(s.dict);
    }
}
