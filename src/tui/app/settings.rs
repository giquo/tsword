//! El cuadro de ajustes (`Espacio ,`): todo lo configurable en un sitio.
//! Cada cambio ejecuta el comando equivalente, que se ve al lado.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};

use super::{ALL_DICTIONARIES, App, Mode, Overlay, dictionary_options};
use crate::i18n::{self, Lang, t};
use crate::tui::{state::DictPos, theme};

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    Theme,
    Language,
    Highlight,
    Strongs,
    DictPanel,
    DictPos,
    Dictionary,
    Linked,
    Updates,
}

pub const ITEMS: [Item; 9] = [
    Item::Theme,
    Item::Language,
    Item::Highlight,
    Item::Strongs,
    Item::DictPanel,
    Item::DictPos,
    Item::Dictionary,
    Item::Linked,
    Item::Updates,
];

/// Lo que se ve de un ajuste.
pub struct Row {
    pub label: String,
    pub value: String,
    pub command: String,
}

#[derive(Default)]
pub struct Settings {
    pub selected: usize,
    /// El cuadro y la lista tal como se dibujaron, para el ratón.
    pub area: Rect,
    pub list: Rect,
    /// El primer ajuste visible, si no caben todos.
    pub scroll: usize,
}

/// El siguiente (o anterior) de `all` a partir de `current`, dando la vuelta.
fn cycle<T: PartialEq + Clone>(all: &[T], current: &T, forward: bool) -> T {
    let n = all.len();
    let i = all.iter().position(|x| x == current).unwrap_or(0);
    all[(i + if forward { 1 } else { n - 1 }) % n].clone()
}

fn pos_name(pos: DictPos) -> &'static str {
    match pos {
        DictPos::Right => "right",
        DictPos::Left => "left",
        DictPos::Bottom => "bottom",
    }
}

fn yes_no(on: bool) -> String {
    t(if on { "yes" } else { "no" })
}

impl App {
    fn dict_visible(&self) -> bool {
        self.show_dict || self.strong.is_some()
    }

    fn pane_linked(&self) -> bool {
        self.panes.get(self.focus).is_none_or(|p| p.linked)
    }

    fn dictionary_name(&self) -> String {
        match self.dictionary.as_deref() {
            None => "auto".to_string(),
            Some(ALL_DICTIONARIES) => "all".to_string(),
            Some(name) => name.to_string(),
        }
    }

    pub fn setting_rows(&self) -> Vec<Row> {
        ITEMS
            .iter()
            .map(|item| {
                let (key, value, command) = match item {
                    Item::Theme => ("set.theme", theme::current().name(), format!(":theme {}", theme::current().key)),
                    Item::Language => {
                        let lang = i18n::lang();
                        ("set.lang", lang.name().to_string(), format!(":lang {}", lang.code()))
                    }
                    Item::Highlight => {
                        let hex = self.highlights.user.map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"));
                        ("set.color", hex.unwrap_or_else(|| t("set.default")), ":hl user #rrggbb".to_string())
                    }
                    Item::Strongs => ("set.strongs", yes_no(self.show_strongs), ":set strongs!".to_string()),
                    Item::DictPanel => ("set.dict_panel", yes_no(self.dict_visible()), ":set dict!".to_string()),
                    Item::DictPos => {
                        let pos = pos_name(self.dict_pos);
                        ("set.dict_pos", t(&format!("pos.{pos}")), format!(":set dict={pos}"))
                    }
                    Item::Dictionary => {
                        let name = self.dictionary_name();
                        let shown = match name.as_str() {
                            "auto" => t("dic.auto"),
                            "all" => t("dic.all"),
                            _ => name.clone(),
                        };
                        ("set.dictionary", shown, format!(":dict {name}"))
                    }
                    Item::Linked => ("set.linked", yes_no(self.pane_linked()), ":set sync!".to_string()),
                    Item::Updates => {
                        let on = self.check_updates;
                        let command = if on { ":set checkupdates" } else { ":set nocheckupdates" };
                        ("set.updates", yes_no(on), command.to_string())
                    }
                };
                Row { label: t(key), value, command }
            })
            .collect()
    }

    pub(super) fn open_settings(&mut self) {
        self.overlay = Overlay::Settings(Settings::default());
    }

    pub(super) fn settings_key(&mut self, key: KeyEvent) {
        let Overlay::Settings(s) = &mut self.overlay else { return };
        let n = ITEMS.len();
        match key.code {
            KeyCode::Char('j') | KeyCode::Down | KeyCode::Tab => s.selected = (s.selected + 1) % n,
            KeyCode::Char('k') | KeyCode::Up | KeyCode::BackTab => s.selected = (s.selected + n - 1) % n,
            KeyCode::Char('g') | KeyCode::Home => s.selected = 0,
            KeyCode::Char('G') | KeyCode::End => s.selected = n - 1,
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Char(' ') => self.change_setting(true),
            KeyCode::Char('h') | KeyCode::Left => self.change_setting(false),
            KeyCode::Enter => match ITEMS[s.selected] {
                // Enter en el tema abre el cuadro con la vista previa.
                Item::Theme => self.open_themes(),
                Item::Highlight => {
                    self.overlay = Overlay::None;
                    self.mode = Mode::Command("hl user ".to_string());
                }
                _ => self.change_setting(true),
            },
            KeyCode::Esc | KeyCode::Char('q' | ',') => self.overlay = Overlay::None,
            _ => {}
        }
    }

    fn change_setting(&mut self, forward: bool) {
        let Overlay::Settings(s) = &self.overlay else { return };
        let command = match ITEMS[s.selected] {
            Item::Theme => {
                let keys: Vec<&str> = theme::THEMES.iter().map(|p| p.key).collect();
                format!("theme {}", cycle(&keys, &theme::current().key, forward))
            }
            Item::Language => format!("lang {}", cycle(&Lang::ALL, &i18n::lang(), forward).code()),
            // El color se escribe: solo con Enter.
            Item::Highlight => return,
            Item::Strongs => "set strongs!".to_string(),
            Item::DictPanel => "set dict!".to_string(),
            Item::DictPos => {
                let all = [DictPos::Right, DictPos::Left, DictPos::Bottom];
                format!("set dict={}", pos_name(cycle(&all, &self.dict_pos, forward)))
            }
            Item::Dictionary => format!("dict {}", cycle(&dictionary_options(), &self.dictionary_name(), forward)),
            Item::Linked => "set sync!".to_string(),
            Item::Updates => format!("set {}checkupdates", if self.check_updates { "no" } else { "" }),
        };
        self.command(&command);
    }

    /// Un toque: en una fila la cambia; fuera del cuadro, lo cierra.
    pub(super) fn settings_click(&mut self, at: Position) {
        let Overlay::Settings(s) = &mut self.overlay else { return };
        if !s.area.contains(at) {
            self.overlay = Overlay::None;
            return;
        }
        let row = s.scroll + usize::from(at.y.saturating_sub(s.list.y));
        if s.list.contains(at) && row < ITEMS.len() {
            s.selected = row;
            self.settings_key(KeyEvent::from(KeyCode::Enter));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_both_ways() {
        assert_eq!(cycle(&Lang::ALL, &Lang::En, false), Lang::De);
        assert_eq!(cycle(&Lang::ALL, &Lang::De, true), Lang::En);
    }
}
