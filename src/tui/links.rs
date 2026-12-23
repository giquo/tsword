//! Referencias a otros números Strong dentro de una entrada del diccionario,
//! y el corte en renglones que dice dónde queda cada una en pantalla.

use std::ops::Range;

use unicode_width::UnicodeWidthChar;

use crate::sword::markup::normalize_strong;

/// Una referencia en pantalla: renglón de la entrada ya cortada y columnas.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub row: usize,
    pub x: Range<u16>,
    pub number: String,
}

/// Las referencias de una línea, con sus bytes: `G191`, `H05774` y el
/// `see GREEK for 191` de los diccionarios de CrossWire.
pub fn refs(line: &str) -> Vec<(Range<usize>, String)> {
    let mut found = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
        if c.is_alphanumeric() {
            start.get_or_insert(i);
            continue;
        }
        let Some(from) = start.take() else { continue };
        let word = &line[from..i];
        let before = &line[..from];
        let prefix = if before.ends_with("see GREEK for ") {
            Some('G')
        } else if before.ends_with("see HEBREW for ") {
            Some('H')
        } else {
            None
        };
        let digits = match prefix {
            Some(_) => word,
            None => word.strip_prefix(['G', 'H']).unwrap_or(""),
        };
        if digits.is_empty() || digits.len() > 5 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Some(number) = normalize_strong(word, prefix.unwrap_or('G')) {
            found.push((from..i, number));
        }
    }
    found
}

/// Corta `line` en renglones de `width` columnas, por los espacios. Devuelve
/// los bytes de cada uno; una palabra más ancha que el renglón se parte.
pub fn wrap(line: &str, width: usize) -> Vec<Range<usize>> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let (mut start, mut used) = (0, 0);
    // El último espacio del renglón: (donde acaba, donde sigue).
    let mut space: Option<(usize, usize)> = None;
    for (i, c) in line.char_indices() {
        let w = c.width().unwrap_or(0);
        if used + w > width {
            let (end, next) = match space.take() {
                Some(s) => s,
                None => (i, i),
            };
            rows.push(start..end);
            start = next;
            used = line[start..i].chars().map(|c| c.width().unwrap_or(0)).sum();
        }
        if c == ' ' {
            if i == start && !rows.is_empty() {
                start = i + 1;
                continue;
            }
            space = Some((i, i + 1));
        }
        used += w;
    }
    rows.push(start..line.len());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(line: &str) -> Vec<String> {
        refs(line).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn finds_the_references() {
        assert_eq!(numbers("From G191; hearing"), ["G191"]);
        assert_eq!(numbers("de G191; oír (H05774a no, H05774)"), ["G191", "H5774"]);
        assert_eq!(numbers("see GREEK for 191"), ["G191"]);
        assert_eq!(numbers("see HEBREW for 05774"), ["H5774"]);
        assert!(numbers("TDNT entry: 04:41,3 - from 191; G1234567 AG12").is_empty());
    }

    #[test]
    fn wraps_at_spaces() {
        let line = "uno dos tres cuatro";
        let rows: Vec<&str> = wrap(line, 8).into_iter().map(|r| &line[r]).collect();
        assert_eq!(rows, ["uno dos", "tres", "cuatro"]);
        let rows: Vec<&str> = wrap("abcdefgh", 3).into_iter().map(|r| &"abcdefgh"[r]).collect();
        assert_eq!(rows, ["abc", "def", "gh"]);
        assert_eq!(wrap("", 5).len(), 1);
    }
}
