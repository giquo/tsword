//! Buscador de texto en toda la Biblia (`/`): lista, mientras se escribe,
//! cada versículo que contiene el texto. Ignora mayúsculas y tildes.
//!
//! Descomprimir y limpiar el marcado de toda una Biblia tarda, así que se
//! hace una sola vez por versión ([`Index::build`]); buscar en el índice ya
//! es inmediato.

use std::collections::HashMap;
use std::sync::Arc;

use crate::paths;
use crate::sword::bible::{Bible, Pos};
use crate::sword::books;
use crate::sword::conf::Conf;
use crate::sword::markup;

struct Entry {
    pos: Pos,
    /// Texto plano del versículo.
    plain: String,
    /// El mismo texto en minúsculas y sin tildes, para comparar.
    folded: String,
    /// Palabras con número Strong.
    tags: Vec<Tag>,
}

struct Tag {
    number: Box<str>,
    /// Las palabras que traducen ese número: rango de caracteres de `plain`.
    start: u32,
    end: u32,
}

/// Lo que se sabe de un número Strong en una versión.
pub struct Stats {
    /// Veces que aparece y en cuántos versículos.
    pub times: usize,
    pub verses: usize,
    /// Con qué palabras se tradujo y cuántas veces, de más a menos.
    pub words: Vec<(String, usize)>,
    /// Libros donde más sale, de más a menos.
    pub books: Vec<(String, usize)>,
}

impl Stats {
    /// Las `n` primeras palabras: `amor 90 · caridad 26`.
    pub fn words_line(&self, n: usize) -> String {
        line(&self.words, n)
    }

    pub fn books_line(&self, n: usize) -> String {
        line(&self.books, n)
    }
}

fn line(items: &[(String, usize)], n: usize) -> String {
    items.iter().take(n).map(|(w, c)| format!("{w} {c}")).collect::<Vec<_>>().join(" · ")
}

/// Artículos, preposiciones y conjunciones que se quitan del principio al
/// contar traducciones, para que `la caridad` y `de caridad` sumen juntas.
const LEADING: &[&str] = &[
    "a", "á", "al", "con", "de", "del", "el", "en", "la", "las", "lo", "los", "para", "por", "un", "una", "y", "é",
    "and", "of", "the", "to", "an", "in", "for", "with",
];

/// Las palabras de una traducción en minúsculas, sin puntuación ni las
/// iniciales de [`LEADING`] (salvo que no quede otra).
fn headword(text: &str) -> String {
    let clean = text.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let mut words: Vec<&str> = clean.split_whitespace().collect();
    while words.len() > 1 && LEADING.contains(&words[0]) {
        words.remove(0);
    }
    words.join(" ")
}

/// El número Strong de una consulta como `G26` o `h0430`.
pub fn strong_query(query: &str) -> Option<String> {
    let q = query.trim();
    let digits = q.strip_prefix(['G', 'g', 'H', 'h'])?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    markup::normalize_strong(q, 'H')
}

/// El texto de una versión, listo para buscar en él.
pub struct Index {
    entries: Vec<Entry>,
    books: &'static [crate::sword::versification::BookDef],
}

/// Un resultado, listo para dibujar.
pub struct Hit {
    pub pos: Pos,
    /// Referencia legible, p. ej. `Juan 3:16`.
    pub label: String,
    pub plain: String,
    /// Coincidencias como rangos de caracteres `[inicio, fin)` de `plain`.
    pub marks: Vec<(usize, usize)>,
}

impl Index {
    pub fn build(conf: Conf) -> Option<Index> {
        let bible = Bible::open(&paths::data_dir(), conf).ok()?;
        let mut entries = Vec::new();
        for (book, def) in bible.sys.books.iter().enumerate() {
            for chapter in 1..=def.chapters() {
                let Ok(verses) = bible.chapter(book, chapter) else { continue };
                for v in verses.into_iter().filter(|v| v.num > 0) {
                    let pos = Pos { book, chapter, verse: v.num };
                    entries.push(Entry::from_spans(pos, &v.spans));
                }
            }
        }
        Some(Index { entries, books: bible.sys.books })
    }

    /// Los versículos que contienen `query`, en orden.
    pub fn search(&self, query: &str) -> Vec<u32> {
        if let Some(number) = strong_query(query) {
            let has = |e: &Entry| e.tags.iter().any(|t| *t.number == *number);
            return (0..self.entries.len() as u32).filter(|&i| has(&self.entries[i as usize])).collect();
        }
        let q = fold_query(query);
        if q.is_empty() {
            return Vec::new();
        }
        (0..self.entries.len() as u32).filter(|&i| self.entries[i as usize].folded.contains(&q)).collect()
    }

    pub fn hit(&self, i: u32, query: &str) -> Hit {
        let e = &self.entries[i as usize];
        Hit {
            pos: e.pos,
            label: self.label(i),
            plain: e.plain.clone(),
            marks: self.marks(i, query),
        }
    }

    /// Lo que hay que resaltar del versículo `i`: las palabras del número
    /// Strong buscado o las apariciones del texto.
    pub fn marks(&self, i: u32, query: &str) -> Vec<(usize, usize)> {
        let e = &self.entries[i as usize];
        match strong_query(query) {
            Some(number) => {
                e.tags.iter().filter(|t| *t.number == *number).map(|t| (t.start as usize, t.end as usize)).collect()
            }
            None => find_marks(&e.plain, query),
        }
    }

    /// Si esta versión trae números Strong.
    pub fn tagged(&self) -> bool {
        self.entries.iter().any(|e| !e.tags.is_empty())
    }

    pub fn stats(&self, number: &str) -> Stats {
        let (mut times, mut verses) = (0, 0);
        let mut words: HashMap<String, usize> = HashMap::new();
        let mut per_book: Vec<usize> = Vec::new();
        for e in &self.entries {
            let mut here = 0;
            for t in e.tags.iter().filter(|t| *t.number == *number) {
                here += 1;
                let text: String = e.plain.chars().skip(t.start as usize).take((t.end - t.start) as usize).collect();
                let word = headword(&text);
                if !word.is_empty() {
                    *words.entry(word).or_default() += 1;
                }
            }
            if here > 0 {
                times += here;
                verses += 1;
                per_book.resize(per_book.len().max(e.pos.book + 1), 0);
                per_book[e.pos.book] += here;
            }
        }
        let mut words: Vec<(String, usize)> = words.into_iter().collect();
        words.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut order: Vec<(usize, usize)> = per_book.into_iter().enumerate().filter(|b| b.1 > 0).collect();
        order.sort_by_key(|&(book, n)| (std::cmp::Reverse(n), book));
        let books = order.into_iter().map(|(b, n)| (books::display_name(&self.books[b]), n)).collect();
        Stats { times, verses, words, books }
    }

    /// Los versículos del capítulo del resultado `i`: rango de índices.
    pub fn chapter_of(&self, i: u32) -> std::ops::Range<u32> {
        let at = self.entries[i as usize].pos;
        let same = |e: &Entry| (e.pos.book, e.pos.chapter) == (at.book, at.chapter);
        let start = self.entries[..i as usize].iter().rposition(|e| !same(e)).map_or(0, |p| p + 1);
        let len = self.entries[i as usize..].iter().take_while(|e| same(e)).count();
        start as u32..i + len as u32
    }

    /// Número y texto del versículo `i`.
    pub fn verse(&self, i: u32) -> (u16, &str) {
        let e = &self.entries[i as usize];
        (e.pos.verse, &e.plain)
    }

    pub fn label(&self, i: u32) -> String {
        let pos = self.entries[i as usize].pos;
        format!("{} {}:{}", books::display_name(&self.books[pos.book]), pos.chapter, pos.verse)
    }
}

impl Entry {
    fn new(pos: Pos, plain: String) -> Entry {
        let folded = fold(&plain).into_iter().map(|(c, _)| c).collect();
        Entry { pos, plain, folded, tags: Vec::new() }
    }

    fn from_spans(pos: Pos, spans: &[markup::Span]) -> Entry {
        let mut entry = Entry::new(pos, markup::to_plain(spans, false));
        // `plain` va sin los espacios del principio.
        let full: String = spans.iter().map(|s| s.text.as_str()).collect();
        let lead = full.chars().count() - full.trim_start().chars().count();
        let len = entry.plain.chars().count();
        let mut at = 0;
        for span in spans {
            let n = span.text.chars().count();
            let start = at.max(lead) - lead;
            let end = ((at + n).max(lead) - lead).min(len);
            at += n;
            for number in &span.strongs {
                entry.tags.push(Tag { number: number.as_str().into(), start: start as u32, end: end.max(start) as u32 });
            }
        }
        entry
    }
}

#[derive(Default)]
pub struct Finder {
    pub query: String,
    /// Las Biblias instaladas y en cuál se busca.
    pub versions: Vec<String>,
    pub version: usize,
    /// `None` mientras se indexa la versión elegida.
    pub index: Option<Arc<Index>>,
    pub hits: Vec<u32>,
    /// Recuento, si se busca un número Strong.
    pub stats: Option<Stats>,
    pub selected: usize,
    pub scroll: usize,
    /// Modo normal (`j`/`k` mueven) en vez de escribir la consulta.
    pub normal: bool,
}

impl Finder {
    pub fn new(query: String, versions: Vec<String>, version: usize) -> Finder {
        Finder { query, versions, version, ..Finder::default() }
    }

    pub fn version_name(&self) -> &str {
        self.versions.get(self.version).map_or("", String::as_str)
    }

    /// Vuelve a buscar; se llama al cambiar la consulta o el índice.
    pub fn refresh(&mut self) {
        self.hits = self.index.as_ref().map(|i| i.search(&self.query)).unwrap_or_default();
        self.stats = strong_query(&self.query)
            .zip(self.index.as_ref())
            .filter(|_| !self.hits.is_empty())
            .map(|(number, index)| index.stats(&number));
        self.selected = 0;
        self.scroll = 0;
    }

    pub fn step_version(&mut self, delta: isize) {
        let n = self.versions.len() as isize;
        if n > 0 {
            self.version = (self.version as isize + delta).rem_euclid(n) as usize;
        }
    }

    /// Mueve la selección `delta` resultados, sin salirse de la lista.
    pub fn step(&mut self, delta: isize) {
        self.selected = self.selected.saturating_add_signed(delta).min(self.hits.len().saturating_sub(1));
    }

    pub fn current(&self) -> Option<Hit> {
        let i = *self.hits.get(self.selected)?;
        Some(self.index.as_ref()?.hit(i, &self.query))
    }
}

/// Minúsculas sin tildes, carácter a carácter. Cada carácter normalizado
/// guarda la posición del carácter original del que sale.
fn fold(s: &str) -> Vec<(char, usize)> {
    let mut out = Vec::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_whitespace() {
            out.push((' ', i));
            continue;
        }
        for n in deunicode::deunicode_char(c).unwrap_or("").chars() {
            for l in n.to_lowercase() {
                out.push((l, i));
            }
        }
    }
    out
}

/// La consulta como se compara: sin tildes, en minúsculas y con los
/// espacios repetidos reducidos a uno.
fn fold_query(query: &str) -> String {
    let words = query.split_whitespace().collect::<Vec<_>>().join(" ");
    fold(&words).into_iter().map(|(c, _)| c).collect()
}

/// Rangos de caracteres de `plain` donde aparece `query` (sin distinguir
/// tildes ni mayúsculas).
pub fn find_marks(plain: &str, query: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = fold_query(query).chars().collect();
    if q.is_empty() {
        return Vec::new();
    }
    let n = fold(plain);
    let mut out = Vec::new();
    let mut i = 0;
    while i + q.len() <= n.len() {
        let hit = n[i..i + q.len()].iter().map(|&(c, _)| c).eq(q.iter().copied());
        if hit {
            out.push((n[i].1, n[i + q.len() - 1].1 + 1));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_ignore_accents_and_case() {
        let src = "Y el Verbo era con Dios; ÉL era Dios.";
        let m = find_marks(src, "el");
        let chars: Vec<char> = src.chars().collect();
        let got: Vec<String> = m.iter().map(|&(a, b)| chars[a..b].iter().collect()).collect();
        assert_eq!(got, vec!["el", "ÉL"]);
    }

    #[test]
    fn phrase_matches_across_spaces() {
        let text = "Porque de tal manera amó Dios al mundo";
        let m = find_marks(text, "amó  Dios");
        assert_eq!(m.len(), 1);
        let chars: Vec<char> = text.chars().collect();
        let s: String = chars[m[0].0..m[0].1].iter().collect();
        assert_eq!(s, "amó Dios");
    }

    #[test]
    fn index_search_ignores_accents_and_empty_query() {
        let pos = |verse| Pos { book: 0, chapter: 1, verse };
        let index = Index {
            entries: vec![
                Entry::new(pos(1), "Dios amó al mundo".into()),
                Entry::new(pos(2), "Otra cosa".into()),
            ],
            books: &[],
        };
        assert_eq!(index.search("AMO  al"), vec![0]);
        assert_eq!(index.search("o"), vec![0, 1]);
        assert!(index.search("  ").is_empty());
        assert_eq!(index.chapter_of(1), 0..2);
    }

    #[test]
    fn strong_numbers_are_searched_and_counted() {
        let span = |text: &str, n: &str| markup::Span {
            text: text.into(),
            style: markup::Style::Normal,
            strongs: (!n.is_empty()).then(|| n.to_string()).into_iter().collect(),
        };
        let pos = Pos { book: 0, chapter: 1, verse: 1 };
        let entry = Entry::from_spans(pos, &[span(" ", ""), span("la caridad,", "G26"), span(" y caridad", "G26")]);
        let index = Index { entries: vec![entry], books: crate::sword::versification::system("KJV").unwrap().books };
        assert!(index.tagged());
        assert_eq!(index.search("g0026"), vec![0]);
        assert!(index.search("G2").is_empty());
        assert_eq!(index.marks(0, "G26"), vec![(0, 11), (11, 21)]);
        let stats = index.stats("G26");
        assert_eq!((stats.times, stats.verses), (2, 1));
        assert_eq!(stats.words_line(5), "caridad 2");
        assert_eq!(strong_query("26"), None);
        assert_eq!(strong_query("Gad"), None);
    }

    #[test]
    fn empty_query_has_no_marks() {
        assert!(find_marks("algo", "   ").is_empty());
    }
}
