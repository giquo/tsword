//! Módulos de MyBible: bases SQLite (`*.SQLite3`) de formato abierto
//! (<https://mybible.zone/doers/>). Se copian a la biblioteca de tsword y
//! se describen con un `.conf`, como los módulos SWORD. No se descargan ni
//! se descifra nada: solo archivos que el usuario ya tiene.
//!
//! - Biblias: tabla `verses(book_number, chapter, verse, text)`, con los
//!   números Strong en `<S>n</S>` después de las palabras; `stories` trae
//!   los títulos de sección.
//! - Diccionarios Strong: tabla `dictionary(topic, definition, …)`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::conf::Conf;
use super::text::Error;
use super::versification::{self, SystemDef};

/// Número de libro de MyBible de cada libro del canon protestante, en el
/// orden de la versificación KJV. Los demás (apócrifos) se omiten.
const BOOKS: [u16; 66] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 190, 220, 230, 240, 250, 260, 290,
    300, 310, 330, 340, 350, 360, 370, 380, 390, 400, 410, 420, 430, 440, 450, 460, 470, 480, 490, 500, 510,
    520, 530, 540, 550, 560, 570, 580, 590, 600, 610, 620, 630, 640, 650, 660, 670, 680, 690, 700, 710, 720,
    730,
];
const FIRST_NT_BOOK: u16 = 470;

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Io(io::Error::other(e.to_string()))
    }
}

fn connect(path: &Path) -> Result<Connection, Error> {
    Ok(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?)
}

fn has_table(db: &Connection, name: &str) -> Result<bool, Error> {
    let sql = "select 1 from sqlite_master where type in ('table', 'view') and name = ?1";
    Ok(db.query_row(sql, [name], |_| Ok(())).optional()?.is_some())
}

fn info(db: &Connection, name: &str) -> Option<String> {
    db.query_row("select value from info where name = ?1", [name], |r| r.get(0)).ok()
}

fn db_path(library: &Path, conf: &Conf) -> PathBuf {
    library.join(conf.data_path()).join("module.SQLite3")
}

/// Los versículos de una Biblia, por `(testamento, índice)` de la
/// versificación KJV.
pub fn verses(library: &Path, conf: &Conf) -> Result<HashMap<(u8, u64), String>, Error> {
    let db = connect(&db_path(library, conf))?;
    let sys = versification::system("KJV").expect("KJV");
    let prefix = info(&db, "strong_numbers_prefix").and_then(|p| p.chars().next());

    let mut titles: HashMap<(u16, u16, u16), String> = HashMap::new();
    if has_table(&db, "stories")? {
        let mut q = db.prepare("select book_number, chapter, verse, title from stories")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let title: String = r.get(3)?;
            titles.entry((r.get(0)?, r.get(1)?, r.get(2)?)).or_default().push_str(&format!("<h>{title}</h>"));
        }
    }

    let mut out = HashMap::new();
    let mut q = db.prepare("select book_number, chapter, verse, text from verses")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let (book, chapter, verse): (u16, u16, u16) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let Some(index) = index_of(sys, book, chapter, verse) else { continue };
        let text: String = r.get::<_, Option<String>>(3)?.unwrap_or_default();
        let prefix = prefix.unwrap_or(if book >= FIRST_NT_BOOK { 'G' } else { 'H' });
        let title = titles.get(&(book, chapter, verse)).map(String::as_str).unwrap_or("");
        out.insert(index, format!("{title}{}", with_prefix(&text, prefix)));
    }
    Ok(out)
}

fn index_of(sys: &SystemDef, book: u16, chapter: u16, verse: u16) -> Option<(u8, u64)> {
    let i = BOOKS.iter().position(|&b| b == book)?;
    sys.index(sys.books.get(i)?.osis, chapter, verse)
}

/// `<S>25</S>` → `<S>G25</S>`: en MyBible el idioma del número lo da el
/// testamento.
fn with_prefix(text: &str, prefix: char) -> String {
    let mut parts = text.split("<S>");
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        out.push_str("<S>");
        if part.starts_with(|c: char| c.is_ascii_digit()) {
            out.push(prefix);
        }
        out.push_str(part);
    }
    out
}

/// La definición de `key` (`G25`) en un diccionario.
pub struct Dictionary {
    db: Connection,
}

impl Dictionary {
    pub fn open(library: &Path, conf: &Conf) -> Result<Dictionary, Error> {
        Ok(Dictionary { db: connect(&db_path(library, conf))? })
    }

    pub fn lookup(&self, key: &str) -> Result<Option<(String, String)>, Error> {
        let sql = "select topic, definition from dictionary where topic = ?1";
        Ok(self.db.query_row(sql, [key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
}

/// Qué pasó con un archivo al importar.
pub enum Outcome {
    Bible(String),
    Dictionary(String),
    /// Tipo de módulo que tsword todavía no lee.
    Skipped(String),
    Failed(String, String),
}

/// Importa `path` (un `.SQLite3` o una carpeta con varios) a `library`.
/// `taken` son los nombres de los módulos que no vienen de MyBible.
pub fn import(path: &Path, library: &Path, taken: &[String]) -> io::Result<Vec<Outcome>> {
    let mut files = Vec::new();
    if path.is_dir() {
        for e in fs::read_dir(path)? {
            let p = e?.path();
            if p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sqlite3")) {
                files.push(p);
            }
        }
        files.sort();
    } else {
        fs::metadata(path)?;
        files.push(path.to_path_buf());
    }
    Ok(files
        .iter()
        .map(|f| {
            let file = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            import_file(f, library, taken).unwrap_or_else(|e| {
                let why = match e {
                    Error::Io(e) => e.to_string(),
                    Error::Unsupported(what) => what,
                };
                Outcome::Failed(file, why)
            })
        })
        .collect())
}

/// Nombre del módulo: el del archivo, sin lo que estorba en la terminal.
fn module_name(path: &Path, taken: &[String]) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
    let stem = stem.strip_suffix(".dictionary").unwrap_or(stem);
    let mut name: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || "+-_. ".contains(*c))
        .map(|c| if c == ' ' || c == '.' { '-' } else { c })
        .collect();
    if name.is_empty() {
        name = "MyBible".into();
    }
    if taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name.push_str("-mb");
    }
    name
}

fn import_file(path: &Path, library: &Path, taken: &[String]) -> Result<Outcome, Error> {
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let db = connect(path)?;
    let name = module_name(path, taken);
    let strong_dict = has_table(&db, "dictionary")? && info(&db, "is_strong").is_some_and(|v| v == "true");
    let bible = has_table(&db, "verses")?;
    if !bible && !strong_dict {
        return Ok(Outcome::Skipped(file));
    }

    let mut conf = format!(
        "[{name}]\nModDrv={}\nSourceType=MyBible\nEncoding=UTF-8\nDataPath=./modules/mybible/{name}/\n",
        if bible { "MyBible" } else { "MyBibleDict" }
    );
    let language = info(&db, "language").unwrap_or_else(|| "en".into());
    let description = info(&db, "description").unwrap_or_else(|| name.clone());
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    conf.push_str(&format!("Lang={}\nDescription={}\n", one_line(&language), one_line(&description)));
    conf.push_str("DistributionLicense=MyBible\n");
    if bible {
        // Una Biblia cifrada o dañada no tiene texto que leer.
        db.query_row("select text from verses limit 1", [], |r| r.get::<_, String>(0))?;
        if info(&db, "strong_numbers").is_some_and(|v| v == "true") {
            conf.push_str("Feature=StrongsNumbers\n");
        }
    } else {
        for (prefix, feature) in [("H%", "HebrewDef"), ("G%", "GreekDef")] {
            let sql = "select 1 from dictionary where topic like ?1 limit 1";
            if db.query_row(sql, [prefix], |_| Ok(())).optional()?.is_some() {
                conf.push_str(&format!("Feature={feature}\n"));
            }
        }
    }

    let dir = library.join("modules/mybible").join(&name);
    fs::create_dir_all(&dir)?;
    let part = dir.join("module.part");
    fs::write(&part, fs::read(path)?)?;
    fs::rename(&part, dir.join("module.SQLite3"))?;
    let confs = library.join("mods.d");
    fs::create_dir_all(&confs)?;
    fs::write(confs.join(format!("{}.conf", name.to_ascii_lowercase())), conf)?;
    Ok(if bible { Outcome::Bible(name) } else { Outcome::Dictionary(name) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sword::{bible::Bible, lexicon::Lexicon, markup};

    #[test]
    fn imports_a_bible_and_a_strong_dictionary() {
        let tmp = std::env::temp_dir().join(format!("tsword-mybible-{}", std::process::id()));
        let (src, lib) = (tmp.join("src"), tmp.join("lib"));
        fs::create_dir_all(&src).unwrap();
        let db = Connection::open(src.join("RV'60+.SQLite3")).unwrap();
        db.execute_batch(
            "create table info(name text, value text);
             insert into info values ('language','es'), ('strong_numbers','true');
             create table verses(book_number numeric, chapter numeric, verse numeric, text text);
             insert into verses values (500, 3, 16, 'Porque<S>1063</S> de tal manera<S>3779</S> amó<S>25</S> Dios<S>3588</S> <S>2316</S>,<f>[1]</f> fin');
             create table stories(book_number numeric, chapter numeric, verse numeric, title text);
             insert into stories values (500, 3, 16, 'Título');",
        )
        .unwrap();
        let db = Connection::open(src.join("Strong-ES.dictionary.SQLite3")).unwrap();
        db.execute_batch(
            "create table info(name text, value text);
             insert into info values ('language','es'), ('is_strong','true');
             create table dictionary(topic text, definition text);
             insert into dictionary values ('G25', '<b>amar</b><p/>querer');",
        )
        .unwrap();

        let done = import(&src, &lib, &["strong-es".to_string()]).unwrap();
        assert!(matches!(&done[0], Outcome::Bible(n) if n == "RV60+"));
        assert!(matches!(&done[1], Outcome::Dictionary(n) if n == "Strong-ES-mb"));

        let read = |n: &str| Conf::parse(&fs::read_to_string(lib.join(format!("mods.d/{n}.conf"))).unwrap()).unwrap();
        let conf = read("rv60+");
        assert!(conf.has_strongs());
        let bible = Bible::open(&lib, conf).unwrap();
        let john = bible.sys.books.iter().position(|b| b.osis == "John").unwrap();
        let spans = bible.chapter(john, 3).unwrap().remove(0).spans;
        assert_eq!(
            markup::to_plain(&spans, true),
            "Título\nPorque⟨G1063⟩ de tal manera⟨G3779⟩ amó⟨G25⟩ Dios⟨G3588 G2316⟩, fin"
        );

        let conf = read("strong-es-mb");
        assert!(conf.defines('G') && !conf.defines('H'));
        let (_, body) = Lexicon::open(&lib, &conf).unwrap().lookup("G25").unwrap().unwrap();
        assert_eq!(markup::to_plain(&markup::render(&body, conf.markup()), false), "amar\n\nquerer");
        fs::remove_dir_all(&tmp).unwrap();
    }
}
