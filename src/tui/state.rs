//! Lo que la TUI recuerda entre sesiones (`<datos>/state.txt`): versión,
//! posición, paneles y cómo se dividen, marcadores y opciones. Formato `clave=valor`.

use std::collections::BTreeMap;
use std::fs;

use crate::paths;

#[derive(Default, Debug)]
pub struct Saved {
    /// Módulos abiertos (uno por panel).
    pub modules: Vec<String>,
    /// Cómo se dividen los paneles (`split::Node::encode`).
    pub layout: Option<String>,
    /// Posición de los paneles enlazados, como `OSIS.capítulo.versículo`.
    pub pos: Option<String>,
    /// Posición de cada panel suelto (`free.N=`), por índice en `modules`.
    pub free: BTreeMap<usize, String>,
    pub strongs: bool,
    /// Diccionario fijo en pantallas anchas.
    pub dict: bool,
    pub marks: BTreeMap<char, String>,
    /// Clave del tema de colores.
    pub theme: Option<String>,
}

fn path() -> std::path::PathBuf {
    paths::data_dir().join("state.txt")
}

pub fn load() -> Saved {
    let mut s = Saved { strongs: false, dict: true, ..Default::default() };
    let Ok(text) = fs::read_to_string(path()) else { return s };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "modules" => s.modules = v.split(',').map(str::to_string).filter(|m| !m.is_empty()).collect(),
            "pos" => s.pos = Some(v),
            "layout" => s.layout = Some(v),
            "strongs" => s.strongs = v == "1",
            "dict" => s.dict = v == "1",
            "theme" => s.theme = Some(v),
            k => {
                if let Some(i) = k.strip_prefix("free.").and_then(|i| i.parse().ok()) {
                    s.free.insert(i, v);
                } else if let Some(c) = k.strip_prefix("mark.").and_then(|m| m.chars().next()) {
                    s.marks.insert(c, v);
                }
            }
        }
    }
    s
}

pub fn save(s: &Saved) {
    let mut out = String::from("# console-word: estado de la TUI\n");
    out.push_str(&format!("modules={}\n", s.modules.join(",")));
    if let Some(l) = &s.layout {
        out.push_str(&format!("layout={l}\n"));
    }
    if let Some(p) = &s.pos {
        out.push_str(&format!("pos={p}\n"));
    }
    for (i, p) in &s.free {
        out.push_str(&format!("free.{i}={p}\n"));
    }
    out.push_str(&format!("strongs={}\n", u8::from(s.strongs)));
    out.push_str(&format!("dict={}\n", u8::from(s.dict)));
    if let Some(t) = &s.theme {
        out.push_str(&format!("theme={t}\n"));
    }
    for (c, p) in &s.marks {
        out.push_str(&format!("mark.{c}={p}\n"));
    }
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(p, out);
}
