//! Estado de la TUI y manejo de teclas (vim motions).

use super::links::Link;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, mpsc};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::finder::{self, Finder, Index};
use super::help::{self, Help};
use super::highlight::{self, Mark};
use super::packages::{Outcome, Packages};
use super::picker::{self, Picker};
use super::split::{self, Dir, Node};
use super::state::{self, DictPos};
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
use crate::update;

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
}

pub enum Overlay {
    None,
    Packages(Box<Packages>),
    Help(Box<Help>),
    About,
    Finder(Box<Finder>),
    Picker(Box<Picker>),
    Themes(Box<ThemePicker>),
    Settings(settings::Settings),
}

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

mod mouse;
pub mod settings;
pub use mouse::PaneView;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    /// `Espacio`, la tecla líder.
    Leader,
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

/// El menú de `Tab` en la línea de comandos.
pub struct Completion {
    cmd: String,
    /// Lo que se escribe en la línea de comandos, y cómo se ve en el menú.
    items: Vec<String>,
    pub labels: Vec<String>,
    pub selected: usize,
}

#[derive(Default)]
pub struct StrongView {
    /// Números y palabra de la entrada (para guardarla entre sesiones).
    pub numbers: Vec<String>,
    pub word: Option<String>,
    pub title: String,
    pub body: String,
    pub scroll: usize,
    /// Las referencias a otros números, según el último dibujo, y la elegida.
    pub links: Vec<Link>,
    pub selected: Option<usize>,
    /// Hay que desplazarse hasta la elegida.
    pub reveal: bool,
    /// Las entradas por las que se llegó a esta.
    pub back: Vec<StrongView>,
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
    /// El idioma que se guarda (lo cambia `:lang`).
    pub lang: i18n::Lang,
    /// Comandos anteriores, y por dónde va `↑` en ellos: el sitio y lo que
    /// se había escrito.
    pub commands: Vec<String>,
    recalled: Option<(usize, String)>,
    /// Dónde quedaron los selectores (versión, libro, capítulo) del panel
    /// con foco en el último dibujo.
    pub selector_rects: [Rect; 3],
    /// Paneles y diccionario del último dibujo, para el ratón.
    pub views: Vec<PaneView>,
    pub dict_rect: Rect,
    /// Dónde quedó el texto de la entrada Strong, para tocar sus referencias.
    pub dict_body: Rect,
    pub completion: Option<Completion>,
    pub show_strongs: bool,
    /// Panel del diccionario en pantallas anchas aunque no haya entrada
    /// abierta (`gd`, `:set nodict`). Con una entrada abierta se ve igual.
    pub show_dict: bool,
    /// Versiones nuevas (ver `crate::update`).
    check_updates: bool,
    update_checked: Option<u64>,
    update_latest: Option<String>,
    update_told: Option<String>,
    update_rx: Option<mpsc::Receiver<Result<String, String>>>,
    /// Dónde se pidió el diccionario y dónde quedó en el último dibujo (en
    /// pantallas estrechas pasa abajo).
    pub dict_pos: DictPos,
    pub dict_at: DictPos,
    /// El diccionario Strong elegido (ver `state::Saved::dictionary`).
    dictionary: Option<String>,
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
    /// El diálogo de búsqueda cerrado, para reanudarlo (`g/`).
    finder: Option<Box<Finder>>,
    /// Índices de búsqueda por versión, los que se están armando y el canal
    /// por el que llegan.
    indexes: HashMap<String, Arc<Index>>,
    indexing: HashSet<String>,
    index_tx: mpsc::Sender<(String, Option<Index>)>,
    index_rx: mpsc::Receiver<(String, Option<Index>)>,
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
        let (index_tx, index_rx) = mpsc::channel();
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
            selector_rects: [Rect::default(); 3],
            views: Vec::new(),
            dict_rect: Rect::default(),
            dict_body: Rect::default(),
            completion: None,
            lang: state::language(&saved),
            commands: saved.commands.clone(),
            recalled: None,
            show_strongs: saved.strongs,
            show_dict: saved.dict,
            check_updates: saved.check_updates,
            update_checked: saved.update_checked,
            update_latest: saved.update_latest.clone(),
            update_told: saved.update_told.clone(),
            update_rx: None,
            dict_pos: saved.dict_pos,
            dict_at: saved.dict_pos,
            dictionary: saved.dictionary.clone(),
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
            finder: None,
            indexes: HashMap::new(),
            indexing: HashSet::new(),
            index_tx,
            index_rx,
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
            check_updates: self.check_updates,
            update_checked: self.update_checked,
            update_latest: self.update_latest.clone(),
            update_told: self.update_told.clone(),
            dict_pos: self.dict_pos,
            dictionary: self.dictionary.clone(),
            theme: Some(theme::current().key.to_string()),
            lang: Some(self.lang.code().to_string()),
            commands: self.commands.clone(),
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
        let dicts: Vec<Conf> = repo::installed().into_iter().filter(|c| c.defines('H') || c.defines('G')).collect();
        let mut body = String::new();
        let mut missing_dict = None;
        // Primero, cómo se tradujo en una Biblia en el idioma de la interfaz.
        if let Some(source) = self.strong_source() {
            self.ensure_index(source.clone());
            match self.indexes.get(&source) {
                Some(index) => {
                    for number in numbers {
                        let stats = index.stats(number);
                        if stats.times == 0 {
                            continue;
                        }
                        body.push_str(&format!("── {number} · {source} ──\n"));
                        body.push_str(&format!("{}\n\n", stats.words_line(12)));
                        body.push_str(&tf("strong.times", &[("times", &stats.times), ("verses", &stats.verses)]));
                        body.push('\n');
                        body.push_str(&tf("strong.most", &[("books", &stats.books_line(5))]));
                        body.push('\n');
                        body.push_str(&t("strong.see_all"));
                        body.push_str("\n\n");
                    }
                }
                None => body.push_str(&format!("{}\n\n", tf("finder.indexing", &[("module", &source)]))),
            }
        }
        for number in numbers {
            let prefix = number.chars().next().unwrap_or('H');
            let mine = pick_dictionaries(&dicts, prefix, self.dictionary.as_deref(), i18n::lang().code());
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
            ..StrongView::default()
        });
    }

    /// Salta a la entrada de una referencia, dejando esta para volver.
    pub fn follow_link(&mut self, number: &str) {
        let old = self.strong.take();
        self.show_strong(&[number.to_string()], None);
        match (&mut self.strong, old) {
            (Some(new), Some(mut old)) => {
                new.back = std::mem::take(&mut old.back);
                new.back.push(old);
            }
            // No está en los diccionarios: se queda la que había.
            (None, old) => self.strong = old,
            (Some(_), None) => {}
        }
    }

    /// Vuelve a la entrada anterior. `false` si no hay.
    fn link_back(&mut self) -> bool {
        let Some(view) = &mut self.strong else { return false };
        let Some(mut old) = view.back.pop() else { return false };
        old.back = std::mem::take(&mut view.back);
        self.strong = Some(old);
        true
    }

    /// La Biblia de la que salen las traducciones: con Strong y en el idioma
    /// de la interfaz, prefiriendo la del panel y luego la Reina-Valera 1909.
    fn strong_source(&self) -> Option<String> {
        let ui = i18n::lang().code();
        let mine: Vec<Conf> =
            installed_bibles().into_iter().filter(|c| c.has_strongs() && c.lang().starts_with(ui)).collect();
        let focused = self.main().map(|b| b.name());
        mine.iter()
            .find(|c| Some(c.name.as_str()) == focused)
            .or_else(|| mine.iter().find(|c| c.name.contains("1909")))
            .or_else(|| mine.first())
            .map(|c| c.name.clone())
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

    // ── Diálogo de búsqueda (`/`) ────────────────────────────────────

    fn open_finder(&mut self, query: &str) {
        let Some(current) = self.main().map(|b| b.name().to_string()) else {
            self.message = Some((t("tui.install_first"), true));
            return;
        };
        let versions: Vec<String> = installed_bibles().into_iter().map(|c| c.name).collect();
        // Un número Strong se busca en una versión que los traiga.
        let tagged = installed_bibles().iter().any(|c| c.name == current && c.has_strongs());
        let wanted = match self.strong_source() {
            Some(source) if !tagged && finder::strong_query(query).is_some() => source,
            _ => current,
        };
        let version = versions.iter().position(|v| *v == wanted).unwrap_or(0);
        self.overlay = Overlay::Finder(Box::new(Finder::new(query.trim().to_string(), versions, version)));
        self.load_index();
    }

    /// `g/`: el diálogo como se dejó, en modo normal. Si aún no se había
    /// abierto, con la última búsqueda guardada.
    fn resume_finder(&mut self) {
        let Some(mut fd) = self.finder.take() else {
            let query = self.last_search.as_ref().map(|s| s.0.clone()).unwrap_or_default();
            self.open_finder(&query);
            if let Overlay::Finder(fd) = &mut self.overlay {
                fd.normal = !fd.query.is_empty();
            }
            return;
        };
        if self.panes.is_empty() {
            return;
        }
        // Las versiones instaladas pueden haber cambiado.
        let name = fd.version_name().to_string();
        fd.versions = installed_bibles().into_iter().map(|c| c.name).collect();
        fd.version = fd.versions.iter().position(|v| *v == name).unwrap_or(0);
        fd.normal = !fd.query.is_empty();
        let (selected, scroll) = (fd.selected, fd.scroll);
        self.overlay = Overlay::Finder(fd);
        self.load_index();
        if let Overlay::Finder(fd) = &mut self.overlay {
            fd.selected = selected.min(fd.hits.len().saturating_sub(1));
            fd.scroll = scroll;
        }
    }

    fn close_finder(&mut self) {
        if let Overlay::Finder(fd) = std::mem::replace(&mut self.overlay, Overlay::None) {
            self.finder = Some(fd);
        }
    }

    /// Pone en el diálogo el índice de la versión elegida; si aún no existe,
    /// lo arma en otro hilo y llega por [`App::poll_index`].
    fn load_index(&mut self) {
        let Overlay::Finder(fd) = &mut self.overlay else { return };
        let name = fd.version_name().to_string();
        fd.index = self.indexes.get(&name).cloned();
        fd.refresh();
        if fd.index.is_none() {
            self.ensure_index(name);
        }
    }

    /// Arma en otro hilo el índice de `name`, si no está ni en camino.
    fn ensure_index(&mut self, name: String) {
        if self.indexes.contains_key(&name) || self.indexing.contains(&name) {
            return;
        }
        let Some(conf) = installed_bibles().into_iter().find(|c| c.name == name) else { return };
        self.indexing.insert(name.clone());
        let tx = self.index_tx.clone();
        std::thread::spawn(move || {
            // Si la TUI ya se cerró no hay a quién avisar.
            let _ = tx.send((name, Index::build(conf)));
        });
    }

    fn poll_index(&mut self) {
        while let Ok((name, index)) = self.index_rx.try_recv() {
            // Fuera de `indexing` quedó obsoleto: cambiaron los paquetes.
            if !self.indexing.remove(&name) {
                continue;
            }
            let Some(index) = index else {
                self.message = Some((tf("finder.failed", &[("module", &name)]), true));
                continue;
            };
            let index = Arc::new(index);
            if let Overlay::Finder(fd) = &mut self.overlay
                && fd.version_name() == name
            {
                fd.index = Some(index.clone());
                fd.refresh();
            }
            self.indexes.insert(name.clone(), index);
            // El panel Strong esperaba este índice para sus traducciones.
            if self.strong_source().is_some_and(|s| s == name)
                && let Some(view) = &self.strong
            {
                let (numbers, word, scroll) = (view.numbers.clone(), view.word.clone(), view.scroll);
                let message = self.message.take();
                self.show_strong(&numbers, word.as_deref());
                self.message = message;
                if let Some(view) = &mut self.strong {
                    view.scroll = scroll;
                }
            }
        }
    }

    fn finder_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let page = self.view_height.saturating_sub(2).max(1) as isize;
        let Overlay::Finder(fd) = &mut self.overlay else { return };
        match (key.code, ctrl) {
            (KeyCode::Enter, _) => {
                if let Some(hit) = fd.current() {
                    let (version, query) = (fd.version_name().to_string(), fd.query.clone());
                    self.close_finder();
                    self.open_hit(&version, hit.pos, query);
                }
            }
            (KeyCode::Tab, _) => {
                fd.step_version(1);
                self.load_index();
            }
            (KeyCode::BackTab, _) => {
                fd.step_version(-1);
                self.load_index();
            }
            (KeyCode::Down, _) | (KeyCode::Char('n' | 'j'), true) => fd.step(1),
            (KeyCode::Up, _) | (KeyCode::Char('p' | 'k'), true) => fd.step(-1),
            (KeyCode::PageDown, _) => fd.step(page),
            (KeyCode::PageUp, _) => fd.step(-page),
            (KeyCode::Home, _) => fd.step(isize::MIN),
            (KeyCode::End, _) => fd.step(isize::MAX),
            // Modo normal.
            (KeyCode::Esc | KeyCode::Char('q'), false) if fd.normal => self.close_finder(),
            (KeyCode::Char('j'), false) if fd.normal => fd.step(1),
            (KeyCode::Char('k'), false) if fd.normal => fd.step(-1),
            (KeyCode::Char('d'), true) if fd.normal => fd.step(page / 2),
            (KeyCode::Char('u'), true) if fd.normal => fd.step(-page / 2),
            (KeyCode::Char('g'), false) if fd.normal => fd.step(isize::MIN),
            (KeyCode::Char('G'), false) if fd.normal => fd.step(isize::MAX),
            (KeyCode::Char('i' | 'a' | '/'), false) if fd.normal => fd.normal = false,
            _ if fd.normal => {}
            // Escribiendo la consulta.
            (KeyCode::Esc, _) => fd.normal = true,
            (KeyCode::Backspace, _) => {
                fd.query.pop();
                fd.refresh();
            }
            (KeyCode::Char('u'), true) => {
                fd.query.clear();
                fd.refresh();
            }
            (KeyCode::Char('w'), true) => {
                let kept = fd.query.trim_end().rfind(' ').map_or(0, |i| i + 1);
                fd.query.truncate(kept);
                fd.refresh();
            }
            (KeyCode::Char(c), false) => {
                fd.query.push(c);
                fd.refresh();
                if finder::strong_query(&fd.query).is_some() {
                    self.use_tagged_version();
                }
            }
            _ => {}
        }
    }

    /// Al teclear un número Strong en una versión que no los trae, se pasa a
    /// una que sí.
    fn use_tagged_version(&mut self) {
        let Some(source) = self.strong_source() else { return };
        let bibles = installed_bibles();
        let Overlay::Finder(fd) = &mut self.overlay else { return };
        if bibles.iter().any(|c| c.name == fd.version_name() && c.has_strongs()) {
            return;
        }
        if let Some(i) = fd.versions.iter().position(|v| *v == source) {
            fd.version = i;
            self.load_index();
        }
    }

    /// Va a un resultado, en la versión donde se encontró: la de un panel
    /// que ya la muestre o, si no, en el panel con foco. `n` / `N` repiten
    /// después la misma búsqueda.
    fn open_hit(&mut self, version: &str, pos: Pos, query: String) {
        self.push_jump();
        match self.panes.iter().position(|p| p.bible.name() == version) {
            Some(i) if self.main().is_some_and(|b| b.name() != version) => self.set_focus(i),
            Some(_) => {}
            None => self.set_version(version, None),
        }
        if self.main().is_none_or(|b| b.name() != version) {
            return;
        }
        self.goto(pos, false);
        self.align = Some(Align::Center);
        if let Some(number) = finder::strong_query(&query) {
            // El cursor en la palabra de ese número; `n` / `N` siguen con la
            // búsqueda de texto anterior.
            let word = self.focused_words().iter().position(|(_, n)| n.contains(&number));
            self.panes[self.focus].word = word;
            return;
        }
        let first = norm(query.split_whitespace().next().unwrap_or(""));
        let word = self.focused_words().iter().position(|(w, _)| norm(w).contains(&first));
        self.panes[self.focus].word = word;
        self.last_search = Some((query, true));
    }

    // ── Versiones nuevas ──────────────────────────────────────────────

    /// Al arrancar: pregunta a GitHub si toca.
    pub fn start_update_check(&mut self) {
        if self.check_updates && self.update_rx.is_none() && update::due(self.update_checked, update::now()) {
            self.update_rx = Some(update::spawn());
        }
    }

    fn poll_update(&mut self) {
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(Ok(latest)) => {
                    self.update_checked = Some(update::now());
                    self.update_latest = Some(latest);
                    self.update_rx = None;
                }
                // Sin conexión no se dice nada; el próximo arranque pregunta.
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => self.update_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // Se avisa una vez por versión, sin tapar otro mensaje.
        if self.message.is_none()
            && let Some(latest) = self.newer_version().map(str::to_string)
            && self.update_told.as_ref() != Some(&latest)
        {
            self.message = Some((tf("update.notice", &[("version", &latest)]), false));
            self.update_told = Some(latest);
        }
    }

    /// La versión posterior a esta que se sabe que hay.
    pub fn newer_version(&self) -> Option<&str> {
        self.update_latest.as_deref().filter(|v| update::newer(v, update::CURRENT))
    }

    fn set_update_check(&mut self, on: bool) {
        self.check_updates = on;
        self.message = Some((t(if on { "update.check_on" } else { "update.check_off" }), false));
        self.start_update_check();
    }

    // ── Ayuda (`?`, `F1`) ─────────────────────────────────────────────

    fn open_help(&mut self) {
        let first = if self.strong_focus || self.visual.is_some() { help::STUDY } else { 0 };
        self.overlay = Overlay::Help(Box::new(Help::new(first)));
    }

    fn help_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Overlay::Help(h) = &mut self.overlay else { return };
        let rows = h.rows();
        let last = rows.len().saturating_sub(1);
        if h.typing {
            match key.code {
                KeyCode::F(1) => self.overlay = Overlay::None,
                KeyCode::Esc if h.filter.is_empty() => h.typing = false,
                KeyCode::Esc => {
                    h.filter.clear();
                    h.reset();
                }
                KeyCode::Enter => h.typing = false,
                KeyCode::Backspace => {
                    h.filter.pop();
                    h.reset();
                }
                KeyCode::Down => h.cursor = (h.cursor + 1).min(last),
                KeyCode::Up => h.cursor = h.cursor.saturating_sub(1),
                KeyCode::Char('n') if ctrl => h.cursor = (h.cursor + 1).min(last),
                KeyCode::Char('p') if ctrl => h.cursor = h.cursor.saturating_sub(1),
                KeyCode::Char(c) if !ctrl => {
                    h.filter.push(c);
                    h.reset();
                }
                _ => {}
            }
            return;
        }
        let row = rows.get(h.cursor.min(last));
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => h.cursor = (h.cursor + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => h.cursor = h.cursor.saturating_sub(1),
            KeyCode::PageDown | KeyCode::Char(' ') => h.cursor = (h.cursor + 10).min(last),
            KeyCode::PageUp => h.cursor = h.cursor.saturating_sub(10),
            KeyCode::Home | KeyCode::Char('g') => h.cursor = 0,
            KeyCode::End | KeyCode::Char('G') => h.cursor = last,
            KeyCode::Char('/') => h.typing = true,
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(help::Row::Head { section, .. }) = row {
                    h.closed.remove(section);
                }
            }
            // Pliega la sección del cursor y deja el cursor en su nombre.
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(r) = row {
                    let section = r.section();
                    h.closed.insert(section);
                    h.cursor = rows
                        .iter()
                        .position(|r| matches!(r, help::Row::Head { section: s, .. } if *s == section))
                        .unwrap_or(0);
                }
            }
            KeyCode::Enter => match row {
                Some(help::Row::Head { section, open, .. }) => {
                    if *open {
                        h.closed.insert(*section);
                    } else {
                        h.closed.remove(section);
                    }
                }
                Some(help::Row::Key { entry, .. }) if !entry.2.is_empty() => {
                    let run = entry.2;
                    self.overlay = Overlay::None;
                    self.run_help(run);
                }
                _ => {}
            },
            KeyCode::Esc if !h.filter.is_empty() => {
                h.filter.clear();
                h.reset();
            }
            KeyCode::Esc | KeyCode::Char('?' | 'q') | KeyCode::F(1) => self.overlay = Overlay::None,
            _ => {}
        }
    }

    /// Hace lo que dice una entrada de la ayuda (ver `help::SECTIONS`).
    fn run_help(&mut self, run: &str) {
        if let Some(cmd) = run.strip_prefix(':') {
            if cmd.is_empty() || cmd.ends_with(' ') {
                self.mode = Mode::Command(cmd.to_string());
            } else {
                self.command(cmd);
            }
            return;
        }
        let mut ctrl = false;
        for c in run.chars() {
            if c == '^' {
                ctrl = true;
                continue;
            }
            let modifiers = if ctrl { KeyModifiers::CONTROL } else { KeyModifiers::NONE };
            ctrl = false;
            self.key(KeyEvent::new(KeyCode::Char(c), modifiers));
        }
    }

    // ── Selectores (`gv`, `gb`, `gc`) ────────────────────────────────

    fn open_picker(&mut self, kind: picker::Kind) {
        let Some(b) = self.main() else {
            self.message = Some((t("tui.install_first"), true));
            return;
        };
        let (items, current) = match kind {
            picker::Kind::Version => {
                // Las que traen números Strong van marcadas.
                let bibles = installed_bibles();
                let current = bibles.iter().position(|c| c.name == b.name()).unwrap_or(0);
                let items = bibles.into_iter().map(|c| {
                    picker::Item::new(version_label(&c), vec![books::norm(&c.name)])
                });
                (items.collect(), current)
            }
            picker::Kind::Book => {
                let items = b.sys.books.iter().map(|d| picker::Item::new(books::display_name(d), books::aliases(d)));
                (items.collect(), self.pos.book)
            }
            picker::Kind::Chapter => {
                let items = (1..=b.book(self.pos).chapters()).map(|c| picker::Item::new(c.to_string(), Vec::new()));
                (items.collect(), self.pos.chapter as usize - 1)
            }
        };
        self.visual = None;
        self.strong_focus = false;
        self.overlay = Overlay::Picker(Box::new(Picker::new(kind, items, current)));
    }

    fn picker_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Overlay::Picker(p) = &mut self.overlay else { return };
        // En la cuadrícula `hjkl` mueven; en las listas se escriben.
        let grid = p.kind == picker::Kind::Chapter;
        let row = p.columns.max(1) as isize;
        match (key.code, ctrl) {
            (KeyCode::Esc, _) => self.overlay = Overlay::None,
            (KeyCode::Enter, _) => {
                if let Some(i) = p.chosen() {
                    let kind = p.kind;
                    self.overlay = Overlay::None;
                    self.pick(kind, i);
                }
            }
            (KeyCode::Tab, _) => {
                let kind = p.kind.step(1);
                self.open_picker(kind);
            }
            (KeyCode::BackTab, _) => {
                let kind = p.kind.step(-1);
                self.open_picker(kind);
            }
            (KeyCode::Down, _) | (KeyCode::Char('n' | 'j'), true) => p.step(row),
            (KeyCode::Up, _) | (KeyCode::Char('p' | 'k'), true) => p.step(-row),
            (KeyCode::Char('j'), false) if grid => p.step(row),
            (KeyCode::Char('k'), false) if grid => p.step(-row),
            (KeyCode::Right, _) | (KeyCode::Char('l'), false) if grid => p.step(1),
            (KeyCode::Left, _) | (KeyCode::Char('h'), false) if grid => p.step(-1),
            (KeyCode::Home, _) => p.step(isize::MIN),
            (KeyCode::End, _) => p.step(isize::MAX),
            (KeyCode::PageDown, _) => p.step(10 * row),
            (KeyCode::PageUp, _) => p.step(-10 * row),
            (KeyCode::Backspace, _) => {
                p.query.pop();
                p.refresh();
            }
            (KeyCode::Char('u'), true) => {
                p.query.clear();
                p.refresh();
            }
            (KeyCode::Char(c), false) if !grid || c.is_ascii_digit() => {
                p.query.push(c);
                p.refresh();
            }
            _ => {}
        }
    }

    /// Aplica lo elegido al panel con foco. Tras el libro se pide el capítulo.
    fn pick(&mut self, kind: picker::Kind, i: usize) {
        match kind {
            picker::Kind::Version => {
                if let Some(name) = self.module_names().get(i) {
                    self.set_version(name, None);
                }
            }
            picker::Kind::Book => {
                if i != self.pos.book {
                    self.goto(Pos { book: i, chapter: 1, verse: 1 }, true);
                    self.align = Some(Align::Top);
                }
                if self.main().is_some_and(|b| b.book(self.pos).chapters() > 1) {
                    self.open_picker(picker::Kind::Chapter);
                }
            }
            picker::Kind::Chapter => {
                let chapter = i as u16 + 1;
                if chapter != self.pos.chapter {
                    self.goto(Pos { chapter, verse: 1, ..self.pos }, true);
                    self.align = Some(Align::Top);
                }
            }
        }
    }

    /// `Tab` / `Shift-Tab` en la línea de comandos: abre el menú con las
    /// opciones del comando o pasa a la siguiente.
    /// Guarda un comando; repetido, pasa a ser el último.
    fn remember(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.commands.retain(|c| c != line);
        self.commands.push(line.to_string());
        let extra = self.commands.len().saturating_sub(HISTORY);
        self.commands.drain(..extra);
    }

    /// Como en Vim: el comando anterior (o siguiente) que empieza por lo que
    /// se había escrito.
    fn recall(&mut self, older: bool) {
        let Mode::Command(buf) = &self.mode else { return };
        let (at, typed) = self.recalled.clone().unwrap_or_else(|| (self.commands.len(), buf.clone()));
        let fits = |i: &usize| self.commands[*i].starts_with(&typed);
        let found = if older {
            (0..at).rev().find(fits)
        } else {
            (at + 1..self.commands.len()).find(fits)
        };
        let (at, line) = match found {
            Some(i) => (i, self.commands[i].clone()),
            // Pasado el último, lo que se estaba escribiendo.
            None if !older => (self.commands.len(), typed.clone()),
            None => return,
        };
        self.recalled = Some((at, typed));
        self.completion = None;
        self.mode = Mode::Command(line);
    }

    fn complete(&mut self, line: &str, forward: bool) {
        match &mut self.completion {
            Some(c) => {
                let n = c.items.len();
                c.selected = (c.selected + if forward { 1 } else { n - 1 }) % n;
            }
            None => {
                let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
                let options = if is_dict_command(cmd) { dictionary_options() } else { self.module_names() };
                let items = completions(cmd, arg.trim(), &options);
                if items.is_empty() {
                    return;
                }
                let selected = if forward { 0 } else { items.len() - 1 };
                let installed = repo::installed();
                let labels = items
                    .iter()
                    .map(|i| match installed.iter().find(|c| c.name == *i) {
                        _ if is_dict_command(cmd) && i == "auto" => format!("auto · {}", t("dic.auto")),
                        Some(c) if is_dict_command(cmd) => format!("{i} ({})", c.lang()),
                        Some(c) if c.kind() == Kind::Bible => version_label(c),
                        _ => i.clone(),
                    })
                    .collect();
                self.completion = Some(Completion { cmd: cmd.to_string(), items, labels, selected });
            }
        }
        if let Some(c) = &self.completion {
            self.mode = Mode::Command(format!("{} {}", c.cmd, c.items[c.selected]));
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
            "settings" | "ajustes" => self.open_settings(),
            "set" | "se" => match arg {
                "" => self.open_settings(),
                "strongs" | "strong" => self.show_strongs = true,
                "nostrongs" | "nostrong" => self.show_strongs = false,
                "strongs!" | "invstrongs" => self.show_strongs = !self.show_strongs,
                "dict" => self.set_dict(true),
                "checkupdates" => self.set_update_check(true),
                "nocheckupdates" => self.set_update_check(false),
                "nodict" => self.set_dict(false),
                "dict!" | "invdict" => self.toggle_dict(),
                "sync" | "scrollbind" | "scb" => self.set_sync(Some(true)),
                "nosync" | "noscrollbind" | "noscb" => self.set_sync(Some(false)),
                "sync!" | "invsync" | "scrollbind!" | "scb!" => self.set_sync(None),
                _ => match arg.strip_prefix("dict=").and_then(DictPos::parse) {
                    Some(pos) => {
                        self.dict_pos = pos;
                        self.dict_at = pos;
                        self.set_dict(true);
                    }
                    None => self.message = Some((tf("cmd.unknown_option", &[("option", &arg)]), true)),
                },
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
            c if is_dict_command(c) => self.set_dictionary(arg),
            "pkg" | "packages" | "paquetes" => self.open_packages(),
            "help" | "h" | "ayuda" => self.open_help(),
            "about" | "acerca" => self.overlay = Overlay::About,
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
                    i18n::set(l);
                    self.lang = l;
                    // La entrada abierta tiene textos traducidos.
                    if let Some(view) = &self.strong {
                        let (numbers, word) = (view.numbers.clone(), view.word.clone());
                        self.show_strong(&numbers, word.as_deref());
                    }
                    self.message = Some((tf("cmd.lang_set", &[("lang", &l.code())]), false));
                }
                None => self.message = Some((tf("cmd.unknown_option", &[("option", &arg)]), true)),
            },
            _ => self.goto_reference(line),
        }
    }

    /// `:dict NAME|all|auto`: de qué diccionarios sale el panel Strong.
    fn set_dictionary(&mut self, arg: &str) {
        let current = || match self.dictionary.as_deref() {
            None => "auto".to_string(),
            Some(ALL_DICTIONARIES) => t("dic.all"),
            Some(name) => name.to_string(),
        };
        if arg.is_empty() {
            self.message = Some((tf("dic.current", &[("name", &current())]), false));
            return;
        }
        self.dictionary = match arg {
            "auto" => None,
            "todos" | "all" => Some(ALL_DICTIONARIES.to_string()),
            _ => {
                let found = repo::installed()
                    .into_iter()
                    .find(|c| c.name.eq_ignore_ascii_case(arg) && (c.defines('H') || c.defines('G')));
                let Some(conf) = found else {
                    self.message = Some((tf("dic.unknown", &[("name", &arg)]), true));
                    return;
                };
                Some(conf.name)
            }
        };
        let name = match self.dictionary.as_deref() {
            None => "auto".to_string(),
            Some(ALL_DICTIONARIES) => t("dic.all"),
            Some(name) => name.to_string(),
        };
        self.message = Some((tf("dic.current", &[("name", &name)]), false));
        if let Some(view) = &self.strong {
            let (numbers, word) = (view.numbers.clone(), view.word.clone());
            self.show_strong(&numbers, word.as_deref());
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
            (markup::render(&t("sample.verse"), Markup::Plain), format!(" {} ", t("sample.title")), t("sample.ref"))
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
        self.poll_index();
        self.poll_update();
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
                    self.indexes.clear();
                    self.indexing.clear();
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
                Pending::Leader => "␣",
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
            self.completion = None;
            self.count = None;
            self.pending = None;
            return;
        }
        match &mut self.mode {
            Mode::Command(buf) => {
                if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                    let current = buf.clone();
                    self.complete(&current, key.code == KeyCode::Tab);
                    return;
                }
                self.completion = None;
                // `↑` / `↓` (o `Ctrl-p` / `Ctrl-n`): los comandos anteriores.
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Up => return self.recall(true),
                    KeyCode::Down => return self.recall(false),
                    KeyCode::Char('p') if ctrl => return self.recall(true),
                    KeyCode::Char('n') if ctrl => return self.recall(false),
                    _ => self.recalled = None,
                }
                let Mode::Command(buf) = &mut self.mode else { return };
                match key.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Enter => {
                        let line = buf.clone();
                        self.mode = Mode::Normal;
                        self.remember(&line);
                        self.command(&line);
                    }
                    KeyCode::Backspace => {
                        if buf.pop().is_none() {
                            self.mode = Mode::Normal;
                        }
                    }
                    KeyCode::Char(c) => buf.push(c),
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
        if matches!(self.overlay, Overlay::About) {
            self.overlay = Overlay::None;
            return;
        }
        if matches!(self.overlay, Overlay::Help(_)) {
            self.help_key(key);
            return;
        }
        if matches!(self.overlay, Overlay::Picker(_)) {
            self.picker_key(key);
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
                        self.indexes.clear();
                        self.indexing.clear();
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
            Overlay::Settings(_) => return self.settings_key(key),
            Overlay::About | Overlay::Help(_) | Overlay::Finder(_) | Overlay::Picker(_) | Overlay::None => {}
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
            (KeyCode::Char('/'), false) => {
                self.count = None;
                self.open_finder("")
            }
            (KeyCode::Char('?'), false) | (KeyCode::F(1), _) => self.open_help(),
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
            (KeyCode::Char(' '), false) => self.pending = Some(Pending::Leader),
            (KeyCode::Char('q'), false) => self.message = Some((t("tui.close_hint"), false)),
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
        // Las referencias: `w` y `b` las recorren, `Enter` salta y
        // `Retroceso` (o `Ctrl-o`) vuelve.
        if (key.code == KeyCode::Backspace || (ctrl && key.code == KeyCode::Char('o'))) && self.link_back() {
            return true;
        }
        if let Some(view) = &mut self.strong {
            let n = view.links.len();
            match key.code {
                KeyCode::Char('w' | 'b') if !ctrl && n > 0 => {
                    let forward = key.code == KeyCode::Char('w');
                    view.selected = Some(match view.selected {
                        Some(i) if forward => (i + 1) % n,
                        Some(i) => (i + n - 1) % n,
                        // La primera a la vista.
                        None => view.links.iter().position(|l| l.row >= view.scroll).unwrap_or(0),
                    });
                    view.reveal = true;
                    return true;
                }
                KeyCode::Esc if view.selected.is_some() => {
                    view.selected = None;
                    return true;
                }
                KeyCode::Enter => {
                    if let Some(number) = view.selected.and_then(|i| view.links.get(i)).map(|l| l.number.clone()) {
                        self.follow_link(&number);
                        return true;
                    }
                }
                _ => {}
            }
        }
        // `Enter`: los versículos donde sale el número de la entrada.
        if key.code == KeyCode::Enter {
            let Some(number) = self.strong.as_ref().and_then(|v| v.numbers.first().cloned()) else { return false };
            self.open_finder(&number);
            return true;
        }
        let Some(view) = &mut self.strong else { return false };
        match (key.code, ctrl) {
            (KeyCode::Char('j') | KeyCode::Down, false) => view.scroll += self.count.take().unwrap_or(1) as usize,
            (KeyCode::Char('k') | KeyCode::Up, false) => {
                view.scroll = view.scroll.saturating_sub(self.count.take().unwrap_or(1) as usize)
            }
            (KeyCode::Char('d'), true) => view.scroll += half,
            (KeyCode::Char('u'), true) => view.scroll = view.scroll.saturating_sub(half),
            (KeyCode::Char('G'), false) => view.scroll = usize::MAX / 2,
            (KeyCode::Esc, false) => {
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
                if self.strong_focus {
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
            (Pending::G, '/') => self.resume_finder(),
            (Pending::G, 'd') => self.toggle_dict(),
            (Pending::G, 'v') => self.open_picker(picker::Kind::Version),
            (Pending::G, 'b') => self.open_picker(picker::Kind::Book),
            (Pending::G, 'c') => self.open_picker(picker::Kind::Chapter),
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
            (Pending::Leader, ',') if !ctrl => self.open_settings(),
            (Pending::Leader, 'q') if !ctrl => {
                if self.strong.is_some() {
                    self.strong = None;
                    self.strong_focus = false;
                } else {
                    self.close_pane();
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
                if self.strong_focus {
                    self.strong_focus = false;
                    self.set_focus(0);
                } else if self.focus + 1 < self.panes.len() {
                    self.set_focus(self.focus + 1);
                } else if self.strong.is_some() {
                    self.strong_focus = true;
                } else {
                    self.set_focus(0);
                }
            }
            'h' | 'j' | 'k' | 'l' => {
                // La dirección hacia el diccionario y la de volver.
                let (to, back) = match self.dict_at {
                    DictPos::Right => ('l', 'h'),
                    DictPos::Left => ('h', 'l'),
                    DictPos::Bottom => ('j', 'k'),
                };
                if self.strong_focus {
                    if c == back {
                        self.strong_focus = false;
                    }
                } else if let Some(i) = split::neighbor(&self.pane_rects, self.focus, c) {
                    self.set_focus(i);
                } else if c == to && self.strong.is_some() {
                    self.strong_focus = true;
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
                let keep = self.focus;
                self.only(keep);
                self.strong = None;
                self.strong_focus = false;
            }
            _ => {}
        }
    }
}

/// El nombre de una versión en las listas.
fn version_label(c: &Conf) -> String {
    if c.has_strongs() { format!("{} (Strong)", c.name) } else { c.name.clone() }
}

/// Las opciones de `:cmd` que empiezan por `arg`.
const ALL_DICTIONARIES: &str = "*";

/// Cuántos comandos se recuerdan.
const HISTORY: usize = 50;

fn is_dict_command(cmd: &str) -> bool {
    matches!(cmd, "dic" | "dict" | "diccionario")
}

/// Lo que ofrece `:dict` al pulsar `Tab`.
fn dictionary_options() -> Vec<String> {
    let mut out = vec!["auto".to_string(), "all".to_string()];
    out.extend(repo::installed().into_iter().filter(|c| c.defines('H') || c.defines('G')).map(|c| c.name));
    out
}

/// Los diccionarios que definen un número `H` o `G` según lo elegido. Sin
/// elección (o si el elegido no trae ese idioma), los del idioma de la
/// interfaz, y si no hay, todos.
fn pick_dictionaries<'a>(dicts: &'a [Conf], prefix: char, chosen: Option<&str>, ui: &str) -> Vec<&'a Conf> {
    let mut mine: Vec<&Conf> = dicts.iter().filter(|c| c.defines(prefix)).collect();
    if chosen == Some(ALL_DICTIONARIES) {
        return mine;
    }
    if let Some(one) = mine.iter().find(|c| Some(c.name.as_str()) == chosen) {
        return vec![one];
    }
    if mine.iter().any(|c| c.lang().starts_with(ui)) {
        mine.retain(|c| c.lang().starts_with(ui));
    }
    mine
}

fn completions(cmd: &str, arg: &str, modules: &[String]) -> Vec<String> {
    let arg = norm(arg);
    match cmd {
        "set" | "se" => ["dict=right", "dict=left", "dict=bottom"]
            .iter()
            .filter(|o| o.starts_with(&arg))
            .map(|o| o.to_string())
            .collect(),
        "v" | "version" | "e" | "vs" | "vsplit" | "split" | "sp" | "dic" | "dict" | "diccionario" => {
            modules.iter().filter(|m| norm(m).starts_with(&arg)).cloned().collect()
        }
        "lang" => i18n::Lang::ALL.iter().map(|l| l.code()).filter(|c| c.starts_with(&arg)).map(String::from).collect(),
        "hl" | "highlight" => ["yellow", "blue", "green", "orange", "user"]
            .iter()
            .filter(|c| c.starts_with(&arg))
            .map(|c| c.to_string())
            .collect(),
        "theme" | "tema" | "colorscheme" | "colo" => theme::THEMES
            .iter()
            .filter(|p| norm(p.key).starts_with(&arg) || norm(&p.name()).starts_with(&arg))
            .map(|p| p.key.to_string())
            .collect(),
        _ => Vec::new(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionaries_follow_the_choice_or_the_language() {
        let dict = |name: &str, lang: &str, features: &str| {
            Conf::parse(&format!("[{name}]\nLang={lang}\n{features}")).unwrap()
        };
        let dicts = [
            dict("Strong-ES", "es", "Feature=HebrewDef\nFeature=GreekDef\n"),
            dict("StrongsGreek", "en", "Feature=GreekDef\n"),
        ];
        let names = |prefix, chosen, ui| -> Vec<String> {
            pick_dictionaries(&dicts, prefix, chosen, ui).iter().map(|c| c.name.clone()).collect()
        };
        assert_eq!(names('G', None, "es"), ["Strong-ES"]);
        assert_eq!(names('G', Some("*"), "es"), ["Strong-ES", "StrongsGreek"]);
        assert_eq!(names('G', Some("StrongsGreek"), "es"), ["StrongsGreek"]);
        // El elegido no trae hebreo: se vuelve a la elección automática.
        assert_eq!(names('H', Some("StrongsGreek"), "es"), ["Strong-ES"]);
        assert_eq!(names('G', None, "en"), ["StrongsGreek"]);
    }

    #[test]
    fn completions_filter_versions_and_themes() {
        let modules = vec!["NTV".to_string(), "RVR1960".to_string(), "SpaRV1909".to_string()];
        assert_eq!(completions("v", "", &modules), modules);
        assert_eq!(completions("vs", "s", &modules), vec!["SpaRV1909"]);
        assert_eq!(completions("theme", "oce", &modules), vec!["ocean"]);
        assert_eq!(completions("lang", "d", &modules), vec!["de"]);
        assert!(completions("q", "", &modules).is_empty());
    }
}
