//! Buscador de texto en toda la Biblia (`:find TEXTO`): lista cada
//! versículo que contiene el texto, con las coincidencias marcadas.
//!
//! Como la búsqueda rápida (`/`), ignora mayúsculas y tildes.

use crate::sword::bible::{Bible, Pos};
use crate::sword::markup;

/// Máximo de resultados; por encima se corta y se avisa.
pub const LIMIT: usize = 2000;

pub struct Hit {
    pub pos: Pos,
    /// Referencia legible, p. ej. `Juan 3:16`.
    pub label: String,
    /// Texto plano del versículo.
    pub plain: String,
    /// Coincidencias como rangos de caracteres `[inicio, fin)` de `plain`.
    pub marks: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Finder {
    pub query: String,
    /// Escribiendo la consulta (en vez de moverse por los resultados).
    pub typing: bool,
    pub hits: Vec<Hit>,
    pub searched: bool,
    pub truncated: bool,
    pub selected: usize,
    pub scroll: usize,
}

impl Finder {
    pub fn new(typing: bool) -> Finder {
        Finder { typing, ..Finder::default() }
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

/// Rangos de caracteres de `plain` donde aparece `query` (sin distinguir
/// tildes ni mayúsculas; las espacios de la consulta son literales).
pub fn find_marks(plain: &str, query: &str) -> Vec<(usize, usize)> {
    let words = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let q: Vec<char> = fold(&words).into_iter().map(|(c, _)| c).collect();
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

/// Busca `query` en todos los libros de `bible`, en orden. Devuelve los
/// resultados y si se cortó por `LIMIT`.
pub fn search(bible: &Bible, query: &str) -> (Vec<Hit>, bool) {
    let mut hits = Vec::new();
    for (book, def) in bible.sys.books.iter().enumerate() {
        for chapter in 1..=def.chapters() {
            let Ok(verses) = bible.chapter(book, chapter) else { continue };
            for v in verses {
                if v.num == 0 {
                    continue;
                }
                let plain = markup::to_plain(&v.spans, false);
                let marks = find_marks(&plain, query);
                if marks.is_empty() {
                    continue;
                }
                if hits.len() >= LIMIT {
                    return (hits, true);
                }
                let pos = Pos { book, chapter, verse: v.num };
                let label = format!("{} {}:{}", crate::sword::books::display_name(def), chapter, v.num);
                hits.push(Hit { pos, label, plain, marks });
            }
        }
    }
    (hits, false)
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
    fn empty_query_has_no_marks() {
        assert!(find_marks("algo", "   ").is_empty());
    }
}
