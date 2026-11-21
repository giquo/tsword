//! Sistemas de versificación de SWORD y cálculo de la posición de un
//! versículo en el índice de un módulo.
//!
//! Cada testamento de un módulo es un arreglo de entradas en orden:
//! `[0]` cabecera del módulo, `[1]` cabecera del testamento, y por cada
//! libro una cabecera de libro seguida, por cada capítulo, de una cabecera
//! de capítulo (versículo 0) y sus versículos.

#[derive(Debug, PartialEq)]
pub struct BookDef {
    pub name: &'static str,
    pub osis: &'static str,
    /// 1 = Antiguo Testamento, 2 = Nuevo Testamento.
    pub testament: u8,
    /// Versículos de cada capítulo.
    pub verses: &'static [u16],
}

pub struct SystemDef {
    pub name: &'static str,
    pub books: &'static [BookDef],
}

pub fn system(name: &str) -> Option<&'static SystemDef> {
    super::versification_data::SYSTEMS
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
}

impl BookDef {
    pub fn chapters(&self) -> u16 {
        self.verses.len() as u16
    }

    pub fn verse_count(&self, chapter: u16) -> Option<u16> {
        self.verses.get(chapter.checked_sub(1)? as usize).copied()
    }
}

impl SystemDef {
    pub fn book(&self, osis: &str) -> Option<&'static BookDef> {
        self.books.iter().find(|b| b.osis == osis)
    }

    /// Posición de `chapter:verse` de `osis` dentro del índice de su
    /// testamento. `verse` 0 es la introducción / cabecera del capítulo.
    pub fn index(&self, osis: &str, chapter: u16, verse: u16) -> Option<(u8, u64)> {
        let book = self.book(osis)?;
        if verse > book.verse_count(chapter)? {
            return None;
        }
        let mut offset: u64 = 1; // cabecera del testamento
        for b in self.books.iter().filter(|b| b.testament == book.testament) {
            offset += 1; // cabecera del libro
            if b.osis == book.osis {
                for c in 1..chapter {
                    offset += 1 + book.verse_count(c)? as u64;
                }
                return Some((book.testament, offset + 1 + verse as u64));
            }
            offset += b.verses.iter().map(|&v| 1 + v as u64).sum::<u64>();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kjv_offsets_match_sword() {
        let kjv = system("KJV").unwrap();
        // Génesis 1:1 → 0 módulo, 1 testamento, 2 libro, 3 capítulo, 4 versículo
        assert_eq!(kjv.index("Gen", 1, 1), Some((1, 4)));
        assert_eq!(kjv.index("Gen", 2, 0), Some((1, 4 + 31)));
        assert_eq!(kjv.index("Matt", 1, 1), Some((2, 4)));
        assert_eq!(kjv.index("Gen", 1, 32), None);
        let total: u64 = kjv.books.iter().flat_map(|b| b.verses).map(|&v| v as u64).sum();
        assert_eq!(total, 31102);
    }
}
