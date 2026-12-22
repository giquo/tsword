//! Lectura de módulos de texto bíblico: `zText`/`zText4` (comprimidos por
//! bloques) y `RawText`/`RawText4` (sin comprimir).
//!
//! zText, por testamento (`ot.*`, `nt.*`):
//! - `.bzv`: por versículo `bloque: u32, desplazamiento: u32, tamaño: u16`
//!   (`u32` en zText4), en little-endian.
//! - `.bzs`: por bloque `inicio: u32, tamaño comprimido: u32, tamaño: u32`.
//! - `.bzz`: los bloques comprimidos uno tras otro.
//!
//! RawText: `ot.vss` con `inicio: u32, tamaño: u16` (`u32` en RawText4) que
//! apuntan al archivo `ot`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::cipher::Sapphire;
use super::conf::Conf;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Unsupported(String),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

enum Layout {
    Compressed { wide: bool },
    Raw { wide: bool },
    /// Todo leído de la base de datos al abrir.
    MyBible(HashMap<(u8, u64), String>),
}

pub struct TextModule {
    dir: PathBuf,
    layout: Layout,
    latin1: bool,
    cipher: Option<Sapphire>,
    blocks: RefCell<HashMap<(u8, u32), Vec<u8>>>,
    /// Archivos de índice ya leídos (vacío si no existe).
    indexes: RefCell<HashMap<PathBuf, Vec<u8>>>,
}

fn read_at(path: &Path, pos: u64, len: usize) -> io::Result<Option<Vec<u8>>> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if f.metadata()?.len() < pos + len as u64 {
        return Ok(None);
    }
    f.seek(SeekFrom::Start(pos))?;
    let mut buf = vec![0; len];
    f.read_exact(&mut buf)?;
    Ok(Some(buf))
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn u16le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

pub fn decompress(compress: &str, data: &[u8]) -> Result<Vec<u8>, Error> {
    match compress.to_ascii_uppercase().as_str() {
        "ZIP" => {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(data).read_to_end(&mut out)?;
            Ok(out)
        }
        other => Err(Error::Unsupported(format!("CompressType={other}"))),
    }
}

/// Cifrador del módulo, si está cifrado. Sin clave no se puede leer.
pub fn cipher_for(conf: &Conf) -> Result<Option<Sapphire>, Error> {
    match conf.get("CipherKey").map(str::trim) {
        None => Ok(None),
        Some("") => Err(Error::Unsupported("CipherKey".into())),
        Some(key) => Ok(Some(Sapphire::new(key.as_bytes()))),
    }
}

impl TextModule {
    pub fn open(library: &Path, conf: &Conf) -> Result<TextModule, Error> {
        let cipher = cipher_for(conf)?;
        let layout = match conf.driver().to_ascii_lowercase().as_str() {
            "ztext" | "zcom" => Layout::Compressed { wide: false },
            "ztext4" | "zcom4" => Layout::Compressed { wide: true },
            "rawtext" | "rawcom" => Layout::Raw { wide: false },
            "rawtext4" | "rawcom4" => Layout::Raw { wide: true },
            "mybible" => Layout::MyBible(super::mybible::verses(library, conf)?),
            other => return Err(Error::Unsupported(format!("ModDrv={other}"))),
        };
        if matches!(layout, Layout::Compressed { .. }) && !conf.compress().eq_ignore_ascii_case("ZIP") {
            return Err(Error::Unsupported(format!("CompressType={}", conf.compress())));
        }
        Ok(TextModule {
            dir: library.join(conf.data_path()),
            layout,
            latin1: !conf.is_utf8(),
            cipher,
            blocks: RefCell::new(HashMap::new()),
            indexes: RefCell::new(HashMap::new()),
        })
    }

    fn file(&self, testament: u8, ext: &str) -> PathBuf {
        let base = if testament == 1 { "ot" } else { "nt" };
        self.dir.join(format!("{base}{ext}"))
    }

    /// `len` bytes desde `pos` de un archivo de índice, que se lee entero la
    /// primera vez.
    fn index_at(&self, testament: u8, ext: &str, pos: u64, len: usize) -> io::Result<Option<Vec<u8>>> {
        let path = self.file(testament, ext);
        let mut cache = self.indexes.borrow_mut();
        if !cache.contains_key(&path) {
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e),
            };
            cache.insert(path.clone(), data);
        }
        let start = pos as usize;
        Ok(cache[&path].get(start..start + len).map(<[u8]>::to_vec))
    }

    /// Texto crudo (con su marcado) de la entrada `index` del testamento;
    /// `None` si el módulo no la trae.
    pub fn entry(&self, testament: u8, index: u64) -> Result<Option<String>, Error> {
        let bytes = match self.layout {
            Layout::MyBible(ref verses) => return Ok(verses.get(&(testament, index)).cloned()),
            Layout::Compressed { wide } => self.compressed_entry(testament, index, wide)?,
            Layout::Raw { wide } => {
                let size = if wide { 8 } else { 6 };
                let Some(idx) = self.index_at(testament, ".vss", index * size, size as usize)? else {
                    return Ok(None);
                };
                let len = if wide { u32le(&idx[4..]) as usize } else { u16le(&idx[4..]) as usize };
                if len == 0 {
                    return Ok(None);
                }
                let mut data = read_at(&self.file(testament, ""), u32le(&idx) as u64, len)?;
                if let (Some(c), Some(d)) = (&self.cipher, data.as_mut()) {
                    c.decrypt(d);
                }
                data
            }
        };
        Ok(bytes.map(|b| self.decode(&b)).filter(|s| !s.trim().is_empty()))
    }

    fn compressed_entry(&self, testament: u8, index: u64, wide: bool) -> Result<Option<Vec<u8>>, Error> {
        let size = if wide { 12 } else { 10 };
        let Some(idx) = self.index_at(testament, ".bzv", index * size, size as usize)? else {
            return Ok(None);
        };
        let block = u32le(&idx);
        let start = u32le(&idx[4..]) as usize;
        let len = if wide { u32le(&idx[8..]) as usize } else { u16le(&idx[8..]) as usize };
        if len == 0 {
            return Ok(None);
        }
        let mut cache = self.blocks.borrow_mut();
        if let std::collections::hash_map::Entry::Vacant(e) = cache.entry((testament, block)) {
            let Some(b) = self.index_at(testament, ".bzs", block as u64 * 12, 12)? else {
                return Ok(None);
            };
            let Some(mut raw) = read_at(&self.file(testament, ".bzz"), u32le(&b) as u64, u32le(&b[4..]) as usize)?
            else {
                return Ok(None);
            };
            if let Some(c) = &self.cipher {
                c.decrypt(&mut raw);
            }
            e.insert(decompress("ZIP", &raw)?);
        }
        let data = &cache[&(testament, block)];
        Ok(data.get(start..start + len).map(|s| s.to_vec()))
    }

    fn decode(&self, bytes: &[u8]) -> String {
        let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
        if self.latin1 {
            if let Ok(s) = std::str::from_utf8(bytes) {
                return s.to_string();
            }
            bytes.iter().map(|&b| b as char).collect()
        } else {
            String::from_utf8_lossy(bytes).into_owned()
        }
    }
}
