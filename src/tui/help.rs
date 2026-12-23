//! La ayuda (`?` / `F1`), como la de tuinamp: secciones que se pliegan, la
//! del sitio donde se abrió primero, un buscador sobre todas y un cursor:
//! `Enter` sobre una tecla hace lo que hace.

use std::collections::HashSet;

use crate::i18n::t;

/// (teclas, clave de la descripción, qué hace `Enter`).
///
/// Lo que hace: `""` nada; `":cmd"` ejecuta el comando; `":cmd "` (con
/// espacio al final) lo deja escrito para completarlo; cualquier otra cosa
/// son las teclas que se pulsan (`^x` es `Ctrl-x`).
type Entry = (&'static str, &'static str, &'static str);

pub const SECTIONS: &[(&str, &[Entry])] = &[
    (
        "help.sec.move",
        &[
            ("j k", "help.jk", ""),
            ("w b  W B", "help.wb", ""),
            ("{ }", "help.chapter", ""),
            ("[[ ]]", "help.book", ""),
            ("gg G  12G", "help.gg", ""),
            ("^d ^u ^f ^b", "help.page", ""),
            ("^e ^y", "help.scroll", ""),
            ("H M L", "help.hml", ""),
            ("zz zt zb", "help.zz", "zz"),
            ("^o ^i", "help.jumps", ""),
            (":Jn 3:16  :16", "help.goto", ":"),
        ],
    ),
    (
        "help.sec.select",
        &[
            ("gv", "help.gv", "gv"),
            ("gb", "help.gb", "gb"),
            ("gc", "help.gc", "gc"),
            ("Tab  S-Tab", "help.sel_tab", ""),
            (":v MOD", "help.version", ":v "),
            (":vs  :sp", "help.vsplit", ":vs "),
        ],
    ),
    (
        "help.sec.search",
        &[
            ("/", "help.search", "/"),
            ("g/", "help.resume", "g/"),
            ("n N", "help.next", "n"),
            (":find TEXT", "help.find", ":find "),
            ("Tab  S-Tab", "help.find_version", ""),
            ("↑ ↓  ^p ^n", "help.find_move", ""),
            ("Esc  j k  i", "help.find_normal", ""),
        ],
    ),
    (
        "help.sec.study",
        &[
            ("K", "help.k", "K"),
            ("w b  Enter  ⌫", "help.links", ""),
            (":strong G26", "help.strong", ":strong "),
            ("/ G26", "help.strong_search", "/"),
            ("v V  y  Y", "help.visual", "v"),
            ("r1-5  ry rb rg ro ru  rx", "help.highlight", "r"),
            (":hl COLOR  :hl user #RRGGBB", "help.hl_cmd", ":hl "),
            ("m{a-z}  '{a-z}  ''", "help.marks", ""),
        ],
    ),
    (
        "help.sec.panes",
        &[
            ("^h ^j ^k ^l", "help.move", ""),
            ("^w v", "help.split_v", "^wv"),
            ("^w s", "help.split_s", "^ws"),
            ("^w q", "help.split_q", "^wq"),
            ("^w o", "help.split_o", "^wo"),
            ("^w b", "help.sync", "^wb"),
        ],
    ),
    (
        "help.sec.settings",
        &[
            ("Space ,", "help.settings", " ,"),
            (":theme  :theme NAME", "help.theme", ":theme"),
            ("s  :set strongs", "help.s", "s"),
            ("gd  :set nodict", "help.dict", "gd"),
            (":set dict=right|left|bottom", "help.dict_pos", ":set "),
            (":set nosync", "help.sync", ":set sync!"),
            (":lang en|es|pt|fr|it|de", "help.lang", ":lang "),
            ("gp", "help.gp", "gp"),
            (":set nocheckupdates", "help.updates", ":set "),
            (":dict NAME|all|auto", "help.dic", ":dict "),
        ],
    ),
    (
        "help.sec.general",
        &[("?  F1", "help.help", ""), (":  ↑ ↓", "help.history", ":"), (":about", "help.about", ":about"), ("Space q", "help.q", " q"), (":q", "help.quit", ":q")],
    ),
];

/// La sección que va primero según de dónde se abre.
pub const STUDY: usize = 3;

#[derive(Default)]
pub struct Help {
    pub filter: String,
    /// Escribiendo en el buscador.
    pub typing: bool,
    /// Fila del cursor y primera fila visible.
    pub cursor: usize,
    pub top: usize,
    /// Secciones plegadas.
    pub closed: HashSet<usize>,
    pub first: usize,
}

pub enum Row {
    Head { section: usize, count: usize, open: bool },
    Key { section: usize, entry: &'static Entry },
}

impl Row {
    pub fn section(&self) -> usize {
        match self {
            Row::Head { section, .. } | Row::Key { section, .. } => *section,
        }
    }
}

fn fold(s: &str) -> String {
    deunicode::deunicode(s).to_lowercase()
}

impl Help {
    pub fn new(first: usize) -> Help {
        Help { first, ..Help::default() }
    }

    /// Las filas que se ven. Buscando, solo las que tienen todas las
    /// palabras (en las teclas, la descripción o el nombre de la sección),
    /// con sus secciones abiertas.
    pub fn rows(&self) -> Vec<Row> {
        let words: Vec<String> = fold(&self.filter).split_whitespace().map(str::to_string).collect();
        let order = std::iter::once(self.first).chain((0..SECTIONS.len()).filter(|&i| i != self.first));
        let mut rows = Vec::new();
        for section in order {
            let (name, entries) = SECTIONS[section];
            let name = t(name);
            let found: Vec<&'static Entry> = entries
                .iter()
                .filter(|(keys, desc, _)| {
                    let hay = fold(&format!("{name} {keys} {}", t(desc)));
                    words.iter().all(|w| hay.contains(w.as_str()))
                })
                .collect();
            if found.is_empty() {
                continue;
            }
            let open = !words.is_empty() || !self.closed.contains(&section);
            rows.push(Row::Head { section, count: found.len(), open });
            if open {
                rows.extend(found.into_iter().map(|entry| Row::Key { section, entry }));
            }
        }
        rows
    }

    /// Tras cambiar la búsqueda: el cursor en la primera coincidencia.
    pub fn reset(&mut self) {
        self.cursor = usize::from(!self.filter.is_empty());
        self.top = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        for file in [include_str!("../../locales/es.ftl"), include_str!("../../locales/en.ftl")] {
            let has = |key: &str| file.lines().any(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key));
            for (name, entries) in SECTIONS {
                assert!(has(name), "{name}");
                for (_, desc, _) in *entries {
                    assert!(has(desc), "{desc}");
                }
            }
        }
    }

    #[test]
    fn search_finds_settings_and_folding_hides_keys() {
        let mut help = Help::new(STUDY);
        assert_eq!(help.rows()[0].section(), STUDY);
        help.filter = "settings".into();
        assert!(help.rows().iter().any(|r| matches!(r, Row::Key { entry, .. } if entry.0 == "gp")));
        help.filter.clear();
        let all = help.rows().len();
        help.closed.insert(STUDY);
        assert_eq!(help.rows().len(), all - SECTIONS[STUDY].1.len());
    }
}
