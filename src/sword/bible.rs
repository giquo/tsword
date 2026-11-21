//! Una Biblia instalada lista para leer: su `.conf`, su versificación y
//! su texto.

use std::path::Path;

use super::conf::Conf;
use super::markup::{self, Span};
use super::text::{Error, TextModule};
use super::versification::{self, BookDef, SystemDef};

pub struct Bible {
    pub conf: Conf,
    pub sys: &'static SystemDef,
    text: TextModule,
}

pub struct Verse {
    pub num: u16,
    pub spans: Vec<Span>,
}

/// Una posición: índice del libro en la versificación, capítulo y
/// versículo (desde 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pos {
    pub book: usize,
    pub chapter: u16,
    pub verse: u16,
}

impl Bible {
    pub fn open(library: &Path, conf: Conf) -> Result<Bible, Error> {
        let sys = versification::system(conf.versification()).ok_or_else(|| {
            Error::Unsupported(format!("Versification={}", conf.versification()))
        })?;
        let text = TextModule::open(library, &conf)?;
        Ok(Bible { conf, sys, text })
    }

    pub fn name(&self) -> &str {
        &self.conf.name
    }

    pub fn book(&self, pos: Pos) -> &'static BookDef {
        &self.sys.books[pos.book]
    }

    /// Texto crudo de un versículo (`None` si el módulo no lo trae).
    pub fn raw(&self, pos: Pos) -> Result<Option<String>, Error> {
        let book = self.book(pos);
        let Some((testament, index)) = self.sys.index(book.osis, pos.chapter, pos.verse) else {
            return Ok(None);
        };
        self.text.entry(testament, index)
    }

    pub fn verse(&self, pos: Pos) -> Result<Option<Vec<Span>>, Error> {
        Ok(self.raw(pos)?.map(|r| markup::render(&r, self.conf.markup())))
    }

    /// Todos los versículos del capítulo de `pos` que el módulo trae. La
    /// introducción del capítulo (versículo 0), si hay, va como versículo 0.
    pub fn chapter(&self, book: usize, chapter: u16) -> Result<Vec<Verse>, Error> {
        let def = &self.sys.books[book];
        let mut out = Vec::new();
        for v in 0..=def.verse_count(chapter).unwrap_or(0) {
            let pos = Pos { book, chapter, verse: v };
            if let Some(spans) = self.verse(pos)?
                && !spans.is_empty() {
                    out.push(Verse { num: v, spans });
                }
        }
        Ok(out)
    }

    /// La misma referencia en esta Biblia (por nombre OSIS del libro), o
    /// lo más cercano si el capítulo o versículo no existen.
    pub fn convert(&self, from: &SystemDef, pos: Pos) -> Pos {
        let osis = from.books[pos.book].osis;
        let Some(book) = self.sys.books.iter().position(|b| b.osis == osis) else {
            return Pos { book: 0, chapter: 1, verse: 1 };
        };
        self.clamp(Pos { book, ..pos })
    }

    pub fn clamp(&self, pos: Pos) -> Pos {
        let book = pos.book.min(self.sys.books.len() - 1);
        let def = &self.sys.books[book];
        let chapter = pos.chapter.clamp(1, def.chapters());
        let verse = pos.verse.clamp(1, def.verse_count(chapter).unwrap_or(1));
        Pos { book, chapter, verse }
    }

    /// Capítulo siguiente (`delta` > 0) o anterior, pasando de libro.
    pub fn step_chapter(&self, pos: Pos, delta: i32) -> Pos {
        let mut book = pos.book as i32;
        let mut chapter = pos.chapter as i32 + delta;
        let n = self.sys.books.len() as i32;
        loop {
            if chapter < 1 {
                if book == 0 {
                    return Pos { book: 0, chapter: 1, verse: 1 };
                }
                book -= 1;
                chapter += self.sys.books[book as usize].chapters() as i32;
            } else if chapter > self.sys.books[book as usize].chapters() as i32 {
                if book == n - 1 {
                    let last = &self.sys.books[book as usize];
                    return Pos { book: book as usize, chapter: last.chapters(), verse: 1 };
                }
                chapter -= self.sys.books[book as usize].chapters() as i32;
                book += 1;
            } else {
                return Pos { book: book as usize, chapter: chapter as u16, verse: 1 };
            }
        }
    }

    pub fn step_book(&self, pos: Pos, delta: i32) -> Pos {
        let n = self.sys.books.len() as i32;
        let book = (pos.book as i32 + delta).clamp(0, n - 1) as usize;
        Pos { book, chapter: 1, verse: 1 }
    }

    /// Siguiente posición (versículo a versículo) de toda la Biblia, dando
    /// la vuelta al final; para búsquedas.
    pub fn next_verse(&self, pos: Pos, forward: bool) -> Pos {
        let def = &self.sys.books[pos.book];
        if forward {
            if pos.verse < def.verse_count(pos.chapter).unwrap_or(0) {
                return Pos { verse: pos.verse + 1, ..pos };
            }
            if pos.chapter < def.chapters() {
                return Pos { chapter: pos.chapter + 1, verse: 1, ..pos };
            }
            Pos { book: (pos.book + 1) % self.sys.books.len(), chapter: 1, verse: 1 }
        } else {
            if pos.verse > 1 {
                return Pos { verse: pos.verse - 1, ..pos };
            }
            let (book, chapter) = if pos.chapter > 1 {
                (pos.book, pos.chapter - 1)
            } else {
                let b = if pos.book == 0 { self.sys.books.len() - 1 } else { pos.book - 1 };
                (b, self.sys.books[b].chapters())
            };
            let verse = self.sys.books[book].verse_count(chapter).unwrap_or(1);
            Pos { book, chapter, verse }
        }
    }
}
