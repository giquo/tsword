//! Temas de colores de la TUI. El tema activo es global (como el idioma):
//! `current()` lo da y `set()` lo cambia. Se elige con `:tema` y se guarda
//! en `state.txt`.

use std::sync::atomic::{AtomicUsize, Ordering};

use ratatui::style::{Color, Modifier, Style};

use super::highlight::{self, Tones};
use super::text;
use crate::i18n::t;

pub struct Palette {
    /// Nombre para `:tema` y `state.txt`; el visible es `theme.<key>`.
    pub key: &'static str,
    /// Fondo de la pantalla, que asoma entre los paneles.
    pub base: Color,
    /// Fondo de cada panel, y del que tiene el foco.
    pub panel: Color,
    pub panel_focus: Color,
    /// Fondo de las ventanas flotantes (paquetes, ayuda, :find, temas).
    pub overlay: Color,
    /// Texto normal, texto apagado (títulos sin foco, números) y acento.
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    /// Barra de estado.
    pub bar: Color,
    /// Fila elegida en una lista, con y sin foco.
    pub sel: Color,
    pub sel_dim: Color,
    /// Fondo del versículo actual, de la palabra bajo el cursor y de la
    /// selección del modo visual.
    pub verse: Color,
    pub cursor: Color,
    pub selection: Color,
    pub heading: Color,
    pub jesus: Color,
    pub strong: Color,
    /// Colores de resaltado: `highlight::DARK` o `highlight::LIGHT`.
    pub hl: &'static Tones,
}

impl Palette {
    pub fn name(&self) -> String {
        t(&format!("theme.{}", self.key))
    }

    /// Estilos del texto bíblico con estos colores.
    pub fn text(&self) -> text::Theme {
        text::Theme {
            text: Style::new().fg(self.fg),
            jesus: Style::new().fg(self.jesus),
            added: Style::new().add_modifier(Modifier::ITALIC),
            heading: Style::new().fg(self.heading).add_modifier(Modifier::BOLD),
            strong: Style::new().fg(self.strong).add_modifier(Modifier::DIM),
            number: Style::new().fg(self.dim),
            number_current: Style::new().fg(self.accent).add_modifier(Modifier::BOLD),
            verse: Style::new().bg(self.verse),
            cursor: Style::new().bg(self.cursor),
            selection: Style::new().bg(self.selection),
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

pub const THEMES: &[Palette] = &[
    // El de siempre: colores con nombre de la terminal sobre gris azulado.
    Palette {
        key: "noche",
        base: rgb(16, 17, 21),
        panel: rgb(26, 28, 35),
        panel_focus: rgb(31, 34, 42),
        overlay: rgb(38, 41, 51),
        fg: Color::Reset,
        dim: Color::DarkGray,
        accent: Color::Yellow,
        bar: rgb(40, 40, 48),
        sel: rgb(68, 76, 92),
        sel_dim: rgb(42, 46, 57),
        verse: rgb(40, 44, 56),
        cursor: rgb(68, 76, 92),
        selection: rgb(58, 52, 86),
        heading: Color::Cyan,
        jesus: Color::Red,
        strong: Color::Yellow,
        hl: &highlight::DARK,
    },
    Palette {
        key: "bosque",
        base: rgb(13, 19, 15),
        panel: rgb(21, 31, 24),
        panel_focus: rgb(26, 38, 29),
        overlay: rgb(33, 47, 37),
        fg: rgb(214, 222, 205),
        dim: rgb(104, 124, 106),
        accent: rgb(166, 209, 137),
        bar: rgb(30, 44, 34),
        sel: rgb(58, 84, 64),
        sel_dim: rgb(36, 52, 40),
        verse: rgb(34, 50, 38),
        cursor: rgb(66, 96, 72),
        selection: rgb(72, 60, 92),
        heading: rgb(214, 190, 120),
        jesus: rgb(228, 120, 110),
        strong: rgb(160, 190, 120),
        hl: &highlight::DARK,
    },
    Palette {
        key: "oceano",
        base: rgb(10, 16, 27),
        panel: rgb(17, 27, 43),
        panel_focus: rgb(21, 34, 53),
        overlay: rgb(29, 43, 65),
        fg: rgb(204, 216, 232),
        dim: rgb(98, 116, 142),
        accent: rgb(102, 204, 230),
        bar: rgb(24, 38, 60),
        sel: rgb(46, 72, 108),
        sel_dim: rgb(30, 46, 70),
        verse: rgb(29, 45, 71),
        cursor: rgb(52, 82, 122),
        selection: rgb(70, 56, 110),
        heading: rgb(150, 176, 250),
        jesus: rgb(240, 128, 128),
        strong: rgb(120, 176, 206),
        hl: &highlight::DARK,
    },
    Palette {
        key: "vino",
        base: rgb(21, 12, 17),
        panel: rgb(33, 19, 27),
        panel_focus: rgb(40, 24, 33),
        overlay: rgb(52, 32, 44),
        fg: rgb(232, 214, 220),
        dim: rgb(134, 104, 116),
        accent: rgb(236, 160, 182),
        bar: rgb(50, 28, 40),
        sel: rgb(86, 48, 68),
        sel_dim: rgb(52, 32, 44),
        verse: rgb(54, 32, 45),
        cursor: rgb(98, 56, 78),
        selection: rgb(70, 60, 102),
        heading: rgb(232, 192, 120),
        jesus: rgb(255, 120, 120),
        strong: rgb(204, 150, 172),
        hl: &highlight::DARK,
    },
    Palette {
        key: "sepia",
        base: rgb(23, 18, 13),
        panel: rgb(35, 28, 21),
        panel_focus: rgb(42, 34, 25),
        overlay: rgb(54, 44, 33),
        fg: rgb(232, 220, 196),
        dim: rgb(140, 124, 100),
        accent: rgb(232, 166, 90),
        bar: rgb(52, 42, 31),
        sel: rgb(86, 70, 50),
        sel_dim: rgb(56, 46, 34),
        verse: rgb(56, 45, 33),
        cursor: rgb(100, 80, 56),
        selection: rgb(80, 62, 90),
        heading: rgb(204, 184, 112),
        jesus: rgb(222, 110, 90),
        strong: rgb(194, 162, 110),
        hl: &highlight::DARK,
    },
    // Alto contraste: negro puro y grises neutros.
    Palette {
        key: "carbon",
        base: rgb(0, 0, 0),
        panel: rgb(18, 18, 18),
        panel_focus: rgb(26, 26, 26),
        overlay: rgb(36, 36, 36),
        fg: rgb(242, 242, 242),
        dim: rgb(130, 130, 130),
        accent: rgb(255, 210, 0),
        bar: rgb(34, 34, 34),
        sel: rgb(72, 72, 72),
        sel_dim: rgb(42, 42, 42),
        verse: rgb(40, 40, 40),
        cursor: rgb(84, 84, 84),
        selection: rgb(62, 52, 94),
        heading: rgb(120, 200, 255),
        jesus: rgb(255, 92, 92),
        strong: rgb(206, 206, 120),
        hl: &highlight::DARK,
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn current() -> &'static Palette {
    &THEMES[index()]
}

pub fn index() -> usize {
    CURRENT.load(Ordering::Relaxed).min(THEMES.len() - 1)
}

pub fn set(i: usize) {
    CURRENT.store(i.min(THEMES.len() - 1), Ordering::Relaxed);
}

/// Busca un tema por su clave o por su nombre visible, sin importar
/// mayúsculas ni tildes («oceano», «Océano», «ocean»).
pub fn find(name: &str) -> Option<usize> {
    let norm = |s: &str| {
        s.to_lowercase()
            .chars()
            .map(|c| match c {
                'á' => 'a',
                'é' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' => 'u',
                c => c,
            })
            .collect::<String>()
    };
    let n = norm(name.trim());
    if n.is_empty() {
        return None;
    }
    THEMES.iter().position(|p| norm(p.key) == n || norm(&p.name()) == n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_by_key_ignores_case_and_accents() {
        assert_eq!(find("Océano"), Some(2));
        assert_eq!(find("CARBÓN"), Some(5));
        assert_eq!(find("nada"), None);
    }
}
