//! Estado de la TUI y manejo de teclas (vim motions).

use std::collections::{BTreeMap, HashMap};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::finder::{self, Finder};
use super::highlight::{self, Mark};
use super::packages::{Outcome, Packages};
use super::split::{self, Dir, Node};
use super::state;
use super::text;
use super::theme;
use crate::i18n::{self, t, tf};
use crate::paths;
use crate::repo;
use crate::sword::bible::{Bible, Pos, Verse};
use crate::sword::books::{self, BookError, RefError};
use crate::sword::conf::{Conf, Kind, Markup};
use crate::sword::lexicon::{self, Lexicon};
use crate::sword::markup;
use crate::sword::text::Error as TextError;

pub struct Pane {
    pub bible: Bible,
    pub verses: Vec<Verse>,
    loaded: Option<(usize, u16)>,
    pub scroll: usize,
    /// Palabra bajo el cursor en el versículo actual (`None`: ninguna).
    pub word: Option<usize>,
    /// Posición de este panel, en su propia versificación. La del panel
    /// con foco es `App::pos`; esta se pone al día en `App::load`.
    pub pos: Pos,
    /// Los paneles enlazados siguen todos el mismo versículo; uno suelto
    /// (`Ctrl-w b`, `:set nosync`) se mueve solo.
    pub linked: bool,
}

pub enum Mode {
    Normal,
    Command(String),
    Search { forward: bool, text: String },
}

pub enum Overlay {
    None,
    Packages(Box<Packages>),
    Help { scroll: usize },
    Finder(Box<Finder>),
    Themes(Box<ThemePicker>),
}

/// Jeremías 9:23 (RV1909), para la vista previa si la versión abierta no
/// tiene el Antiguo Testamento.
const JER_9_23: &str = "Así dijo Jehová: No se alabe el sabio en su sabiduría, ni en su valentía se alabe el valiente, ni el rico se alabe en sus riquezas.";

/// El cuadro de temas: el tema marcado (que se ve a la derecha) y el
/// versículo de muestra.
pub struct ThemePicker {
    pub selected: usize,
    pub sample: Vec<Verse>,
    /// Título del panel de muestra (versión, libro y capítulo) y
    /// referencia para la barra de estado.
    pub label: String,
    pub reference: String,
}

/// Lo que muestra el cuadro de `r` (ver [`App::highlight_menu`]).
pub struct HighlightMenu {
    pub verses: usize,
    /// Color que ya tienen todos esos versículos.
    pub common: Option<Mark>,
    pub user: Option<(u8, u8, u8)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Center,
    Top,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    G,
    Z,
    OpenBracket,
    CloseBracket,
    Mark,
    GotoMark,
    Window,
    /// `r`: falta el color; lleva la cuenta (`3r1`).
    Highlight(u32),
}

/// Columna lateral con foco: lista de libros o de capítulos.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Books,
    Chapters,
}

pub struct StrongView {
    /// Números y palabra de la entrada (para guardarla entre sesiones).
    pub numbers: Vec<String>,
    pub word: Option<String>,
    pub title: String,
    pub body: String,
    pub scroll: usize,
}

pub struct App {
    pub panes: Vec<Pane>,
    /// Cómo se reparten los paneles en pantalla.
    pub layout: Node,
    /// Rectángulo de cada panel en el último dibujo (para `Ctrl-w h/j/k/l`).
    pub pane_rects: Vec<Rect>,
    pub focus: usize,
    /// Posición del panel con foco, en su versificación.
    pub pos: Pos,
    pub mode: Mode,
    pub overlay: Overlay,
    pub strong: Option<StrongView>,
    pub strong_focus: bool,
    /// Foco en la columna de libros o de capítulos.
    pub side: Option<Side>,
    /// Libro y capítulo marcados en esas columnas (versificación del primer panel).
    pub side_book: usize,
    pub side_chapter: u16,
    pub show_strongs: bool,
    /// Panel del diccionario en pantallas anchas aunque no haya entrada
    /// abierta (`gd`, `:set nodict`). Con una entrada abierta se ve igual.
    pub show_dict: bool,
    /// Modo visual: versículo donde empezó la selección (mismo capítulo).
    pub visual: Option<Pos>,
    count: Option<u32>,
    pending: Option<Pending>,
    pub message: Option<(String, bool)>,
    marks: BTreeMap<char, String>,
    /// Versículos resaltados, comunes a todas las versiones.
    highlights: highlight::Store,
    jumps: Vec<String>,
    jump_idx: usize,
    last_search: Option<(String, bool)>,
    lexicons: HashMap<String, Lexicon>,
    /// El gestor de paquetes cerrado, para reabrirlo con sus filtros.
    packages: Option<Box<Packages>>,
    pub quit: bool,
    /// Datos del último dibujo del panel con foco.
    pub view_height: usize,
    pub starts: Vec<(u16, usize)>,
    pub cursor_line: usize,
    pub align: Option<Align>,
}

fn text_error(e: TextError) -> String {
    match e {
        TextError::Io(e) => e.to_string(),
        TextError::Unsupported(what) => tf("error.unsupported", &[("what", &what)]),
    }
}

fn norm(s: &str) -> String {
    deunicode::deunicode(s).to_lowercase()
}

fn installed_bibles() -> Vec<Conf> {
    repo::installed()
        .into_iter()
        .filter(|c| c.kind() == Kind::Bible && !c.locked())
        .collect()
}

fn open_pane(conf: Conf) -> Result<Pane, String> {
    let bible = Bible::open(&paths::data_dir(), conf).map_err(text_error)?;
    let pos = default_pos(&bible);
    Ok(Pane { bible, verses: Vec::new(), loaded: None, scroll: 0, word: None, pos, linked: true })
}

/// Juan 1:1 si existe; si no, el principio.
fn default_pos(b: &Bible) -> Pos {
    let book = b.sys.books.iter().position(|x| x.osis == "John").unwrap_or(0);
    Pos { book, chapter: 1, verse: 1 }
}

fn key_in(b: &Bible, pos: Pos) -> String {
    format!("{}.{}.{}", b.sys.books[pos.book].osis, pos.chapter, pos.verse)
}

fn parse_in(b: &Bible, key: &str) -> Option<Pos> {
    let mut it = key.split('.');
    let osis = it.next()?;
    let chapter = it.next()?.parse().ok()?;
    let verse = it.next()?.parse().ok()?;
    let book = b.sys.books.iter().position(|x| x.osis == osis)?;
    Some(b.clamp(Pos { book, chapter, verse }))
}

impl App {
    pub fn new() -> App {
        let saved = state::load();
        if let Some(i) = saved.theme.as_deref().and_then(theme::find) {
            theme::set(i);
        }
        let mut app = App {
            panes: Vec::new(),
            layout: Node::default(),
            pane_rects: Vec::new(),
            focus: 0,
            pos: Pos { book: 0, chapter: 1, verse: 1 },
            mode: Mode::Normal,
            overlay: Overlay::None,
            strong: None,
            strong_focus: false,
            side: None,
            side_book: 0,
            side_chapter: 1,
            show_strongs: saved.strongs,
            show_dict: saved.dict,
            visual: None,
            count: None,
            pending: None,
            message: None,
            marks: saved.marks.clone(),
            highlights: highlight::Store::load(),
            jump_idx: saved.jump_idx.min(saved.jumps.len()),
            jumps: saved.jumps.clone(),
            last_search: saved.search.clone(),
            lexicons: HashMap::new(),
            packages: None,
            quit: false,
            view_height: 20,
            starts: Vec::new(),
            cursor_line: 0,
            align: Some(Align::Center),
        };
        let bibles = installed_bibles();
        for (si, name) in saved.modules.iter().enumerate() {
            if let Some(c) = bibles.iter().find(|c| c.name.eq_ignore_ascii_case(name)) {
                match open_pane(c.clone()) {
                    Ok(mut p) => {
                        // Los paneles sueltos guardan su propia posición.
                        let free = saved.free.get(&si);
                        p.linked = free.is_none();
                        if let Some(pos) = free.or(saved.pos.as_ref()).and_then(|k| parse_in(&p.bible, k)) {
                            p.pos = pos;
                        }
                        p.scroll = saved.scroll.get(&si).copied().unwrap_or(0);
                        app.panes.push(p)
                    }
                    Err(e) => app.message = Some((format!("{name}: {e}"), true)),
                }
            }
        }
        if app.panes.is_empty() {
            // La primera Biblia instalada, prefiriendo una en el idioma
            // de la interfaz.
            let ui = i18n::lang().code();
            let mut sorted = bibles.clone();
            sorted.sort_by_key(|c| !c.lang().starts_with(ui));
            for c in sorted {
                if let Ok(mut p) = open_pane(c) {
                    if let Some(pos) = saved.pos.as_deref().and_then(|k| parse_in(&p.bible, k)) {
                        p.pos = pos;
                    }
                    app.panes.push(p);
                    break;
                }
            }
        }
        // La distribución, el foco y el scroll solo valen si se abrieron
        // todos los paneles guardados.
        let complete = app.panes.len() == saved.modules.len();
        app.layout = saved
            .layout
            .as_deref()
            .filter(|_| complete)
            .and_then(|l| Node::decode(l, app.panes.len()))
            .unwrap_or_else(|| Node::row(app.panes.len()));
        if app.panes.is_empty() {
            app.overlay = Overlay::Packages(Box::new(Packages::new()));
            app.message = Some((t("tui.install_first"), false));
        } else {
            if complete && saved.focus < app.panes.len() {
                app.focus = saved.focus;
            }
            app.pos = app.panes[app.focus].pos;
            app.load();
            if complete {
                // Todo queda donde estaba: sin recentrar el texto.
                app.align = None;
                app.panes[app.focus].word = saved.word;
            } else {
                app.panes.iter_mut().for_each(|p| p.scroll = 0);
            }
        }
        if !saved.strong.is_empty() {
            // Sin mensajes de error al arrancar si ya no está el diccionario.
            let msg = app.message.take();
            app.show_strong(&saved.strong, saved.strong_word.as_deref());
            app.message = msg;
            if let Some(v) = &mut app.strong {
                v.scroll = saved.strong_scroll;
            }
        }
        app
    }

    /// Lo que se guarda entre sesiones.
    pub fn snapshot(&self) -> state::Saved {
        let key = |i: usize| key_in(&self.panes[i].bible, self.pane_pos(i));
        // `pos` es la de los paneles enlazados (o la del foco si no hay).
        let group = (0..self.panes.len()).find(|&i| self.panes[i].linked).unwrap_or(self.focus);
        let strong = self.strong.as_ref();
        state::Saved {
            modules: self.panes.iter().map(|p| p.bible.name().to_string()).collect(),
            layout: (!self.panes.is_empty()).then(|| self.layout.encode()),
            focus: self.focus,
            pos: (!self.panes.is_empty()).then(|| key(group)),
            free: (0..self.panes.len()).filter(|&i| !self.panes[i].linked).map(|i| (i, key(i))).collect(),
            scroll: self.panes.iter().enumerate().map(|(i, p)| (i, p.scroll)).collect(),
            word: self.panes.get(self.focus).and_then(|p| p.word),
            strongs: self.show_strongs,
            dict: self.show_dict,
            theme: Some(theme::current().key.to_string()),
            strong: strong.map(|v| v.numbers.clone()).unwrap_or_default(),
            strong_word: strong.and_then(|v| v.word.clone()),
            strong_scroll: strong.map_or(0, |v| v.scroll),
            marks: self.marks.clone(),
            jumps: self.jumps.clone(),
            jump_idx: self.jump_idx,
            search: self.last_search.clone(),
        }
    }

    // ── Posiciones ────────────────────────────────────────────────────

    /// La Biblia del panel con foco: la de `self.pos`, las columnas de
    /// libros y capítulos y las referencias.
    pub fn main(&self) -> Option<&Bible> {
        self.panes.get(self.focus).map(|p| &p.bible)
    }

    fn pos_key(&self, pos: Pos) -> String {
        match self.main() {
            Some(b) => key_in(b, pos),
            None => String::new(),
        }
    }

    fn parse_key(&self, key: &str) -> Option<Pos> {
        parse_in(self.main()?, key)
    }

    /// Posición del panel `i`, en su versificación: la del foco convertida
    /// si ambos están enlazados, o la suya propia.
    pub fn pane_pos(&self, i: usize) -> Pos {
        if i == self.focus {
            return self.pos;
        }
        match (self.panes.get(self.focus), self.panes.get(i)) {
            (Some(f), Some(p)) if f.linked && p.linked => p.bible.convert(f.bible.sys, self.pos),
            (_, Some(p)) => p.pos,
            _ => self.pos,
        }
    }

    /// Guarda en cada panel la posición que muestra.
    fn store(&mut self) {
        for i in 0..self.panes.len() {
            self.panes[i].pos = self.pane_pos(i);
        }
    }

    /// Pasa el foco al panel `i`; `self.pos` pasa a ser la suya.
    fn set_focus(&mut self, i: usize) {
        if i == self.focus || i >= self.panes.len() {
            return;
        }
        self.store();
        self.focus = i;
        self.pos = self.panes[i].pos;
        self.load();
    }

    /// Carga en el panel `i` el capítulo de `p`.
    fn fill(&mut self, i: usize, p: Pos) {
        let pane = &mut self.panes[i];
        if pane.loaded != Some((p.book, p.chapter)) {
            pane.verses = match pane.bible.chapter(p.book, p.chapter) {
                Ok(v) => v,
                Err(e) => {
                    self.message = Some((text_error(e), true));
                    Vec::new()
                }
            };
            pane.loaded = Some((p.book, p.chapter));
        }
    }

    /// Carga el capítulo actual en todos los paneles y ajusta el versículo
    /// a uno que exista.
    fn load(&mut self) {
        let Some(b) = self.main() else { return };
        self.pos = b.clamp(self.pos);
        self.fill(self.focus, self.pos);
        let nums = self.verse_nums();
        if !nums.is_empty() && !nums.contains(&self.pos.verse) {
            self.pos.verse = nums
                .iter()
                .copied()
                .find(|&n| n >= self.pos.verse)
                .unwrap_or(*nums.last().unwrap());
        }
        self.store();
        for i in 0..self.panes.len() {
            let p = self.panes[i].pos;
            self.fill(i, p);
        }
    }

    fn verse_nums(&self) -> Vec<u16> {
        self.panes
            .get(self.focus)
            .map(|p| p.verses.iter().map(|v| v.num).filter(|&n| n > 0).collect())
            .unwrap_or_default()
    }

    /// Enlaza o suelta el panel con foco (`None`: alterna). Al enlazarlo,
    /// los demás paneles enlazados saltan a su versículo.
    fn set_sync(&mut self, on: Option<bool>) {
        if self.panes.is_empty() {
            return;
        }
        self.store();
        let pane = &mut self.panes[self.focus];
        pane.linked = on.unwrap_or(!pane.linked);
        let msg = if pane.linked { "tui.linked" } else { "tui.unlinked" };
        self.message = Some((t(msg), false));
        self.load();
    }

    fn goto(&mut self, pos: Pos, jump: bool) {
        if jump {
            self.push_jump();
        }
        self.pos = pos;
        for p in &mut self.panes {
            p.word = None;
        }
        self.load();
    }

    fn push_jump(&mut self) {
        if self.panes.is_empty() {
            return;
        }
        let key = self.pos_key(self.pos);
        self.jumps.truncate(self.jump_idx);
        if self.jumps.last() != Some(&key) {
            self.jumps.push(key);
        }
        if self.jumps.len() > 100 {
            self.jumps.remove(0);
        }
        self.jump_idx = self.jumps.len();
    }

    fn jump_back(&mut self, n: usize) {
        if self.jump_idx == self.jumps.len() {
            let key = self.pos_key(self.pos);
            if self.jumps.last() != Some(&key) {
                self.jumps.push(key);
            }
            self.jump_idx = self.jumps.len() - 1;
        }
        let target = self.jump_idx.saturating_sub(n);
        if target == self.jump_idx {
            return;
        }
        self.jump_idx = target;
        if let Some(p) = self.parse_key(&self.jumps[target].clone()) {
            self.goto(p, false);
        }
    }

    fn jump_forward(&mut self, n: usize) {
        let target = (self.jump_idx + n).min(self.jumps.len().saturating_sub(1));
        if target <= self.jump_idx || target >= self.jumps.len() {
            return;
        }
        self.jump_idx = target;
        if let Some(p) = self.parse_key(&self.jumps[target].clone()) {
            self.goto(p, false);
        }
    }

    pub fn reference(&self) -> String {
        match self.main() {
            Some(b) => format!(
                "{} {}:{}",
                books::display_name(&b.sys.books[self.pos.book]),
                self.pos.chapter,
                self.pos.verse
            ),
            None => String::new(),
        }
    }

    // ── Movimientos ───────────────────────────────────────────────────

    fn move_verse(&mut self, delta: i32) {
        if self.panes.is_empty() {
            return;
        }
        for _ in 0..delta.unsigned_abs() {
            let nums = self.verse_nums();
            let idx = nums.iter().position(|&n| n == self.pos.verse);
            match (idx, delta > 0) {
                (Some(i), true) if i + 1 < nums.len() => self.pos.verse = nums[i + 1],
                (Some(i), false) if i > 0 => self.pos.verse = nums[i - 1],
                (_, forward) => {
                    let b = &self.panes[self.focus].bible;
                    let next = b.step_chapter(self.pos, if forward { 1 } else { -1 });
                    if (next.book, next.chapter) == (self.pos.book, self.pos.chapter) {
                        break;
                    }
                    self.pos = next;
                    self.load();
                    if !forward
                        && let Some(&last) = self.verse_nums().last() {
                            self.pos.verse = last;
                        }
                }
            }
        }
        for p in &mut self.panes {
            p.word = None;
        }
        self.load();
    }

    fn move_chapter(&mut self, delta: i32) {
        if let Some(b) = self.main() {
            let p = b.step_chapter(self.pos, delta);
            self.goto(p, false);
            self.align = Some(Align::Top);
        }
    }

    fn move_book(&mut self, delta: i32) {
        if let Some(b) = self.main() {
            let p = b.step_book(self.pos, delta);
            self.goto(p, true);
            self.align = Some(Align::Top);
        }
    }

    fn focused_words(&self) -> Vec<(String, Vec<String>)> {
        let Some(pane) = self.panes.get(self.focus) else { return Vec::new() };
        let v = self.pane_pos(self.focus).verse;
        pane.verses
            .iter()
            .find(|x| x.num == v)
            .map(|x| text::words(&x.spans))
            .unwrap_or_default()
    }

    /// `w` (adelante) y `b` (atrás); con `strong_only`, solo palabras con
    /// número Strong (`W` / `B`).
    fn move_word(&mut self, forward: bool, strong_only: bool, n: u32) {
        let (start_pos, start_word) = (self.pos, self.panes.get(self.focus).and_then(|p| p.word));
        for _ in 0..n {
            let mut guard = 0;
            loop {
                guard += 1;
                if guard > 2000 || self.panes.is_empty() {
                    return;
                }
                let words = self.focused_words();
                let cur = self.panes[self.focus].word;
                let next = match (cur, forward) {
                    (None, true) => Some(0),
                    (None, false) => words.len().checked_sub(1),
                    (Some(i), true) => (i + 1 < words.len()).then_some(i + 1),
                    (Some(i), false) => i.checked_sub(1),
                };
                match next {
                    Some(i) if i < words.len() => {
                        self.panes[self.focus].word = Some(i);
                        if !strong_only || !words[i].1.is_empty() {
                            break;
                        }
                    }
                    _ => {
                        let before = self.pos;
                        self.move_verse(if forward { 1 } else { -1 });
                        if self.pos == before {
                            return;
                        }
                        // W / B no salen del capítulo: si no hay más palabras
                        // con Strong, se queda donde estaba.
                        if strong_only && (self.pos.book, self.pos.chapter) != (start_pos.book, start_pos.chapter) {
                            self.pos = start_pos;
                            self.load();
                            self.panes[self.focus].word = start_word;
                            self.message = Some((t("strong.no_more"), true));
                            return;
                        }
                        // Hacia atrás queda "después" de la última palabra
                        // para que el paso siguiente la tome.
                        let len = self.focused_words().len();
                        self.panes[self.focus].word = if forward { None } else { Some(len) };
                    }
                }
            }
        }
    }

    fn page(&mut self, lines: i64) {
        if self.panes.is_empty() || self.starts.is_empty() {
            return;
        }
        let pane = &mut self.panes[self.focus];
        let rel = self.cursor_line.saturating_sub(pane.scroll) as i64;
        let new_scroll = (pane.scroll as i64 + lines).max(0) as usize;
        let target = new_scroll as i64 + rel;
        let last_start = self.starts.last().map(|s| s.1).unwrap_or(0) as i64;
        if lines > 0 && self.cursor_line as i64 >= last_start {
            self.move_chapter(1);
            return;
        }
        if lines < 0 && self.cursor_line == 0 && pane.scroll == 0 {
            self.move_verse(-1);
            self.align = Some(Align::Bottom);
            return;
        }
        pane.scroll = new_scroll;
        let verse = self
            .starts
            .iter()
            .rev()
            .find(|(_, l)| *l as i64 <= target)
            .or(self.starts.first())
            .map(|s| s.0)
            .unwrap_or(1);
        self.pos.verse = verse.max(1);
        for p in &mut self.panes {
            p.word = None;
        }
        self.load();
    }

    // ── Strong ────────────────────────────────────────────────────────

    fn lexicon_for(&mut self, conf: &Conf) -> Option<&Lexicon> {
        let key = conf.name.to_lowercase();
        if !self.lexicons.contains_key(&key) {
            match Lexicon::open(&paths::data_dir(), conf) {
                Ok(l) => {
                    self.lexicons.insert(key.clone(), l);
                }
                Err(e) => {
                    self.message = Some((format!("{}: {}", conf.name, text_error(e)), true));
                    return None;
                }
            }
        }
        self.lexicons.get(&key)
    }

    pub fn show_strong(&mut self, numbers: &[String], word: Option<&str>) {
        let dicts: Vec<Conf> = repo::installed().into_iter().filter(|c| c.strong_dict().is_some()).collect();
        let mut body = String::new();
        let mut missing_dict = None;
        for number in numbers {
            let prefix = number.chars().next().unwrap_or('H');
            let mine: Vec<&Conf> = dicts.iter().filter(|c| c.strong_dict() == Some(prefix)).collect();
            if mine.is_empty() {
                missing_dict = Some(if prefix == 'H' { "StrongsHebrew" } else { "StrongsGreek" });
                continue;
            }
            for conf in mine {
                let conf = conf.clone();
                let Some(lex) = self.lexicon_for(&conf) else { continue };
                let hit = lexicon::strong_keys(number)
                    .into_iter()
                    .find_map(|k| lex.lookup(&k).ok().flatten());
                if let Some((_, text)) = hit {
                    let spans = markup::render(&text, conf.markup());
                    body.push_str(&format!("── {number} · {} ──\n", conf.name));
                    body.push_str(&reflow(&markup::tidy(&markup::to_plain(&spans, false))));
                    body.push_str("\n\n");
                }
            }
        }
        if body.is_empty() {
            let msg = match missing_dict {
                Some(m) => tf("strong.no_dict_tui", &[("module", &m)]),
                None => tf("strong.not_found", &[("number", &numbers.join(" "))]),
            };
            self.message = Some((msg, true));
            return;
        }
        let title = match word {
            Some(w) => format!("{} · {}", w.trim_matches(|c: char| !c.is_alphanumeric()), numbers.join(" ")),
            None => numbers.join(" "),
        };
        self.strong = Some(StrongView {
            numbers: numbers.to_vec(),
            word: word.map(str::to_string),
            title,
            body: body.trim_end().to_string(),
            scroll: 0,
        });
    }

    fn strong_under_cursor(&mut self) {
        if self.panes.is_empty() {
            return;
        }
        let words = self.focused_words();
        let idx = match self.panes[self.focus].word {
            Some(i) if i < words.len() => Some(i),
            _ => words.iter().position(|w| !w.1.is_empty()),
        };
        let Some(i) = idx else {
            self.message = Some((t("strong.no_word"), true));
            return;
        };
        self.panes[self.focus].word = Some(i);
        let (word, nums) = words[i].clone();
        if nums.is_empty() {
            self.message = Some((t("strong.no_word"), true));
            return;
        }
        self.show_strong(&nums, Some(&word));
    }

    // ── Búsqueda ──────────────────────────────────────────────────────

    fn search(&mut self, query: &str, forward: bool) {
        let q = norm(query.trim());
        if q.is_empty() || self.panes.is_empty() {
            return;
        }
        let focus = self.focus;
        let bible = &self.panes[focus].bible;
        let start = self.pos;
        let total: usize = bible.sys.books.iter().map(|b| b.verses.iter().map(|&v| v as usize).sum::<usize>()).sum();
        let mut p = start;
        let mut wrapped = false;
        for _ in 0..=total {
            let next = bible.next_verse(p, forward);
            if (forward && next.book < p.book) || (!forward && next.book > p.book) {
                wrapped = true;
            }
            p = next;
            let Ok(Some(spans)) = bible.verse(p) else { continue };
            let plain = norm(&markup::to_plain(&spans, false));
            if plain.contains(&q) {
                let first = q.split_whitespace().next().unwrap_or("");
                let word = text::words(&spans).iter().position(|(w, _)| norm(w).contains(first));
                self.goto(p, true);
                self.panes[focus].word = word;
                self.align = Some(Align::Center);
                self.message = wrapped.then(|| {
                    (if forward { t("search.wrapped_bottom") } else { t("search.wrapped_top") }, false)
                });
                return;
            }
        }
        self.message = Some((tf("search.not_found", &[("text", &query)]), true));
    }

    // ── Buscador de palabras (:find) ─────────────────────────────────

    fn open_finder(&mut self, query: &str) {
        if self.panes.is_empty() {
            self.message = Some((t("tui.install_first"), true));
            return;
        }
        let q = query.trim();
        if q.is_empty() {
            self.overlay = Overlay::Finder(Box::new(Finder::new(true)));
        } else {
            self.overlay = Overlay::Finder(Box::new(Finder::new(false)));
            self.run_finder(q.to_string());
        }
    }

    /// Busca en la Biblia con foco y guarda los resultados en el overlay.
    fn run_finder(&mut self, query: String) {
        let bible = &self.panes[self.focus].bible;
        let (hits, truncated) = finder::search(bible, &query);
        if let Overlay::Finder(fd) = &mut self.overlay {
            fd.query = query;
            fd.hits = hits;
            fd.truncated = truncated;
            fd.searched = true;
            fd.selected = 0;
            fd.scroll = 0;
        }
    }

    fn finder_key(&mut self, key: KeyEvent) {
        enum Act {
            None,
            Search(String),
            Close,
            Jump(Pos),
        }
        let act = {
            let Overlay::Finder(fd) = &mut self.overlay else { return };
            if fd.typing {
                match key.code {
                    KeyCode::Esc => {
                        fd.typing = false;
                        Act::None
                    }
                    KeyCode::Enter => {
                        fd.typing = false;
                        let q = fd.query.trim().to_string();
                        if q.is_empty() {
                            return;
                        }
                        Act::Search(q)
                    }
                    KeyCode::Backspace => {
                        fd.query.pop();
                        Act::None
                    }
                    KeyCode::Char(c) => {
                        fd.query.push(c);
                        Act::None
                    }
                    _ => Act::None,
                }
            } else {
                let n = fd.hits.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => Act::Close,
                    KeyCode::Char('/') => {
                        fd.typing = true;
                        fd.query.clear();
                        Act::None
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        fd.selected = (fd.selected + 1).min(n.saturating_sub(1));
                        Act::None
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        fd.selected = fd.selected.saturating_sub(1);
                        Act::None
                    }
                    KeyCode::Char('g') => {
                        fd.selected = 0;
                        Act::None
                    }
                    KeyCode::Char('G') => {
                        fd.selected = n.saturating_sub(1);
                        Act::None
                    }
                    KeyCode::Enter => match fd.hits.get(fd.selected) {
                        Some(h) => Act::Jump(h.pos),
                        None => Act::None,
                    },
                    _ => Act::None,
                }
            }
        };
        match act {
            Act::None => {}
            Act::Search(q) => self.run_finder(q),
            Act::Close => self.overlay = Overlay::None,
            Act::Jump(p) => {
                self.overlay = Overlay::None;
                // Igual que `/`: la posición es la del panel con foco.
                self.goto(p, true);
                self.align = Some(Align::Center);
            }
        }
    }

    // ── Comandos ──────────────────────────────────────────────────────

    fn command(&mut self, line: &str) {
        let line = line.trim();
        let (cmd, arg) = match line.split_once(char::is_whitespace) {
            Some((c, a)) => (c, a.trim()),
            None => (line, ""),
        };
        match cmd {
            "" => {}
            "q" | "quit" | "qa" | "qall" | "wq" | "x" => self.quit = true,
            "close" | "clo" => self.close_pane(),
            "only" | "on" => {
                let keep = self.focus;
                self.only(keep);
            }
            "v" | "version" | "e" => self.set_version(arg, None),
            "vs" | "vsplit" => self.set_version(arg, Some(Dir::Row)),
            "split" | "sp" => self.set_version(arg, Some(Dir::Col)),
            "set" | "se" => match arg {
                "strongs" | "strong" => self.show_strongs = true,
                "nostrongs" | "nostrong" => self.show_strongs = false,
                "strongs!" | "invstrongs" => self.show_strongs = !self.show_strongs,
                "dict" => self.set_dict(true),
                "nodict" => self.set_dict(false),
                "dict!" | "invdict" => self.toggle_dict(),
                "sync" | "scrollbind" | "scb" => self.set_sync(Some(true)),
                "nosync" | "noscrollbind" | "noscb" => self.set_sync(Some(false)),
                "sync!" | "invsync" | "scrollbind!" | "scb!" => self.set_sync(None),
                _ => self.message = Some((tf("cmd.unknown_option", &[("option", &arg)]), true)),
            },
            "strong" | "st" | "s" => {
                let nums: Vec<String> = arg
                    .split_whitespace()
                    .filter_map(|n| markup::normalize_strong(n, 'H'))
                    .collect();
                if nums.is_empty() {
                    self.message = Some((tf("strong.bad_number", &[("number", &arg)]), true));
                } else {
                    self.show_strong(&nums, None);
                }
            }
            "pkg" | "packages" | "paquetes" => self.open_packages(),
            "help" | "h" | "ayuda" => self.overlay = Overlay::Help { scroll: 0 },
            "theme" | "tema" | "colorscheme" | "colo" => {
                if arg.is_empty() {
                    self.open_themes();
                } else if let Some(i) = theme::find(arg) {
                    self.set_theme(i);
                } else {
                    self.message = Some((tf("theme.unknown", &[("name", &arg)]), true));
                }
            }
            "find" | "fi" | "buscar" => self.open_finder(arg),
            "hl" | "highlight" | "resaltar" | "res" => self.highlight_command(arg),
            "noh" | "nohlsearch" => self.message = None,
            "lang" => match i18n::Lang::parse(arg) {
                Some(l) => {
                    i18n::init(Some(l.code()));
                    self.message = Some((t("cmd.lang_restart"), false));
                }
                None => self.message = Some((tf("cmd.unknown_option", &[("option", &arg)]), true)),
            },
            _ => self.goto_reference(line),
        }
    }

    fn goto_reference(&mut self, input: &str) {
        let Some(b) = self.main() else { return };
        let s = input.trim();
        // `:16` → versículo; `:3:16` → capítulo y versículo del libro actual.
        let only_nums = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '.');
        let target = if only_nums {
            let parts: Vec<u16> = s.split([':', '.']).filter_map(|x| x.parse().ok()).collect();
            match parts.as_slice() {
                [v] => Ok(Pos { verse: *v, ..self.pos }),
                [c, v] => Ok(Pos { chapter: *c, verse: *v, ..self.pos }),
                _ => Err(tf("ref.syntax", &[("ref", &s)])),
            }
        } else {
            books::parse_ref(b.sys, s)
                .map(|p| Pos {
                    book: b.sys.books.iter().position(|x| x.osis == p.book.osis).unwrap_or(0),
                    chapter: p.start.0,
                    verse: p.start.1,
                })
                .map_err(|e| match e {
                    RefError::Book(BookError::Unknown) => tf("cmd.unknown", &[("cmd", &s)]),
                    RefError::Book(BookError::Ambiguous(o)) => tf("ref.ambiguous", &[("books", &o.join(", "))]),
                    RefError::Syntax => tf("ref.syntax", &[("ref", &s)]),
                    RefError::OutOfRange => tf("ref.range", &[("ref", &s)]),
                })
        };
        match target {
            Ok(p) => {
                let p = b.clamp(p);
                self.goto(p, true);
                self.align = Some(Align::Center);
            }
            Err(e) => self.message = Some((e, true)),
        }
    }

    pub fn module_names(&self) -> Vec<String> {
        installed_bibles().into_iter().map(|c| c.name).collect()
    }

    fn set_version(&mut self, name: &str, split: Option<Dir>) {
        let bibles = installed_bibles();
        let conf = if name.is_empty() {
            // Sin nombre: la siguiente Biblia instalada.
            let current = self.panes.get(self.focus).map(|p| p.bible.name().to_lowercase());
            let i = bibles
                .iter()
                .position(|c| Some(c.name.to_lowercase()) == current)
                .map(|i| (i + 1) % bibles.len().max(1))
                .unwrap_or(0);
            bibles.get(i).cloned()
        } else {
            bibles
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(name))
                .or_else(|| bibles.iter().find(|c| c.name.to_lowercase().starts_with(&name.to_lowercase())))
                .cloned()
        };
        let Some(conf) = conf else {
            self.message = Some((tf("error.not_installed", &[("module", &name)]), true));
            return;
        };
        let mut pane = match open_pane(conf) {
            Ok(p) => p,
            Err(e) => {
                self.message = Some((e, true));
                return;
            }
        };
        if self.panes.is_empty() {
            self.pos = pane.pos;
            self.panes.push(pane);
            self.layout = Node::Leaf(0);
            self.focus = 0;
        } else {
            // El panel nuevo empieza en el versículo del que tiene foco, y
            // enlazado o suelto igual que él.
            self.store();
            let cur = &self.panes[self.focus];
            pane.pos = pane.bible.convert(cur.bible.sys, self.pos);
            pane.linked = cur.linked;
            if let Some(dir) = split {
                self.panes.insert(self.focus + 1, pane);
                self.layout.split(self.focus, dir);
                self.focus += 1;
            } else {
                self.panes[self.focus] = pane;
            }
            self.pos = self.panes[self.focus].pos;
        }
        self.load();
        self.align = Some(Align::Center);
    }

    fn close_pane(&mut self) {
        if self.panes.len() <= 1 {
            self.message = Some((t("cmd.last_pane"), true));
            return;
        }
        self.store();
        self.panes.remove(self.focus);
        self.layout.remove(self.focus);
        self.focus = self.focus.saturating_sub(1).min(self.panes.len() - 1);
        self.pos = self.panes[self.focus].pos;
        self.load();
    }

    fn only(&mut self, keep: usize) {
        if keep >= self.panes.len() {
            return;
        }
        let new_pos = self.pane_pos(keep);
        let mut pane = self.panes.swap_remove(keep);
        pane.linked = true;
        self.panes = vec![pane];
        self.layout = Node::Leaf(0);
        self.pos = new_pos;
        self.focus = 0;
        self.load();
    }

    /// `gd`: si el diccionario se ve (fijo o con una entrada), lo oculta y
    /// cierra la entrada; si no, lo deja fijo.
    fn toggle_dict(&mut self) {
        let visible = self.show_dict || self.strong.is_some();
        self.set_dict(!visible);
    }

    fn set_dict(&mut self, on: bool) {
        self.show_dict = on;
        if !on {
            self.strong = None;
            self.strong_focus = false;
        }
        self.message = Some((t(if on { "dict.shown" } else { "dict.hidden" }), false));
    }

    /// Abre el cuadro de temas con Jeremías 9:23 de la versión del panel
    /// con foco como muestra.
    fn open_themes(&mut self) {
        let from_bible = self.main().and_then(|b| {
            let book = b.sys.books.iter().position(|d| d.osis == "Jer")?;
            let spans = b.verse(Pos { book, chapter: 9, verse: 23 }).ok().flatten().filter(|s| !s.is_empty())?;
            let name = books::display_name(&b.sys.books[book]);
            Some((spans, format!(" {} · {name} 9 ", b.name()), format!("{name} 9:23")))
        });
        let (spans, label, reference) = from_bible.unwrap_or_else(|| {
            (markup::render(JER_9_23, Markup::Plain), " RV1909 · Jeremías 9 ".into(), "Jeremías 9:23".into())
        });
        self.overlay = Overlay::Themes(Box::new(ThemePicker {
            selected: theme::index(),
            sample: vec![Verse { num: 23, spans }],
            label,
            reference,
        }));
    }

    fn set_theme(&mut self, i: usize) {
        theme::set(i);
        self.message = Some((tf("theme.applied", &[("name", &theme::current().name())]), false));
    }

    fn open_packages(&mut self) {
        let p = self.packages.take().unwrap_or_else(|| Box::new(Packages::new()));
        self.overlay = Overlay::Packages(p);
    }

    // ── Teclado ───────────────────────────────────────────────────────

    /// Revisa trabajos en segundo plano (descargas).
    pub fn tick(&mut self) {
        // También si se cerró el gestor mientras descargaba.
        let pkgs = match &mut self.overlay {
            Overlay::Packages(p) => Some(p),
            _ => self.packages.as_mut(),
        };
        if let Some(p) = pkgs {
            match p.poll() {
                Outcome::Message(m, err) => self.message = Some((m, err)),
                Outcome::Changed(installed, m) => {
                    self.message = Some((m, false));
                    self.lexicons.clear();
                    if self.panes.is_empty()
                        && let Some(name) = installed {
                            let is_bible = repo::find_installed(&name).is_some_and(|c| c.kind() == Kind::Bible);
                            if is_bible {
                                self.set_version(&name, None);
                            }
                        }
                }
                _ => {}
            }
        }
    }

    pub fn pending_label(&self) -> String {
        let mut s = String::new();
        if let Some(c) = self.count {
            s.push_str(&c.to_string());
        }
        if let Some(p) = self.pending {
            s.push_str(match p {
                Pending::G => "g",
                Pending::Z => "z",
                Pending::OpenBracket => "[",
                Pending::CloseBracket => "]",
                Pending::Mark => "m",
                Pending::GotoMark => "'",
                Pending::Window => "^W",
                Pending::Highlight(_) => "r",
            });
        }
        s
    }

    pub fn key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if matches!(self.mode, Mode::Normal) && matches!(self.overlay, Overlay::None) {
                self.message = Some((t("tui.quit_hint"), false));
            }
            self.mode = Mode::Normal;
            self.count = None;
            self.pending = None;
            return;
        }
        match &mut self.mode {
            Mode::Command(buf) => {
                match key.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Enter => {
                        let line = buf.clone();
                        self.mode = Mode::Normal;
                        self.command(&line);
                    }
                    KeyCode::Backspace => {
                        if buf.pop().is_none() {
                            self.mode = Mode::Normal;
                        }
                    }
                    KeyCode::Tab => {
                        let current = buf.clone();
                        let completed = complete(&current, &self.module_names());
                        self.mode = Mode::Command(completed);
                    }
                    KeyCode::Char(c) => buf.push(c),
                    _ => {}
                }
                return;
            }
            Mode::Search { forward, text } => {
                match key.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Enter => {
                        let (q, f) = (text.clone(), *forward);
                        self.mode = Mode::Normal;
                        if !q.trim().is_empty() {
                            self.last_search = Some((q.clone(), f));
                            self.search(&q, f);
                        } else if let Some((q, f)) = self.last_search.clone() {
                            self.search(&q, f);
                        }
                    }
                    KeyCode::Backspace => {
                        if text.pop().is_none() {
                            self.mode = Mode::Normal;
                        }
                    }
                    KeyCode::Char(c) => text.push(c),
                    _ => {}
                }
                return;
            }
            Mode::Normal => {}
        }

        if matches!(self.overlay, Overlay::Finder(_)) {
            self.finder_key(key);
            return;
        }

        match &mut self.overlay {
            Overlay::Packages(p) => {
                let out = p.key(key, self.view_height.max(4));
                match out {
                    Outcome::Close => {
                        if let Overlay::Packages(p) = std::mem::replace(&mut self.overlay, Overlay::None) {
                            self.packages = Some(p);
                        }
                        if self.panes.is_empty() {
                            self.message = Some((t("tui.install_first"), false));
                        }
                    }
                    Outcome::Message(m, e) => self.message = Some((m, e)),
                    Outcome::Changed(_, m) => {
                        self.message = Some((m, false));
                        self.lexicons.clear();
                        // Si se quitó una Biblia abierta, se cierra su panel.
                        let installed: Vec<String> =
                            installed_bibles().iter().map(|c| c.name.to_lowercase()).collect();
                        let before = self.panes.len();
                        self.store();
                        // De atrás hacia adelante, para que los índices del
                        // árbol sigan valiendo.
                        for i in (0..before).rev() {
                            if !installed.contains(&self.panes[i].bible.name().to_lowercase()) {
                                self.panes.remove(i);
                                self.layout.remove(i);
                            }
                        }
                        if self.panes.is_empty() {
                            self.layout = Node::default();
                        }
                        if self.panes.len() != before {
                            self.focus = 0;
                            if let Some(p) = self.panes.first() {
                                self.pos = p.pos;
                            }
                            for p in &mut self.panes {
                                p.loaded = None;
                            }
                            self.load();
                        }
                    }
                    Outcome::None => {}
                }
                return;
            }
            Overlay::Help { scroll } => {
                match key.code {
                    KeyCode::Char('j') | KeyCode::Down => *scroll += 1,
                    KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::Char('g') => *scroll = 0,
                    _ => self.overlay = Overlay::None,
                }
                return;
            }
            Overlay::Themes(p) => {
                let n = theme::THEMES.len();
                match key.code {
                    KeyCode::Char('j') | KeyCode::Down | KeyCode::Tab => p.selected = (p.selected + 1) % n,
                    KeyCode::Char('k') | KeyCode::Up | KeyCode::BackTab => p.selected = (p.selected + n - 1) % n,
                    KeyCode::Char('g') | KeyCode::Home => p.selected = 0,
                    KeyCode::Char('G') | KeyCode::End => p.selected = n - 1,
                    KeyCode::Enter => {
                        let i = p.selected;
                        self.overlay = Overlay::None;
                        self.set_theme(i);
                    }
                    KeyCode::Esc | KeyCode::Char('q') => self.overlay = Overlay::None,
                    _ => {}
                }
                return;
            }
            Overlay::Finder(_) | Overlay::None => {}
        }

        self.normal(key);
    }

    fn take_count(&mut self) -> u32 {
        self.count.take().unwrap_or(1).max(1)
    }

    fn normal(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if let Some(p) = self.pending.take() {
            self.pending_key(p, key);
            return;
        }
        if let KeyCode::Char(c) = key.code
            && c.is_ascii_digit() && !ctrl && (c != '0' || self.count.is_some()) {
                let d = c.to_digit(10).unwrap();
                self.count = Some(self.count.unwrap_or(0).saturating_mul(10).saturating_add(d).min(99_999));
                return;
            }
        self.message = None;

        if self.strong_focus && self.strong.is_some()
            && self.strong_key(key) {
                return;
            }

        if self.visual.is_some() && self.visual_key(key) {
            return;
        }
        if self.side.is_some() && self.side_key(key) {
            return;
        }

        let half = (self.view_height / 2).max(1) as i64;
        let full = self.view_height.saturating_sub(2).max(1) as i64;
        match (key.code, ctrl) {
            (KeyCode::Char('d'), true) => {
                let n = self.take_count() as i64;
                self.page(half * n)
            }
            (KeyCode::Char('u'), true) => {
                let n = self.take_count() as i64;
                self.page(-half * n)
            }
            (KeyCode::Char('f'), true) | (KeyCode::PageDown, _) => {
                let n = self.take_count() as i64;
                self.page(full * n)
            }
            (KeyCode::Char('b'), true) | (KeyCode::PageUp, _) => {
                let n = self.take_count() as i64;
                self.page(-full * n)
            }
            (KeyCode::Char('o'), true) => {
                let n = self.take_count() as usize;
                self.jump_back(n)
            }
            (KeyCode::Char('i'), true) | (KeyCode::Tab, _) => {
                let n = self.take_count() as usize;
                self.jump_forward(n)
            }
            (KeyCode::Char('w'), true) => self.pending = Some(Pending::Window),
            // Ctrl-h/j/k/l: moverse entre columnas y paneles. Muchas
            // terminales mandan Ctrl-h como Backspace.
            (KeyCode::Char(c @ ('h' | 'j' | 'k' | 'l')), true) => self.window(c),
            (KeyCode::Backspace, _) => self.window('h'),
            (KeyCode::Char('e'), true) => {
                let n = self.take_count() as usize;
                if let Some(p) = self.panes.get_mut(self.focus) {
                    p.scroll += n;
                }
            }
            (KeyCode::Char('y'), true) => {
                let n = self.take_count() as usize;
                if let Some(p) = self.panes.get_mut(self.focus) {
                    p.scroll = p.scroll.saturating_sub(n);
                }
            }
            (KeyCode::Char('j') | KeyCode::Down | KeyCode::Enter, false) => {
                let n = self.take_count() as i32;
                self.move_verse(n)
            }
            (KeyCode::Char('k') | KeyCode::Up, false) => {
                let n = self.take_count() as i32;
                self.move_verse(-n)
            }
            (KeyCode::Char('w') | KeyCode::Char('e') | KeyCode::Right, false) => {
                let n = self.take_count();
                self.move_word(true, false, n)
            }
            (KeyCode::Char('b') | KeyCode::Left, false) => {
                let n = self.take_count();
                self.move_word(false, false, n)
            }
            (KeyCode::Char('W') | KeyCode::Char('E'), false) => {
                let n = self.take_count();
                self.move_word(true, true, n)
            }
            (KeyCode::Char('B'), false) => {
                let n = self.take_count();
                self.move_word(false, true, n)
            }
            (KeyCode::Char('0') | KeyCode::Char('^') | KeyCode::Home, false) => {
                if let Some(p) = self.panes.get_mut(self.focus) {
                    p.word = Some(0);
                }
            }
            (KeyCode::Char('$') | KeyCode::End, false) => {
                let n = self.focused_words().len();
                if let Some(p) = self.panes.get_mut(self.focus) {
                    p.word = n.checked_sub(1);
                }
            }
            (KeyCode::Char('}'), false) => {
                let n = self.take_count() as i32;
                self.move_chapter(n)
            }
            (KeyCode::Char('{'), false) => {
                let n = self.take_count() as i32;
                self.move_chapter(-n)
            }
            (KeyCode::Char('G'), false) => {
                let target = match self.count.take() {
                    Some(n) => n as u16,
                    None => self.verse_nums().last().copied().unwrap_or(1),
                };
                self.goto(Pos { verse: target, ..self.pos }, true);
                self.align = Some(Align::Center);
            }
            (KeyCode::Char('g'), false) => self.pending = Some(Pending::G),
            (KeyCode::Char('z'), false) => self.pending = Some(Pending::Z),
            (KeyCode::Char('['), false) => self.pending = Some(Pending::OpenBracket),
            (KeyCode::Char(']'), false) => self.pending = Some(Pending::CloseBracket),
            (KeyCode::Char('m'), false) => self.pending = Some(Pending::Mark),
            (KeyCode::Char('r'), false) if !self.panes.is_empty() => {
                self.pending = Some(Pending::Highlight(self.count.unwrap_or(1).max(1)));
            }
            (KeyCode::Char('\'') | KeyCode::Char('`'), false) => self.pending = Some(Pending::GotoMark),
            (KeyCode::Char(':'), false) => {
                self.count = None;
                self.mode = Mode::Command(String::new())
            }
            (KeyCode::Char('/'), false) => self.mode = Mode::Search { forward: true, text: String::new() },
            (KeyCode::Char('?'), false) | (KeyCode::F(1), _) => self.overlay = Overlay::Help { scroll: 0 },
            (KeyCode::Char('n'), false) => {
                if let Some((q, f)) = self.last_search.clone() {
                    self.search(&q, f)
                }
            }
            (KeyCode::Char('N'), false) => {
                if let Some((q, f)) = self.last_search.clone() {
                    self.search(&q, !f)
                }
            }
            (KeyCode::Char('v' | 'V'), false) if !self.panes.is_empty() => self.visual = Some(self.pos),
            (KeyCode::Char('Y'), false) => {
                let (a, n) = (self.pos.verse, self.take_count() as u16);
                let last = self.verse_nums().into_iter().filter(|&v| v >= a).take(n as usize).last().unwrap_or(a);
                self.copy_verses(a, last);
            }
            (KeyCode::Char('K'), false) => self.strong_under_cursor(),
            (KeyCode::Char('s'), false) => self.show_strongs = !self.show_strongs,
            (KeyCode::Char('H'), false) => self.screen_verse(0.0),
            (KeyCode::Char('M'), false) => self.screen_verse(0.5),
            (KeyCode::Char('L'), false) => self.screen_verse(1.0),
            (KeyCode::Char('q'), false) => {
                if self.strong.is_some() {
                    self.strong = None;
                    self.strong_focus = false;
                } else if self.panes.len() > 1 {
                    self.close_pane();
                } else {
                    self.quit = true;
                }
            }
            (KeyCode::Esc, _) => {
                self.count = None;
                if self.strong.is_some() && self.strong_focus {
                    self.strong_focus = false;
                }
            }
            _ => {}
        }
        self.count = None;
        if let Some(a) = self.visual
            && (a.book, a.chapter) != (self.pos.book, self.pos.chapter) {
                self.visual = None;
            }
    }

    /// Rango seleccionado en modo visual, ordenado.
    pub fn selection(&self) -> Option<(u16, u16)> {
        let anchor = self.visual?;
        if (anchor.book, anchor.chapter) != (self.pos.book, self.pos.chapter) {
            return None;
        }
        let (a, b) = (anchor.verse, self.pos.verse);
        Some((a.min(b), a.max(b)))
    }

    /// Teclas propias del modo visual; las demás mueven el cursor.
    fn visual_key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc | KeyCode::Char('v' | 'V') => self.visual = None,
            KeyCode::Char('y' | 'Y') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some((a, b)) = self.selection() {
                    self.copy_verses(a, b);
                }
                self.visual = None;
            }
            KeyCode::Char('o') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(a) = self.visual.as_mut() {
                    std::mem::swap(&mut a.verse, &mut self.pos.verse);
                    self.load();
                }
            }
            _ => return false,
        }
        self.count = None;
        true
    }

    /// Estilo de cada versículo resaltado del panel `i`, que muestra `pos`.
    pub fn verse_marks(&self, i: usize, pos: Pos) -> BTreeMap<u16, Style> {
        let Some(pane) = self.panes.get(i) else { return BTreeMap::new() };
        let tones = theme::current().hl;
        let osis = pane.bible.sys.books[pos.book].osis;
        pane.verses
            .iter()
            .filter_map(|v| {
                let m = self.highlights.get(&format!("{osis}.{}.{}", pos.chapter, v.num))?;
                Some((v.num, tones.style(m, self.highlights.user)))
            })
            .collect()
    }

    /// Versículos a los que se aplica `r`: la selección del modo visual, o
    /// el actual y los `n - 1` siguientes.
    fn highlight_keys(&self, n: u32) -> Vec<String> {
        if self.panes.is_empty() {
            return Vec::new();
        }
        let (a, b) = self.selection().unwrap_or_else(|| {
            let a = self.pos.verse;
            let last = self.verse_nums().into_iter().filter(|&v| v >= a).take(n as usize).last().unwrap_or(a);
            (a, last)
        });
        self.verse_nums()
            .into_iter()
            .filter(|&v| v >= a && v <= b)
            .map(|verse| self.pos_key(Pos { verse, ..self.pos }))
            .collect()
    }

    /// Mientras se espera el color tras `r`: cuántos versículos se van a
    /// resaltar, el color que ya tienen todos (si hay uno) y el propio.
    pub fn highlight_menu(&self) -> Option<HighlightMenu> {
        let Some(Pending::Highlight(n)) = self.pending else { return None };
        let keys = self.highlight_keys(n);
        let first = keys.first().and_then(|k| self.highlights.get(k));
        let common = first.filter(|&m| keys.iter().all(|k| self.highlights.get(k) == Some(m)));
        Some(HighlightMenu { verses: keys.len(), common, user: self.highlights.user })
    }

    /// Resalta (o, con `None`, quita el resaltado de) los versículos de
    /// [`Self::highlight_keys`]. Si ya tenían todos ese color, se lo quita.
    fn highlight(&mut self, mark: Option<Mark>, n: u32) {
        let keys = self.highlight_keys(n);
        self.visual = None;
        if keys.is_empty() {
            return;
        }
        let on = self.highlights.apply(&keys, mark);
        self.highlights.save();
        let count = keys.len().to_string();
        self.message = Some(match (on, mark) {
            (true, Some(m)) => (tf("hl.applied", &[("color", &m.name()), ("n", &count)]), false),
            _ => (tf("hl.removed", &[("n", &count)]), false),
        });
    }

    /// `:hl COLOR`, `:hl x` (quitar) y `:hl user #rrggbb`.
    fn highlight_command(&mut self, arg: &str) {
        let mut words = arg.split_whitespace();
        let (name, rest) = (words.next().unwrap_or(""), words.next());
        match name {
            "" => self.message = Some((t("hl.usage"), false)),
            "x" | "no" | "none" | "off" | "borrar" | "quitar" => self.highlight(None, 1),
            name => match (Mark::parse(name), rest) {
                (Some(Mark::User), Some(hex)) => match highlight::parse_hex(hex) {
                    Some(rgb) => {
                        self.highlights.user = Some(rgb);
                        self.highlights.save();
                        // Solo cambia el color: los versículos que ya lo
                        // tenían se ven con el nuevo.
                        self.message = Some((tf("hl.user_set", &[("hex", &hex)]), false));
                    }
                    None => self.message = Some((tf("hl.bad_hex", &[("hex", &hex)]), true)),
                },
                (Some(m), _) => self.highlight(Some(m), 1),
                (None, _) => self.message = Some((tf("hl.unknown", &[("name", &name)]), true)),
            },
        }
    }

    /// Copia al portapapeles los versículos `a..=b` del capítulo actual,
    /// con la referencia al final.
    fn copy_verses(&mut self, a: u16, b: u16) {
        let Some(pane) = self.panes.get(self.focus) else { return };
        let verses: Vec<String> = pane
            .verses
            .iter()
            .filter(|v| v.num >= a && v.num <= b)
            .map(|v| {
                let spans: Vec<_> = v.spans.iter().filter(|s| s.style != markup::Style::Heading).cloned().collect();
                let text = markup::to_plain(&spans, false).split_whitespace().collect::<Vec<_>>().join(" ");
                if a == b { text } else { format!("{} {text}", v.num) }
            })
            .collect();
        if verses.is_empty() {
            return;
        }
        let book = books::display_name(&pane.bible.sys.books[self.pos.book]);
        let range = if a == b { a.to_string() } else { format!("{a}-{b}") };
        let text = format!("{}\n— {book} {}:{range} ({})", verses.join(" "), self.pos.chapter, pane.bible.name());
        let how = super::clipboard::copy(&text);
        let n = verses.len().to_string();
        self.message = Some((tf("tui.copied", &[("n", &n), ("how", &how)]), false));
    }

    /// `H` / `M` / `L`: versículo arriba / al medio / abajo de la pantalla.
    fn screen_verse(&mut self, frac: f32) {
        let Some(pane) = self.panes.get(self.focus) else { return };
        let top = pane.scroll;
        let bottom = top + self.view_height.saturating_sub(1);
        let target = top + ((bottom - top) as f32 * frac) as usize;
        let visible: Vec<(u16, usize)> =
            self.starts.iter().copied().filter(|(_, l)| *l >= top && *l <= bottom).collect();
        let pick = if frac >= 1.0 {
            visible.last()
        } else if frac <= 0.0 {
            visible.first()
        } else {
            visible.iter().rev().find(|(_, l)| *l <= target).or(visible.first())
        };
        if let Some(&(v, _)) = pick
            && v > 0 {
                self.pos.verse = v;
                for p in &mut self.panes {
                    p.word = None;
                }
                self.load();
            }
    }

    /// Teclas del panel Strong con foco. Devuelve `true` si la usó.
    fn strong_key(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let half = (self.view_height / 2).max(1);
        let Some(view) = &mut self.strong else { return false };
        match (key.code, ctrl) {
            (KeyCode::Char('j') | KeyCode::Down, false) => view.scroll += self.count.take().unwrap_or(1) as usize,
            (KeyCode::Char('k') | KeyCode::Up, false) => {
                view.scroll = view.scroll.saturating_sub(self.count.take().unwrap_or(1) as usize)
            }
            (KeyCode::Char('d'), true) => view.scroll += half,
            (KeyCode::Char('u'), true) => view.scroll = view.scroll.saturating_sub(half),
            (KeyCode::Char('G'), false) => view.scroll = usize::MAX / 2,
            (KeyCode::Char('q') | KeyCode::Esc, false) => {
                self.strong = None;
                self.strong_focus = false;
            }
            _ => return false,
        }
        true
    }

    fn pending_key(&mut self, p: Pending, key: KeyEvent) {
        let KeyCode::Char(c) = key.code else {
            self.count = None;
            return;
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match (p, c) {
            (Pending::G, 'g') => {
                if let Some(side) = self.side {
                    match side {
                        Side::Books => self.side_book = 0,
                        Side::Chapters => self.side_chapter = 1,
                    }
                } else if self.strong_focus {
                    if let Some(v) = &mut self.strong {
                        v.scroll = 0;
                    }
                } else {
                    let target = match self.count.take() {
                        Some(n) => n as u16,
                        None => self.verse_nums().first().copied().unwrap_or(1),
                    };
                    self.goto(Pos { verse: target, ..self.pos }, true);
                    self.align = Some(Align::Center);
                }
            }
            (Pending::G, 'p') => self.open_packages(),
            (Pending::G, 'd') => self.toggle_dict(),
            (Pending::G, 'v') => self.set_version("", None),
            (Pending::Z, 'z' | '.') => self.align = Some(Align::Center),
            (Pending::Z, 't') => self.align = Some(Align::Top),
            (Pending::Z, 'b' | '-') => self.align = Some(Align::Bottom),
            (Pending::OpenBracket, '[') => {
                let n = self.take_count() as i32;
                self.move_book(-n)
            }
            (Pending::CloseBracket, ']') => {
                let n = self.take_count() as i32;
                self.move_book(n)
            }
            (Pending::Mark, c) if c.is_ascii_alphabetic() => {
                if !self.panes.is_empty() {
                    let key = self.pos_key(self.pos);
                    self.marks.insert(c, key);
                    self.message = Some((tf("mark.set", &[("mark", &c), ("ref", &self.reference())]), false));
                }
            }
            (Pending::GotoMark, c) => {
                let target = if c == '\'' || c == '`' {
                    self.jumps.last().cloned()
                } else {
                    self.marks.get(&c).cloned()
                };
                match target.and_then(|k| self.parse_key(&k)) {
                    Some(p) => {
                        self.goto(p, true);
                        self.align = Some(Align::Center);
                    }
                    None => self.message = Some((tf("mark.unset", &[("mark", &c)]), true)),
                }
            }
            (Pending::Highlight(n), c) => {
                self.message = None;
                match c {
                    'x' | 'd' | '0' => self.highlight(None, n),
                    c => {
                        if let Some(m) = Mark::from_key(c) {
                            self.highlight(Some(m), n)
                        }
                    }
                }
            }
            (Pending::Window, c) => {
                let c = if ctrl { c.to_ascii_lowercase() } else { c };
                self.window(c);
            }
            _ => {}
        }
        self.count = None;
    }

    /// Pasa el foco a la columna de libros o de capítulos, marcando la
    /// posición actual.
    fn focus_side(&mut self, side: Side) {
        if self.panes.is_empty() {
            return;
        }
        if self.side.is_none() {
            self.side_book = self.pos.book;
            self.side_chapter = self.pos.chapter;
        }
        self.strong_focus = false;
        self.side = Some(side);
    }

    /// Capítulos del libro marcado en la columna de libros.
    pub fn side_chapters(&self) -> u16 {
        self.main()
            .and_then(|b| b.sys.books.get(self.side_book))
            .map(|b| b.chapters())
            .unwrap_or(1)
    }

    /// Teclas de las columnas de libros y capítulos. Devuelve `true` si la usó.
    fn side_key(&mut self, key: KeyEvent) -> bool {
        let Some(side) = self.side else { return false };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            return false;
        }
        let books = self.main().map(|b| b.sys.books.len()).unwrap_or(0);
        let chapters = self.side_chapters() as usize;
        let (sel, len) = match side {
            Side::Books => (self.side_book, books),
            Side::Chapters => (self.side_chapter as usize - 1, chapters),
        };
        let last = len.saturating_sub(1);
        let new = match key.code {
            KeyCode::Char('j') | KeyCode::Down => (sel + self.take_count() as usize).min(last),
            KeyCode::Char('k') | KeyCode::Up => sel.saturating_sub(self.take_count() as usize),
            KeyCode::Char('G') => match self.count.take() {
                Some(n) => (n as usize).clamp(1, len.max(1)) - 1,
                None => last,
            },
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                match side {
                    Side::Books => self.side = Some(Side::Chapters),
                    Side::Chapters => {
                        let pos = Pos { book: self.side_book, chapter: self.side_chapter, verse: 1 };
                        self.side = None;
                        self.goto(pos, true);
                        self.align = Some(Align::Top);
                    }
                }
                return true;
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if side == Side::Chapters {
                    self.side = Some(Side::Books);
                }
                return true;
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                self.side = None;
                return true;
            }
            _ => return false,
        };
        match side {
            Side::Books => {
                if new != self.side_book {
                    self.side_book = new;
                    self.side_chapter = if new == self.pos.book { self.pos.chapter } else { 1 };
                }
            }
            Side::Chapters => self.side_chapter = new as u16 + 1,
        }
        true
    }

    fn window(&mut self, c: char) {
        match c {
            'v' | 's' => {
                let dir = if c == 's' { Dir::Col } else { Dir::Row };
                // Abre la siguiente Biblia instalada que no esté abierta.
                let open: Vec<String> = self.panes.iter().map(|p| p.bible.name().to_lowercase()).collect();
                let next = installed_bibles()
                    .into_iter()
                    .find(|c| !open.contains(&c.name.to_lowercase()))
                    .map(|c| c.name)
                    .or_else(|| self.panes.get(self.focus).map(|p| p.bible.name().to_string()));
                match next {
                    Some(n) => self.set_version(&n, Some(dir)),
                    None => self.message = Some((t("tui.install_first"), true)),
                }
            }
            'w' => {
                if self.side.is_some() {
                    self.side = None;
                    self.set_focus(0);
                } else if self.strong_focus {
                    self.strong_focus = false;
                    self.focus_side(Side::Books);
                } else if self.focus + 1 < self.panes.len() {
                    self.set_focus(self.focus + 1);
                } else if self.strong.is_some() {
                    self.strong_focus = true;
                } else {
                    self.focus_side(Side::Books);
                }
            }
            'l' => {
                if let Some(side) = self.side {
                    match side {
                        Side::Books => self.side = Some(Side::Chapters),
                        Side::Chapters => {
                            self.side = None;
                            // El panel más a la izquierda (y arriba).
                            let i = (0..self.panes.len())
                                .min_by_key(|&i| self.pane_rects.get(i).map(|r| (r.x, r.y)).unwrap_or_default())
                                .unwrap_or(0);
                            self.set_focus(i);
                        }
                    }
                } else if !self.strong_focus {
                    match split::neighbor(&self.pane_rects, self.focus, 'l') {
                        Some(i) => self.set_focus(i),
                        None if self.strong.is_some() => self.strong_focus = true,
                        None => {}
                    }
                }
            }
            'h' => {
                if let Some(side) = self.side {
                    if side == Side::Chapters {
                        self.side = Some(Side::Books);
                    }
                } else if self.strong_focus {
                    self.strong_focus = false;
                } else {
                    match split::neighbor(&self.pane_rects, self.focus, 'h') {
                        Some(i) => self.set_focus(i),
                        None => self.focus_side(Side::Chapters),
                    }
                }
            }
            'j' | 'k' => {
                if self.side.is_none() && !self.strong_focus
                    && let Some(i) = split::neighbor(&self.pane_rects, self.focus, c)
                {
                    self.set_focus(i);
                }
            }
            'b' => self.set_sync(None),
            'q' | 'c' => {
                if self.strong_focus {
                    self.strong = None;
                    self.strong_focus = false;
                } else {
                    self.close_pane();
                }
            }
            'o' => {
                self.side = None;
                let keep = self.focus;
                self.only(keep);
                self.strong = None;
                self.strong_focus = false;
            }
            _ => {}
        }
    }
}

/// Completa con Tab el nombre de módulo de `:v` / `:vs`.
fn complete(buf: &str, modules: &[String]) -> String {
    let Some((cmd, arg)) = buf.split_once(' ') else { return buf.to_string() };
    if !matches!(cmd, "v" | "version" | "e" | "vs" | "vsplit" | "split" | "sp") {
        return buf.to_string();
    }
    let hits: Vec<&String> = modules
        .iter()
        .filter(|m| m.to_lowercase().starts_with(&arg.to_lowercase()))
        .collect();
    // Con varias coincidencias, Tab va pasando a la siguiente.
    let pick = match hits.iter().position(|m| m.eq_ignore_ascii_case(arg)) {
        Some(i) => hits.get((i + 1) % hits.len()),
        None => hits.first(),
    };
    match pick {
        Some(m) => format!("{cmd} {m}"),
        None => buf.to_string(),
    }
}

/// Une las líneas de cada párrafo (los diccionarios vienen cortados a
/// ~60 columnas) para que el panel las acomode a su ancho.
fn reflow(s: &str) -> String {
    s.split("\n\n")
        .map(|p| p.lines().map(str::trim).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n\n")
}
