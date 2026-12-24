//! Gestor de paquetes dentro de la TUI (`gp`): buscar, instalar y quitar
//! módulos. Las descargas corren en otro hilo.

use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::i18n::{t, tf};
use crate::repo::{self, Entry};
use crate::sword::conf::Kind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KindFilter {
    Bibles,
    Dictionaries,
    All,
}

impl KindFilter {
    pub fn label(self) -> String {
        match self {
            KindFilter::Bibles => t("kind.bible"),
            KindFilter::Dictionaries => t("kind.dictionary"),
            KindFilter::All => t("pkg.all"),
        }
    }
}

/// El filtro que se está escribiendo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Text,
    Lang,
}

pub enum Job {
    Updated(Result<usize, String>),
    Installed(String, Result<(), String>),
}

pub struct Packages {
    all: Vec<Entry>,
    pub shown: Vec<usize>,
    pub filter: String,
    /// Código de idioma (`es`, `grc`…); vacío, todos.
    pub lang: String,
    pub typing: Option<Typing>,
    /// El idioma de antes de escribir otro, por si se cancela con `Esc`.
    lang_before: String,
    pub selected: usize,
    pub scroll: usize,
    pub kind: KindFilter,
    pub only_strongs: bool,
    pub only_installed: bool,
    /// Tipo e idioma de antes de `I`, para volver a ellos.
    before_installed: Option<(KindFilter, String)>,
    pub installed: HashSet<String>,
    pub busy: Option<String>,
    pending_g: bool,
    rx: Option<Receiver<Job>>,
}

/// Lo que el gestor le pide a la aplicación.
pub enum Outcome {
    None,
    Close,
    Message(String, bool),
    /// Se instaló o quitó algo: hay que refrescar la lista de módulos.
    Changed(Option<String>, String),
}

impl Packages {
    pub fn new() -> Packages {
        // Empieza mostrando los módulos en el idioma de la interfaz.
        let mut p = Packages::empty(crate::i18n::lang().code());
        p.reload();
        if !repo::has_catalogs() {
            p.start_update();
        }
        p
    }

    fn empty(lang: &str) -> Packages {
        Packages {
            all: Vec::new(),
            shown: Vec::new(),
            filter: String::new(),
            lang: lang.to_string(),
            typing: None,
            lang_before: String::new(),
            selected: 0,
            scroll: 0,
            kind: KindFilter::Bibles,
            only_strongs: false,
            only_installed: false,
            before_installed: None,
            installed: HashSet::new(),
            busy: None,
            pending_g: false,
            rx: None,
        }
    }

    fn reload(&mut self) {
        let mut seen = HashSet::new();
        let mut all: Vec<Entry> = repo::catalog()
            .into_iter()
            .filter(|e| !e.conf.locked())
            .filter(|e| seen.insert(e.conf.name.to_lowercase()))
            .collect();
        // Módulos instalados que no están en ningún catálogo (p. ej. importados a mano).
        for conf in repo::installed() {
            if !conf.locked() && seen.insert(conf.name.to_lowercase()) {
                all.push(Entry { repo: &repo::LOCAL, conf });
            }
        }
        all.sort_by_key(|e| (e.conf.lang().to_lowercase(), e.conf.name.to_lowercase()));
        self.all = all;
        self.refresh_installed();
        self.apply();
    }

    fn refresh_installed(&mut self) {
        self.installed = repo::installed().iter().map(|c| c.name.to_lowercase()).collect();
    }

    pub fn apply(&mut self) {
        let words: Vec<String> = deunicode::deunicode(&self.filter)
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let langs: HashSet<String> = self
            .all
            .iter()
            .map(|e| e.conf.lang().to_lowercase())
            .flat_map(|l| {
                let base = l.split(['-', '_']).next().unwrap_or("").to_string();
                [l, base]
            })
            .collect();
        let langs: HashSet<&str> = langs.iter().map(String::as_str).collect();
        let is_lang = |lang: &str, code: &str| lang == code || lang.split(['-', '_']).next() == Some(code);
        let wanted = self.lang.trim().to_lowercase();
        // A medio escribir, lo que empieza así.
        let whole = langs.contains(wanted.as_str());
        self.shown = self
            .all
            .iter()
            .enumerate()
            .filter(|(_, e)| match self.kind {
                KindFilter::Bibles => e.conf.kind() == Kind::Bible,
                KindFilter::Dictionaries => e.conf.kind() == Kind::Dictionary,
                KindFilter::All => true,
            })
            .filter(|(_, e)| !self.only_strongs || e.conf.has_strongs())
            .filter(|(_, e)| !self.only_installed || self.installed.contains(&e.conf.name.to_lowercase()))
            .filter(|(_, e)| {
                let lang = e.conf.lang().to_lowercase();
                if whole { is_lang(&lang, &wanted) } else { lang.starts_with(&wanted) }
            })
            .filter(|(_, e)| {
                let lang = e.conf.lang().to_lowercase();
                let hay = deunicode::deunicode(&format!(
                    "{} {} {} {}",
                    e.conf.name,
                    e.conf.description("en"),
                    e.conf.description(crate::i18n::lang().code()),
                    lang
                ))
                .to_lowercase();
                // Una palabra que es un código de idioma del catálogo
                // filtra por idioma ("es" no debe traer "ces1613eb").
                words.iter().all(|w| {
                    if langs.contains(w.as_str()) {
                        is_lang(&lang, w)
                    } else {
                        hay.contains(w.as_str())
                    }
                })
            })
            .map(|(i, _)| i)
            .collect();
        self.selected = self.selected.min(self.shown.len().saturating_sub(1));
    }

    /// `I`: solo lo instalado, de cualquier tipo e idioma; después se puede
    /// acotar con los demás filtros. Otra vez, vuelve a como estaba.
    fn toggle_installed(&mut self) {
        self.only_installed = !self.only_installed;
        if self.only_installed {
            self.before_installed = Some((self.kind, std::mem::take(&mut self.lang)));
            self.kind = KindFilter::All;
        } else if let Some((kind, lang)) = self.before_installed.take() {
            self.kind = kind;
            self.lang = lang;
        }
        self.selected = 0;
        self.apply();
    }

    fn typing_key(&mut self, typing: Typing, code: KeyCode) {
        let text = match typing {
            Typing::Text => &mut self.filter,
            Typing::Lang => &mut self.lang,
        };
        match code {
            KeyCode::Esc if typing == Typing::Lang => {
                self.lang = std::mem::take(&mut self.lang_before);
                self.typing = None;
            }
            KeyCode::Esc | KeyCode::Enter => self.typing = None,
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => {
                text.push(c);
                self.selected = 0;
            }
            _ => return,
        }
        self.apply();
    }

    pub fn entry(&self, row: usize) -> Option<&Entry> {
        self.shown.get(row).and_then(|&i| self.all.get(i))
    }

    pub fn total(&self) -> usize {
        self.all.len()
    }

    fn start_update(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.busy = Some(t("pkg.updating"));
        self.rx = Some(rx);
        thread::spawn(move || {
            let mut ok = 0;
            let mut last_err = None;
            for r in repo::REPOS {
                match repo::update(r) {
                    Ok(n) => ok += n,
                    Err(e) => last_err = Some(e.to_string()),
                }
            }
            let res = if ok > 0 { Ok(ok) } else { Err(last_err.unwrap_or_default()) };
            let _ = tx.send(Job::Updated(res));
        });
    }

    fn start_install(&mut self, entry: Entry) {
        let (tx, rx) = mpsc::channel();
        let name = entry.conf.name.clone();
        self.busy = Some(tf("install.start", &[("module", &name), ("repo", &entry.repo.name)]));
        self.rx = Some(rx);
        thread::spawn(move || {
            let res = repo::install(&entry, |_, _| {}).map_err(|e| e.to_string());
            let _ = tx.send(Job::Installed(name, res));
        });
    }

    /// Revisa si terminó una descarga.
    pub fn poll(&mut self) -> Outcome {
        let Some(rx) = &self.rx else { return Outcome::None };
        let Ok(job) = rx.try_recv() else { return Outcome::None };
        self.rx = None;
        self.busy = None;
        match job {
            Job::Updated(Ok(n)) => {
                self.reload();
                Outcome::Message(tf("update.modules", &[("n", &n)]), false)
            }
            Job::Updated(Err(e)) => Outcome::Message(format!("{}: {e}", t("update.failed")), true),
            Job::Installed(name, Ok(())) => {
                self.refresh_installed();
                self.apply();
                Outcome::Changed(Some(name.clone()), tf("pkg.installed", &[("module", &name)]))
            }
            Job::Installed(name, Err(e)) => Outcome::Message(format!("{name}: {e}"), true),
        }
    }

    pub fn key(&mut self, key: KeyEvent, page: usize) -> Outcome {
        if let Some(typing) = self.typing {
            self.typing_key(typing, key.code);
            return Outcome::None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let n = self.shown.len();
        let was_g = std::mem::take(&mut self.pending_g);
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Outcome::Close,
            KeyCode::Char('j') | KeyCode::Down => self.selected = (self.selected + 1).min(n.saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Char('d') if ctrl => self.selected = (self.selected + page / 2).min(n.saturating_sub(1)),
            KeyCode::Char('u') if ctrl => self.selected = self.selected.saturating_sub(page / 2),
            KeyCode::Char('f') if ctrl => self.selected = (self.selected + page).min(n.saturating_sub(1)),
            KeyCode::Char('b') if ctrl => self.selected = self.selected.saturating_sub(page),
            KeyCode::Char('g') if was_g => self.selected = 0,
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('G') => self.selected = n.saturating_sub(1),
            KeyCode::Char('/') => {
                self.typing = Some(Typing::Text);
                self.filter.clear();
                self.apply();
            }
            KeyCode::Char('l') => {
                self.typing = Some(Typing::Lang);
                self.lang_before = std::mem::take(&mut self.lang);
                self.apply();
            }
            KeyCode::Char('I') => self.toggle_installed(),
            KeyCode::Char('s') => {
                self.only_strongs = !self.only_strongs;
                self.apply();
            }
            KeyCode::Char('t') => {
                self.kind = match self.kind {
                    KindFilter::Bibles => KindFilter::Dictionaries,
                    KindFilter::Dictionaries => KindFilter::All,
                    KindFilter::All => KindFilter::Bibles,
                };
                self.selected = 0;
                self.apply();
            }
            KeyCode::Char('u') if self.busy.is_none() => self.start_update(),
            KeyCode::Enter | KeyCode::Char('i') if self.busy.is_none() => {
                if let Some(e) = self.entry(self.selected).cloned() {
                    if self.installed.contains(&e.conf.name.to_lowercase()) {
                        return Outcome::Message(tf("pkg.already", &[("module", &e.conf.name)]), false);
                    }
                    self.start_install(e);
                }
            }
            KeyCode::Char('x') | KeyCode::Char('D') if self.busy.is_none() => {
                if let Some(e) = self.entry(self.selected) {
                    let name = e.conf.name.clone();
                    let Some(conf) = repo::find_installed(&name) else {
                        return Outcome::Message(tf("error.not_installed", &[("module", &name)]), true);
                    };
                    if let Err(err) = repo::remove(&conf) {
                        return Outcome::Message(err.to_string(), true);
                    }
                    self.refresh_installed();
                    self.apply();
                    return Outcome::Changed(None, tf("remove.done", &[("module", &name)]));
                }
            }
            _ => {}
        }
        Outcome::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sword::conf::Conf;

    fn packages() -> Packages {
        let entry = |name: &str, driver: &str, lang: &str| Entry {
            repo: &repo::LOCAL,
            conf: Conf::parse(&format!("[{name}]\nModDrv={driver}\nLang={lang}\nDescription=x\n")).unwrap(),
        };
        let mut p = Packages::empty("es");
        p.all = vec![
            entry("SpaRV", "zText", "es"),
            entry("SpaMX", "zText", "es-MX"),
            entry("KJV", "zText", "en"),
            entry("Cesky", "zText", "ces"),
            entry("StrongsGreek", "zLD", "en"),
        ];
        p.installed = ["kjv", "strongsgreek"].map(String::from).into();
        p.apply();
        p
    }

    fn names(p: &Packages) -> Vec<&str> {
        (0..p.shown.len()).filter_map(|i| p.entry(i)).map(|e| e.conf.name.as_str()).collect()
    }

    fn press(p: &mut Packages, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\x1b' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            p.key(KeyEvent::new(code, KeyModifiers::NONE), 10);
        }
    }

    #[test]
    fn language_stays_while_searching_by_name() {
        let mut p = packages();
        assert_eq!(names(&p), ["SpaRV", "SpaMX"]);
        press(&mut p, "/mx\n");
        assert_eq!(names(&p), ["SpaMX"]);
        press(&mut p, "len\n");
        assert!(names(&p).is_empty());
        press(&mut p, "/\n");
        assert_eq!(names(&p), ["KJV"]);
        // Cancelar deja el idioma que había; vacío, todos.
        press(&mut p, "lce\x1b");
        assert_eq!(names(&p), ["KJV"]);
        press(&mut p, "l\n");
        assert_eq!(names(&p), ["SpaRV", "SpaMX", "KJV", "Cesky"]);
    }

    #[test]
    fn installed_ignores_kind_and_language_then_comes_back() {
        let mut p = packages();
        press(&mut p, "I");
        assert_eq!(names(&p), ["KJV", "StrongsGreek"]);
        press(&mut p, "t");
        assert_eq!(names(&p), ["KJV"]);
        press(&mut p, "I");
        assert_eq!(names(&p), ["SpaRV", "SpaMX"]);
    }
}
