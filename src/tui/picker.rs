//! Los selectores de cada panel: versión, libro y capítulo. Aquí están el
//! filtrado y la selección; el dibujo va en `ui.rs`.

use ratatui::layout::{Position, Rect};

use crate::sword::books;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Version,
    Book,
    Chapter,
}

impl Kind {
    /// El selector siguiente (`delta` 1) o anterior (-1), dando la vuelta.
    pub fn step(self, delta: i32) -> Kind {
        const ALL: [Kind; 3] = [Kind::Version, Kind::Book, Kind::Chapter];
        ALL[(self as i32 + delta).rem_euclid(3) as usize]
    }
}

pub struct Item {
    pub label: String,
    /// Formas normalizadas por las que se puede filtrar.
    keys: Vec<String>,
}

impl Item {
    pub fn new(label: String, mut keys: Vec<String>) -> Item {
        keys.push(books::norm(&label));
        Item { label, keys }
    }
}

pub struct Picker {
    pub kind: Kind,
    pub items: Vec<Item>,
    pub query: String,
    /// Índices de `items` que pasan el filtro, los mejores primero.
    pub matches: Vec<usize>,
    /// Posición dentro de `matches`.
    pub selected: usize,
    /// El elemento en el que está el panel.
    pub current: usize,
    /// Columnas de la cuadrícula de capítulos y primera fila visible; las
    /// pone el dibujo.
    pub columns: usize,
    pub offset: usize,
    /// El desplegable y su lista en el último dibujo.
    pub area: Rect,
    pub body: Rect,
}

impl Picker {
    pub fn new(kind: Kind, items: Vec<Item>, current: usize) -> Picker {
        let matches = (0..items.len()).collect();
        let selected = current.min(items.len().saturating_sub(1));
        Picker { kind, items, query: String::new(), matches, selected, current, columns: 1, offset: 0, area: Rect::default(), body: Rect::default() }
    }

    /// Vuelve a filtrar: primero las coincidencias exactas, luego las que
    /// empiezan así y luego (salvo en capítulos) las que lo contienen.
    pub fn refresh(&mut self) {
        let q = books::norm(&self.query);
        self.offset = 0;
        if q.is_empty() {
            self.matches = (0..self.items.len()).collect();
            self.selected = self.current.min(self.items.len().saturating_sub(1));
            return;
        }
        let rank = |item: &Item| {
            if item.keys.contains(&q) {
                Some(0)
            } else if item.keys.iter().any(|k| k.starts_with(&q)) {
                Some(1)
            } else if self.kind != Kind::Chapter && item.keys.iter().any(|k| k.contains(&q)) {
                Some(2)
            } else {
                None
            }
        };
        let mut found: Vec<(u8, usize)> =
            self.items.iter().enumerate().filter_map(|(i, item)| Some((rank(item)?, i))).collect();
        found.sort_unstable();
        self.matches = found.into_iter().map(|(_, i)| i).collect();
        self.selected = 0;
    }

    /// Mueve la selección `delta` elementos, sin salirse.
    pub fn step(&mut self, delta: isize) {
        self.selected = self.selected.saturating_add_signed(delta).min(self.matches.len().saturating_sub(1));
    }

    /// La posición en `matches` de lo que se ve en la celda `at`.
    pub fn index_at(&self, at: Position) -> Option<usize> {
        if !self.body.contains(at) {
            return None;
        }
        let row = self.offset + usize::from(at.y - self.body.y);
        let i = if self.kind == Kind::Chapter {
            // Cada capítulo ocupa 5 columnas.
            let col = usize::from(at.x - self.body.x) / 5;
            if col >= self.columns {
                return None;
            }
            row * self.columns + col
        } else {
            row
        };
        (i < self.matches.len()).then_some(i)
    }

    /// El índice en `items` del elemento marcado.
    pub fn chosen(&self) -> Option<usize> {
        self.matches.get(self.selected).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(kind: Kind, labels: &[&str]) -> Picker {
        Picker::new(kind, labels.iter().map(|l| Item::new(l.to_string(), Vec::new())).collect(), 1)
    }

    #[test]
    fn filter_ranks_exact_then_prefix_then_inside() {
        let mut p = picker(Kind::Book, &["1 Juan", "Juan", "Judas"]);
        assert_eq!(p.chosen(), Some(1));
        p.query = "juan".into();
        p.refresh();
        assert_eq!(p.matches, vec![1, 0]);
        p.query = "1ju".into();
        p.refresh();
        assert_eq!(p.matches, vec![0]);
        p.query.clear();
        p.refresh();
        assert_eq!(p.chosen(), Some(1));
    }

    #[test]
    fn chapters_match_only_from_the_start() {
        let mut p = picker(Kind::Chapter, &["1", "2", "12", "20"]);
        p.query = "2".into();
        p.refresh();
        assert_eq!(p.matches, vec![1, 3]);
        p.step(9);
        assert_eq!(p.chosen(), Some(3));
    }

    #[test]
    fn kinds_cycle() {
        assert_eq!(Kind::Version.step(-1), Kind::Chapter);
        assert_eq!(Kind::Chapter.step(1), Kind::Version);
    }
}
