//! Ratón y pantalla táctil: tocar para enfocar, mover el cursor y abrir los
//! selectores; la rueda (o deslizar) para desplazarse.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::{App, Mode, Overlay};
use crate::sword::bible::Pos;
use crate::tui::picker::Kind;

/// Lo que quedó dibujado de un panel, para saber qué se tocó.
#[derive(Default)]
pub struct PaneView {
    pub chips: [Rect; 3],
    pub body: Rect,
    pub scroll: usize,
    /// Como en `text::Laid`.
    pub starts: Vec<(u16, usize)>,
    pub words: Vec<(usize, u16, u16, usize)>,
}

impl PaneView {
    /// El versículo y la palabra (si la hay) en la celda `at`.
    fn hit(&self, at: Position) -> Option<(u16, Option<usize>)> {
        if !self.body.contains(at) {
            return None;
        }
        let line = self.scroll + usize::from(at.y - self.body.y);
        let x = at.x - self.body.x;
        let verse = self.starts.iter().rev().find(|s| s.1 <= line)?.0;
        let word = self.words.iter().find(|w| w.0 == line && (w.1..w.2).contains(&x)).map(|w| w.3);
        Some((verse, word))
    }
}

impl App {
    pub fn mouse(&mut self, event: MouseEvent) {
        if !matches!(self.mode, Mode::Normal) {
            return;
        }
        let at = Position::new(event.column, event.row);
        let step = match event.kind {
            MouseEventKind::Down(MouseButton::Left) => None,
            MouseEventKind::ScrollDown => Some(KeyCode::Down),
            MouseEventKind::ScrollUp => Some(KeyCode::Up),
            _ => return,
        };
        self.count = None;
        self.pending = None;
        match step {
            Some(code) => self.wheel(at, code),
            None => self.click(at),
        }
    }

    fn wheel(&mut self, at: Position, code: KeyCode) {
        if matches!(self.overlay, Overlay::None) {
            if self.dict_rect.contains(at) {
                if let Some(view) = &mut self.strong {
                    // El dibujo lo limita al final de la entrada.
                    view.scroll = match code {
                        KeyCode::Down => view.scroll + 1,
                        _ => view.scroll.saturating_sub(1),
                    };
                }
                return;
            }
            let Some(i) = self.pane_at(at) else { return };
            self.focus_pane(i);
        } else if matches!(self.overlay, Overlay::About) {
            return;
        }
        self.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn click(&mut self, at: Position) {
        match &mut self.overlay {
            Overlay::None => {}
            Overlay::About => {
                self.overlay = Overlay::None;
                return;
            }
            Overlay::Picker(p) => {
                if let Some(i) = p.index_at(at) {
                    p.selected = i;
                    self.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                } else if !p.area.contains(at) {
                    // Fuera se cierra; sobre otro selector, se abre ese.
                    let open = (self.focus, p.kind as usize);
                    self.overlay = Overlay::None;
                    if let Some(chip) = self.chip_at(at).filter(|&c| c != open) {
                        self.open_chip(chip);
                    }
                }
                return;
            }
            Overlay::Settings(_) => return self.settings_click(at),
            _ => return,
        }
        self.message = None;
        if let Some(chip) = self.chip_at(at) {
            self.open_chip(chip);
        } else if self.dict_rect.contains(at) {
            self.strong_focus = self.strong.is_some();
            if let Some(number) = self.link_at(at) {
                self.follow_link(&number);
            }
        } else if let Some(i) = self.pane_at(at) {
            let again = i == self.focus && !self.strong_focus;
            self.focus_pane(i);
            let Some((verse, word)) = self.views.get(i).and_then(|v| v.hit(at)) else { return };
            // Tocar otra vez la palabra del cursor abre su número Strong.
            let strong = again && verse == self.pos.verse && word.is_some() && self.panes[i].word == word;
            self.pos = Pos { verse, ..self.pos };
            self.panes[i].word = word;
            self.load();
            if strong {
                self.strong_under_cursor();
            }
        }
    }

    /// La referencia tocada en la entrada Strong.
    fn link_at(&self, at: Position) -> Option<String> {
        let (view, body) = (self.strong.as_ref()?, self.dict_body);
        if !body.contains(at) {
            return None;
        }
        let (row, x) = (view.scroll + usize::from(at.y - body.y), at.x - body.x);
        view.links.iter().find(|l| l.row == row && l.x.contains(&x)).map(|l| l.number.clone())
    }

    fn pane_at(&self, at: Position) -> Option<usize> {
        self.pane_rects.iter().take(self.panes.len()).position(|r| r.contains(at))
    }

    /// (panel, selector) del botón en `at`.
    fn chip_at(&self, at: Position) -> Option<(usize, usize)> {
        let views = self.views.iter().take(self.panes.len()).enumerate();
        views.flat_map(|(i, v)| v.chips.iter().enumerate().map(move |(k, r)| (i, k, r))).find(|c| c.2.contains(at)).map(|c| (c.0, c.1))
    }

    fn open_chip(&mut self, (i, k): (usize, usize)) {
        self.focus_pane(i);
        self.open_picker([Kind::Version, Kind::Book, Kind::Chapter][k]);
    }

    fn focus_pane(&mut self, i: usize) {
        self.strong_focus = false;
        if i != self.focus {
            self.visual = None;
            self.set_focus(i);
        }
    }
}
