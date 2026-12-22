//! Diccionarios SWORD `zLD` (comprimidos) y `RawLD`/`RawLD4`.
//!
//! - `.idx`: por entrada `inicio: u32, tamaño: u32` (en RawLD el tamaño es
//!   `u16`) dentro de `.dat`, ordenadas por clave.
//! - `.dat`: la clave seguida de `\n` (o `\\\n`, `\r\n`). En RawLD viene después el
//!   texto; en zLD, `bloque: u32, entrada: u32`.
//! - `.zdx` / `.zdt` (zLD): índice de bloques y bloques comprimidos. Un
//!   bloque descomprimido empieza con `cantidad: u32` y luego
//!   `inicio: u32, tamaño: u32` por entrada.
//!
//! Una entrada cuyo texto empieza con `@LINK clave` remite a otra.

use std::fs;
use std::path::{Path, PathBuf};

use super::cipher::Sapphire;
use super::conf::Conf;
use super::mybible::Dictionary;
use super::text::{cipher_for, decompress, Error};

pub struct Lexicon {
    prefix: PathBuf,
    compressed: bool,
    idx_size: usize,
    compress: String,
    latin1: bool,
    cipher: Option<Sapphire>,
    idx: Vec<u8>,
    dat: Vec<u8>,
    mybible: Option<Dictionary>,
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Lexicon {
    pub fn open(library: &Path, conf: &Conf) -> Result<Lexicon, Error> {
        if conf.driver().eq_ignore_ascii_case("MyBibleDict") {
            return Ok(Lexicon {
                prefix: PathBuf::new(),
                compressed: false,
                idx_size: 8,
                compress: String::new(),
                latin1: false,
                cipher: None,
                idx: Vec::new(),
                dat: Vec::new(),
                mybible: Some(Dictionary::open(library, conf)?),
            });
        }
        let cipher = cipher_for(conf)?;
        let (compressed, idx_size) = match conf.driver().to_ascii_lowercase().as_str() {
            "zld" => (true, 8),
            "rawld" => (false, 6),
            "rawld4" => (false, 8),
            other => return Err(Error::Unsupported(format!("ModDrv={other}"))),
        };
        if compressed && !conf.compress().eq_ignore_ascii_case("ZIP") {
            return Err(Error::Unsupported(format!("CompressType={}", conf.compress())));
        }
        let prefix = library.join(conf.data_path());
        let with = |ext: &str| {
            let mut p = prefix.clone().into_os_string();
            p.push(ext);
            PathBuf::from(p)
        };
        Ok(Lexicon {
            idx: fs::read(with(".idx"))?,
            dat: fs::read(with(".dat"))?,
            prefix,
            compressed,
            idx_size,
            compress: conf.compress().to_string(),
            latin1: !conf.is_utf8(),
            cipher,
            mybible: None,
        })
    }

    fn path(&self, ext: &str) -> PathBuf {
        let mut p = self.prefix.clone().into_os_string();
        p.push(ext);
        PathBuf::from(p)
    }

    fn len(&self) -> usize {
        self.idx.len() / self.idx_size
    }

    fn record(&self, i: usize) -> Option<(&[u8], &[u8])> {
        let e = self.idx.get(i * self.idx_size..(i + 1) * self.idx_size)?;
        let start = u32le(e) as usize;
        let size = if self.idx_size == 6 {
            u16::from_le_bytes([e[4], e[5]]) as usize
        } else {
            u32le(&e[4..]) as usize
        };
        let rec = self.dat.get(start..start + size)?;
        let nl = rec.iter().position(|&b| b == b'\n').unwrap_or(rec.len());
        let mut key = &rec[..nl];
        while let Some(k) = key.strip_suffix(b"\r").or_else(|| key.strip_suffix(b"\\")) {
            key = k;
        }
        Some((key, rec.get(nl + 1..).unwrap_or(&[])))
    }

    fn decode(&self, b: &[u8]) -> String {
        let b = b.strip_suffix(&[0]).unwrap_or(b);
        match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(_) if self.latin1 => b.iter().map(|&c| c as char).collect(),
            Err(_) => String::from_utf8_lossy(b).into_owned(),
        }
    }

    fn find(&self, key: &str) -> Option<usize> {
        let want = key.to_uppercase();
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let k = self.decode(self.record(mid)?.0).to_uppercase();
            match k.as_str().cmp(want.as_str()) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(mid),
            }
        }
        None
    }

    fn body(&self, i: usize) -> Result<Option<String>, Error> {
        let Some((_, rest)) = self.record(i) else { return Ok(None) };
        if !self.compressed {
            let mut rest = rest.to_vec();
            if let Some(c) = &self.cipher {
                c.decrypt(&mut rest);
            }
            return Ok(Some(self.decode(&rest)));
        }
        if rest.len() < 8 {
            return Ok(None);
        }
        let (block, entry) = (u32le(rest) as usize, u32le(&rest[4..]) as usize);
        let zdx = fs::read(self.path(".zdx"))?;
        let Some(b) = zdx.get(block * 8..block * 8 + 8) else { return Ok(None) };
        let zdt = fs::read(self.path(".zdt"))?;
        let (start, size) = (u32le(b) as usize, u32le(&b[4..]) as usize);
        let Some(raw) = zdt.get(start..start + size) else { return Ok(None) };
        let mut raw = raw.to_vec();
        if let Some(c) = &self.cipher {
            c.decrypt(&mut raw);
        }
        let data = decompress(&self.compress, &raw)?;
        let count = u32le(&data) as usize;
        if entry >= count {
            return Ok(None);
        }
        let e = &data[4 + entry * 8..4 + entry * 8 + 8];
        let (s, l) = (u32le(e) as usize, u32le(&e[4..]) as usize);
        Ok(data.get(s..s + l).map(|t| self.decode(t)))
    }

    /// Entrada de `key`, siguiendo los `@LINK`.
    pub fn lookup(&self, key: &str) -> Result<Option<(String, String)>, Error> {
        if let Some(dict) = &self.mybible {
            return dict.lookup(key);
        }
        let mut key = key.to_string();
        for _ in 0..8 {
            let Some(i) = self.find(&key) else { return Ok(None) };
            let Some(text) = self.body(i)? else { return Ok(None) };
            match text.trim_start().strip_prefix("@LINK") {
                Some(target) => key = target.trim().to_string(),
                None => return Ok(Some((self.decode(self.record(i).unwrap().0), text))),
            }
        }
        Ok(None)
    }
}

/// Claves que puede usar un diccionario Strong para `H7225` / `G25`: los
/// diccionarios de CrossWire rellenan con ceros a 5 dígitos, otros no.
pub fn strong_keys(number: &str) -> Vec<String> {
    let digits: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
    let n: u32 = digits.parse().unwrap_or(0);
    let prefix: String = number.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let suffix: String = number
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .skip_while(|c| c.is_ascii_digit())
        .collect();
    let mut v = vec![
        format!("{n:05}{suffix}"),
        format!("{n}{suffix}"),
        format!("{prefix}{n}{suffix}"),
        format!("{prefix}{n:04}{suffix}"),
        format!("{n:04}{suffix}"),
    ];
    v.dedup();
    v
}
