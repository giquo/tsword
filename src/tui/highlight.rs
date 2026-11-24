//! Versículos resaltados (`<datos>/highlights.txt`). Se guardan por
//! referencia OSIS (`John.3.16=amarillo`), no por versión: el mismo
//! versículo se ve resaltado en todas las Biblias, igual que los paneles
//! enlazados pasan de una a otra por el nombre del libro.

use std::collections::BTreeMap;
use std::fs;

use ratatui::style::{Color, Style};

use crate::i18n::t;
use crate::paths;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Yellow,
    Blue,
    Green,
    Orange,
    /// El color que elige el usuario (`:hl user #rrggbb`).
    User,
}

pub const MARKS: [Mark; 5] = [Mark::Yellow, Mark::Blue, Mark::Green, Mark::Orange, Mark::User];

impl Mark {
    /// Nombre en `highlights.txt`; el visible es `hl.<key>`.
    pub fn key(self) -> &'static str {
        match self {
            Mark::Yellow => "amarillo",
            Mark::Blue => "azul",
            Mark::Green => "verde",
            Mark::Orange => "naranja",
            Mark::User => "user",
        }
    }

    pub fn name(self) -> String {
        t(&format!("hl.{}", self.key()))
    }

    /// Por nombre en español o inglés, sin importar mayúsculas.
    pub fn parse(s: &str) -> Option<Mark> {
        Some(match s.trim().to_lowercase().as_str() {
            "amarillo" | "yellow" => Mark::Yellow,
            "azul" | "blue" => Mark::Blue,
            "verde" | "green" => Mark::Green,
            "naranja" | "orange" => Mark::Orange,
            "user" | "usuario" | "propio" => Mark::User,
            _ => return None,
        })
    }

    /// La tecla tras `r`: `1`-`5` o la inicial (en español o inglés).
    pub fn from_key(c: char) -> Option<Mark> {
        Some(match c {
            '1' | 'a' | 'y' => Mark::Yellow,
            '2' | 'z' | 'b' => Mark::Blue,
            '3' | 'v' | 'g' => Mark::Green,
            '4' | 'n' | 'o' => Mark::Orange,
            '5' | 'u' => Mark::User,
            _ => return None,
        })
    }
}

/// Los colores de resaltado para un tipo de tema: fondos apagados para los
/// oscuros (el texto claro se sigue leyendo) y pasteles para los claros.
pub struct Tones {
    pub yellow: Color,
    pub blue: Color,
    pub green: Color,
    pub orange: Color,
    /// El de `user` mientras no se elija otro.
    pub user: Color,
    /// Para temas oscuros: decide el color de la letra sobre el del usuario.
    pub dark: bool,
}

pub const DARK: Tones = Tones {
    yellow: Color::Rgb(92, 80, 18),
    blue: Color::Rgb(26, 62, 108),
    green: Color::Rgb(30, 82, 44),
    orange: Color::Rgb(112, 58, 16),
    user: Color::Rgb(84, 44, 100),
    dark: true,
};

/// Para los temas claros (aún no hay ninguno).
#[allow(dead_code)]
pub const LIGHT: Tones = Tones {
    yellow: Color::Rgb(255, 238, 140),
    blue: Color::Rgb(190, 222, 255),
    green: Color::Rgb(198, 238, 190),
    orange: Color::Rgb(255, 210, 160),
    user: Color::Rgb(232, 204, 250),
    dark: false,
};

impl Tones {
    pub fn color(&self, m: Mark, user: Option<(u8, u8, u8)>) -> Color {
        match m {
            Mark::Yellow => self.yellow,
            Mark::Blue => self.blue,
            Mark::Green => self.green,
            Mark::Orange => self.orange,
            Mark::User => user.map(|(r, g, b)| Color::Rgb(r, g, b)).unwrap_or(self.user),
        }
    }

    /// Estilo del texto resaltado. Si el color del usuario es muy claro
    /// para un tema oscuro (o al revés), la letra pasa al color opuesto.
    pub fn style(&self, m: Mark, user: Option<(u8, u8, u8)>) -> Style {
        let dark = self.dark;
        let st = Style::new().bg(self.color(m, user));
        match (m, user) {
            (Mark::User, Some(rgb)) => {
                let light = luma(rgb) > 0.55;
                if light && dark {
                    st.fg(Color::Rgb(20, 20, 20))
                } else if !light && !dark {
                    st.fg(Color::Rgb(240, 240, 240))
                } else {
                    st
                }
            }
            _ => st,
        }
    }
}

fn luma((r, g, b): (u8, u8, u8)) -> f32 {
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

/// `#rrggbb` o `rrggbb`.
pub fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((c(0)?, c(2)?, c(4)?))
}

#[derive(Default)]
pub struct Store {
    /// `OSIS.capítulo.versículo` → color.
    pub verses: BTreeMap<String, Mark>,
    pub user: Option<(u8, u8, u8)>,
}

fn path() -> std::path::PathBuf {
    paths::data_dir().join("highlights.txt")
}

impl Store {
    pub fn load() -> Store {
        let mut s = Store::default();
        let Ok(text) = fs::read_to_string(path()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k.starts_with('#') {
                continue;
            }
            if k == "user" {
                s.user = parse_hex(v);
            } else if let Some(m) = Mark::parse(v) {
                s.verses.insert(k.to_string(), m);
            }
        }
        s
    }

    pub fn save(&self) {
        let mut out = String::from("# console-word: versículos resaltados (OSIS.capítulo.versículo=color)\n");
        if let Some((r, g, b)) = self.user {
            out.push_str(&format!("user=#{r:02x}{g:02x}{b:02x}\n"));
        }
        for (k, m) in &self.verses {
            out.push_str(&format!("{k}={}\n", m.key()));
        }
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(p, out);
    }

    pub fn get(&self, key: &str) -> Option<Mark> {
        self.verses.get(key).copied()
    }

    /// Pone `mark` en `keys`; si ya lo tenían todos, se lo quita. `None`
    /// quita el resaltado. Devuelve si quedaron resaltados. No guarda.
    pub fn apply(&mut self, keys: &[String], mark: Option<Mark>) -> bool {
        let toggle_off = mark.is_some_and(|m| keys.iter().all(|k| self.get(k) == Some(m)));
        let set = if toggle_off { None } else { mark };
        for k in keys {
            match set {
                Some(m) => {
                    self.verses.insert(k.clone(), m);
                }
                None => {
                    self.verses.remove(k);
                }
            }
        }
        set.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_keys_and_hex() {
        assert_eq!(Mark::parse("Yellow"), Some(Mark::Yellow));
        assert_eq!(Mark::parse("naranja"), Some(Mark::Orange));
        assert_eq!(Mark::from_key('3'), Some(Mark::Green));
        assert_eq!(Mark::from_key('z'), Some(Mark::Blue));
        assert_eq!(parse_hex("#ff8000"), Some((255, 128, 0)));
        assert_eq!(parse_hex("ff80"), None);
        assert_eq!(parse_hex("zzzzzz"), None);
    }

    #[test]
    fn same_color_twice_toggles_off() {
        let mut s = Store::default();
        let keys = vec!["John.3.16".to_string(), "John.3.17".to_string()];
        assert!(s.apply(&keys, Some(Mark::Blue)));
        assert_eq!(s.get("John.3.17"), Some(Mark::Blue));
        // Si solo uno lo tenía, se pinta el otro en vez de quitar.
        s.verses.remove("John.3.16");
        assert!(s.apply(&keys, Some(Mark::Blue)));
        assert!(!s.apply(&keys, Some(Mark::Blue)));
        assert!(s.verses.is_empty());
    }
}
