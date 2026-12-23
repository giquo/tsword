//! Nombres de libros en los idiomas de la interfaz y lectura de referencias
//! ("Juan 3:16-18", "1 Jn 1.9", "Gen 1", "John.3.16").

mod names;

use super::versification::{BookDef, SystemDef};
use crate::i18n::{self, Lang};

/// (OSIS, nombre en español, abreviaturas adicionales)
const SPANISH: &[(&str, &str, &[&str])] = &[
    ("Gen", "Génesis", &["Gn", "Gén"]),
    ("Exod", "Éxodo", &["Ex", "Éx"]),
    ("Lev", "Levítico", &["Lv"]),
    ("Num", "Números", &["Nm", "Núm"]),
    ("Deut", "Deuteronomio", &["Dt"]),
    ("Josh", "Josué", &["Jos"]),
    ("Judg", "Jueces", &["Jue", "Jc"]),
    ("Ruth", "Rut", &["Rt"]),
    ("1Sam", "1 Samuel", &["1S", "1Sm"]),
    ("2Sam", "2 Samuel", &["2S", "2Sm"]),
    ("1Kgs", "1 Reyes", &["1R", "1Re"]),
    ("2Kgs", "2 Reyes", &["2R", "2Re"]),
    ("1Chr", "1 Crónicas", &["1Cr", "1Cro"]),
    ("2Chr", "2 Crónicas", &["2Cr", "2Cro"]),
    ("Ezra", "Esdras", &["Esd"]),
    ("Neh", "Nehemías", &["Ne"]),
    ("Esth", "Ester", &["Est"]),
    ("Job", "Job", &["Jb"]),
    ("Ps", "Salmos", &["Sal", "Salmo", "Sl"]),
    ("Prov", "Proverbios", &["Pr", "Pro"]),
    ("Eccl", "Eclesiastés", &["Ec", "Ecl", "Qo"]),
    ("Song", "Cantares", &["Cnt", "Cant", "Cantar de los Cantares"]),
    ("Isa", "Isaías", &["Is"]),
    ("Jer", "Jeremías", &["Jr"]),
    ("Lam", "Lamentaciones", &["Lm"]),
    ("Ezek", "Ezequiel", &["Ez"]),
    ("Dan", "Daniel", &["Dn"]),
    ("Hos", "Oseas", &["Os"]),
    ("Joel", "Joel", &["Jl"]),
    ("Amos", "Amós", &["Am"]),
    ("Obad", "Abdías", &["Abd"]),
    ("Jonah", "Jonás", &["Jon"]),
    ("Mic", "Miqueas", &["Mi", "Miq"]),
    ("Nah", "Nahúm", &["Na"]),
    ("Hab", "Habacuc", &["Ha"]),
    ("Zeph", "Sofonías", &["Sof"]),
    ("Hag", "Hageo", &["Hag"]),
    ("Zech", "Zacarías", &["Zac"]),
    ("Mal", "Malaquías", &["Ml"]),
    ("Tob", "Tobías", &["Tb"]),
    ("Jdt", "Judit", &["Jdt"]),
    ("Wis", "Sabiduría", &["Sab", "Sb"]),
    ("Sir", "Eclesiástico", &["Sirácida", "Si", "Eclo"]),
    ("Bar", "Baruc", &["Ba"]),
    ("1Macc", "1 Macabeos", &["1M", "1Mac"]),
    ("2Macc", "2 Macabeos", &["2M", "2Mac"]),
    ("Matt", "Mateo", &["Mt"]),
    ("Mark", "Marcos", &["Mc", "Mr"]),
    ("Luke", "Lucas", &["Lc"]),
    ("John", "Juan", &["Jn"]),
    ("Acts", "Hechos", &["Hch", "Hech"]),
    ("Rom", "Romanos", &["Ro", "Rm"]),
    ("1Cor", "1 Corintios", &["1Co"]),
    ("2Cor", "2 Corintios", &["2Co"]),
    ("Gal", "Gálatas", &["Ga", "Gá"]),
    ("Eph", "Efesios", &["Ef"]),
    ("Phil", "Filipenses", &["Flp", "Fil"]),
    ("Col", "Colosenses", &["Col"]),
    ("1Thess", "1 Tesalonicenses", &["1Ts", "1Tes"]),
    ("2Thess", "2 Tesalonicenses", &["2Ts", "2Tes"]),
    ("1Tim", "1 Timoteo", &["1Ti", "1Tm"]),
    ("2Tim", "2 Timoteo", &["2Ti", "2Tm"]),
    ("Titus", "Tito", &["Tit", "Tt"]),
    ("Phlm", "Filemón", &["Flm"]),
    ("Heb", "Hebreos", &["Hb"]),
    ("Jas", "Santiago", &["Stg", "St"]),
    ("1Pet", "1 Pedro", &["1P", "1Pe"]),
    ("2Pet", "2 Pedro", &["2P", "2Pe"]),
    ("1John", "1 Juan", &["1Jn"]),
    ("2John", "2 Juan", &["2Jn"]),
    ("3John", "3 Juan", &["3Jn"]),
    ("Jude", "Judas", &["Jud", "Jds"]),
    ("Rev", "Apocalipsis", &["Ap", "Apoc", "Revelación"]),
];

/// Abreviaturas inglesas comunes que no coinciden con el OSIS.
const ENGLISH: &[(&str, &[&str])] = &[
    ("Ps", &["Psalm", "Psa"]),
    ("John", &["Jn", "Jhn"]),
    ("Matt", &["Mt"]),
    ("Mark", &["Mk", "Mrk"]),
    ("Luke", &["Lk"]),
    ("Song", &["Song of Songs", "Canticles"]),
    ("Rev", &["Revelation", "Apocalypse"]),
    ("Phil", &["Php"]),
    ("Phlm", &["Phm"]),
];

/// La tabla de nombres del idioma de la interfaz (el inglés es el de SWORD).
fn localized() -> &'static [(&'static str, &'static str, &'static [&'static str])] {
    match i18n::lang() {
        Lang::En => &[],
        Lang::Es => SPANISH,
        Lang::Pt => names::PORTUGUESE,
        Lang::Fr => names::FRENCH,
        Lang::It => names::ITALIAN,
        Lang::De => names::GERMAN,
    }
}

/// Nombre para mostrar en el idioma de la interfaz.
pub fn display_name(book: &BookDef) -> String {
    if let Some((_, name, _)) = localized().iter().find(|(o, _, _)| *o == book.osis) {
        return name.to_string();
    }
    // SWORD usa "I Samuel", "II Kings"...
    book.name
        .replacen("III ", "3 ", 1)
        .replacen("II ", "2 ", 1)
        .replacen("I ", "1 ", 1)
}

/// Como `norm`, pero con las tildes: en portugués `Jo` es Juan y `Jó`, Job.
fn exact(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

pub fn norm(s: &str) -> String {
    deunicode::deunicode(s)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

pub fn aliases(book: &BookDef) -> Vec<String> {
    let mut v = vec![norm(book.osis), norm(book.name), norm(&display_name(book))];
    v.push(norm(
        &book.name.replacen("III ", "3", 1).replacen("II ", "2", 1).replacen("I ", "1", 1),
    ));
    // El español y el inglés valen siempre; los demás, con su idioma.
    for table in [SPANISH, localized()] {
        if let Some((_, name, abbr)) = table.iter().find(|(o, _, _)| *o == book.osis) {
            v.push(norm(name));
            v.extend(abbr.iter().map(|a| norm(a)));
        }
    }
    if let Some((_, abbr)) = ENGLISH.iter().find(|(o, _)| *o == book.osis) {
        v.extend(abbr.iter().map(|a| norm(a)));
    }
    v
}

#[derive(Debug, PartialEq)]
pub enum BookError {
    Unknown,
    Ambiguous(Vec<&'static str>),
}

/// Busca un libro por nombre o abreviatura (sin importar tildes,
/// mayúsculas, espacios ni puntos): primero coincidencia exacta, luego un
/// prefijo que identifique un solo libro.
pub fn find_book(sys: &SystemDef, query: &str) -> Result<&'static BookDef, BookError> {
    let q = norm(query);
    if q.is_empty() {
        return Err(BookError::Unknown);
    }
    // Primero, tal cual en el idioma de la interfaz.
    let typed = exact(query);
    let named = sys.books.iter().find(|b| {
        localized()
            .iter()
            .any(|(o, name, abbr)| *o == b.osis && std::iter::once(name).chain(*abbr).any(|a| exact(a) == typed))
    });
    if let Some(b) = named {
        return Ok(b);
    }
    let all: Vec<(&'static BookDef, Vec<String>)> =
        sys.books.iter().map(|b| (b, aliases(b))).collect();
    if let Some((b, _)) = all.iter().find(|(_, a)| a.contains(&q)) {
        return Ok(b);
    }
    let hits: Vec<&'static BookDef> = all
        .iter()
        .filter(|(_, a)| a.iter().any(|a| a.starts_with(&q)))
        .map(|(b, _)| *b)
        .collect();
    match hits.len() {
        0 => Err(BookError::Unknown),
        1 => Ok(hits[0]),
        _ => Err(BookError::Ambiguous(hits.iter().map(|b| b.osis).collect())),
    }
}

/// Un pasaje: de `start` a `end` (capítulo, versículo), ambos incluidos.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Passage {
    pub book: &'static BookDef,
    pub start: (u16, u16),
    pub end: (u16, u16),
}

#[derive(Debug, PartialEq)]
pub enum RefError {
    Book(BookError),
    Syntax,
    OutOfRange,
}

/// Lee "Libro C", "Libro C:V", "Libro C:V-V", "Libro C:V-C:V" o
/// "Libro C-C" (también con `.` en lugar de `:`).
pub fn parse_ref(sys: &SystemDef, input: &str) -> Result<Passage, RefError> {
    let s = input.trim();
    // El libro termina donde empiezan los números del capítulo; un número
    // inicial ("1 Juan") es parte del nombre.
    let lead = s.chars().take_while(|c| c.is_ascii_digit()).count();
    let split = s[lead..]
        .char_indices()
        .find(|(i, c)| c.is_ascii_digit() && *i > 0)
        .map(|(i, _)| lead + i)
        .unwrap_or(s.len());
    let (book_part, nums) = s.split_at(split);
    let book_part = book_part.trim_end_matches(['.', ' ']);
    let book = find_book(sys, book_part).map_err(RefError::Book)?;

    let nums: String = nums.chars().filter(|c| !c.is_whitespace()).collect();
    let nums = nums.replace('.', ":").replace(['–', '—'], "-");
    let num = |x: &str| x.parse::<u16>().map_err(|_| RefError::Syntax);
    let last = |c: u16| book.verse_count(c).ok_or(RefError::OutOfRange);

    let (start, end) = if nums.is_empty() {
        ((1, 1), (book.chapters(), last(book.chapters())?))
    } else {
        let (a, b) = match nums.split_once('-') {
            Some((a, b)) => (a, Some(b)),
            None => (nums.as_str(), None),
        };
        let start_has_verse = a.contains(':');
        let start = match a.split_once(':') {
            Some((c, v)) => (num(c)?, num(v)?),
            None => (num(a)?, 1),
        };
        let end = match b {
            None if start_has_verse => start,
            None => (start.0, last(start.0)?),
            Some(b) => match b.split_once(':') {
                Some((c, v)) => (num(c)?, num(v)?),
                None if start_has_verse => (start.0, num(b)?),
                None => {
                    let c = num(b)?;
                    (c, last(c)?)
                }
            },
        };
        (start, end)
    };
    for (c, v) in [start, end] {
        if c == 0 || v == 0 || v > last(c)? {
            return Err(RefError::OutOfRange);
        }
    }
    if end < start {
        return Err(RefError::OutOfRange);
    }
    Ok(Passage { book, start, end })
}

impl Passage {
    /// Todos los (capítulo, versículo) del pasaje, en orden.
    pub fn verses(&self) -> Vec<(u16, u16)> {
        let mut out = Vec::new();
        for c in self.start.0..=self.end.0 {
            let first = if c == self.start.0 { self.start.1 } else { 1 };
            let last = if c == self.end.0 {
                self.end.1
            } else {
                self.book.verse_count(c).unwrap_or(0)
            };
            out.extend((first..=last).map(|v| (c, v)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sword::versification::system;

    fn p(s: &str) -> (&'static str, (u16, u16), (u16, u16)) {
        let r = parse_ref(system("KJV").unwrap(), s).unwrap();
        (r.book.osis, r.start, r.end)
    }

    #[test]
    fn every_language_names_the_same_books() {
        let osis = |t: &[(&str, &str, &[&str])]| t.iter().map(|b| b.0.to_string()).collect::<Vec<_>>();
        for table in [names::PORTUGUESE, names::FRENCH, names::ITALIAN, names::GERMAN] {
            assert_eq!(osis(table), osis(SPANISH));
        }
    }

    #[test]
    fn parses_references() {
        assert_eq!(p("Juan 3:16"), ("John", (3, 16), (3, 16)));
        assert_eq!(p("jn 3.16-18"), ("John", (3, 16), (3, 18)));
        assert_eq!(p("1 Juan 1:9"), ("1John", (1, 9), (1, 9)));
        assert_eq!(p("1Jn 1"), ("1John", (1, 1), (1, 10)));
        assert_eq!(p("Génesis 1:31-2:3"), ("Gen", (1, 31), (2, 3)));
        assert_eq!(p("genesis 1-2"), ("Gen", (1, 1), (2, 25)));
        assert_eq!(p("John.3.16"), ("John", (3, 16), (3, 16)));
        assert_eq!(p("Sal 23"), ("Ps", (23, 1), (23, 6)));
        assert_eq!(p("Apoc 22:21"), ("Rev", (22, 21), (22, 21)));
        assert_eq!(p("II Kings 2:11"), ("2Kgs", (2, 11), (2, 11)));
        assert_eq!(p("Filemón"), ("Phlm", (1, 1), (1, 25)));
    }

    #[test]
    fn rejects_bad_references() {
        let kjv = system("KJV").unwrap();
        assert_eq!(parse_ref(kjv, "Juan 3:99"), Err(RefError::OutOfRange));
        assert!(matches!(
            parse_ref(kjv, "Jo 1"),
            Err(RefError::Book(BookError::Ambiguous(_)))
        ));
        assert!(matches!(parse_ref(kjv, "Xyz 1"), Err(RefError::Book(BookError::Unknown))));
    }
}
