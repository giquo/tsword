//! Archivos `.conf` de módulos SWORD (formato tipo INI: una sección
//! `[Nombre]` y líneas `Clave=Valor`; las claves pueden repetirse y una
//! línea terminada en `\` continúa en la siguiente).

/// Qué clase de obra es un módulo, según su `ModDrv`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bible,
    Commentary,
    Dictionary,
    Book,
    Other,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Bible => "kind.bible",
            Kind::Commentary => "kind.commentary",
            Kind::Dictionary => "kind.dictionary",
            Kind::Book => "kind.book",
            Kind::Other => "kind.other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Markup {
    Osis,
    Gbf,
    Thml,
    Tei,
    Plain,
    MyBible,
}

#[derive(Clone, Debug)]
pub struct Conf {
    pub name: String,
    entries: Vec<(String, String)>,
}

/// Texto de un `.conf`: UTF-8 si es válido, si no Latin-1 (SWORD no fija
/// la codificación del propio `.conf`).
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

impl Conf {
    pub fn parse(text: &str) -> Option<Conf> {
        let mut name = None;
        let mut entries: Vec<(String, String)> = Vec::new();
        let mut continuing = false;
        for raw in text.lines() {
            let line = raw.trim_end_matches('\r');
            if continuing {
                let (part, more) = strip_continuation(line);
                if let Some((_, v)) = entries.last_mut() {
                    v.push('\n');
                    v.push_str(part);
                }
                continuing = more;
                continue;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') && name.is_none() {
                name = Some(trimmed[1..trimmed.len() - 1].trim().to_string());
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let (v, more) = strip_continuation(v);
                entries.push((k.trim().to_string(), v.trim().to_string()));
                continuing = more;
            }
        }
        Some(Conf { name: name?, entries })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn get_all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.entries
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    /// `Description_<idioma>` si existe para el idioma de la interfaz, si
    /// no `Description`.
    pub fn description(&self, ui_lang: &str) -> String {
        self.get(&format!("Description_{ui_lang}"))
            .or_else(|| self.get("Description"))
            .unwrap_or("")
            .to_string()
    }

    pub fn about(&self, ui_lang: &str) -> Option<String> {
        self.get(&format!("About_{ui_lang}"))
            .or_else(|| self.get("About"))
            .map(rtf_to_text)
    }

    pub fn driver(&self) -> &str {
        self.get("ModDrv").unwrap_or("")
    }

    pub fn kind(&self) -> Kind {
        match self.driver().to_ascii_lowercase().as_str() {
            "ztext" | "ztext4" | "rawtext" | "rawtext4" => Kind::Bible,
            "zcom" | "zcom4" | "rawcom" | "rawcom4" | "rawfiles" | "hrefcom" => Kind::Commentary,
            "mybible" => Kind::Bible,
            "zld" | "rawld" | "rawld4" | "mybibledict" => Kind::Dictionary,
            "rawgenbook" => Kind::Book,
            _ => Kind::Other,
        }
    }

    pub fn lang(&self) -> &str {
        self.get("Lang").unwrap_or("en")
    }

    /// El texto trae números Strong (o, para un diccionario, es un léxico
    /// indexado por número Strong).
    pub fn has_strongs(&self) -> bool {
        self.get_all("Feature")
            .any(|f| f.eq_ignore_ascii_case("StrongsNumbers"))
            || self
                .get_all("GlobalOptionFilter")
                .any(|f| f.to_ascii_lowercase().ends_with("strongs"))
            || self.strong_dict().is_some()
    }

    /// `Some('H')` / `Some('G')` si es un diccionario Strong hebreo / griego.
    pub fn strong_dict(&self) -> Option<char> {
        self.get_all("Feature").find_map(|f| match f {
            "HebrewDef" => Some('H'),
            "GreekDef" => Some('G'),
            _ => None,
        })
    }

    /// Si es un diccionario Strong con los números `H` o `G` (uno de
    /// MyBible trae los dos).
    pub fn defines(&self, prefix: char) -> bool {
        let feature = if prefix == 'H' { "HebrewDef" } else { "GreekDef" };
        self.get_all("Feature").any(|f| f == feature)
    }

    pub fn has_morph(&self) -> bool {
        self.get_all("GlobalOptionFilter")
            .any(|f| f.to_ascii_lowercase().ends_with("morph"))
    }

    /// Módulo cifrado cuya clave no viene incluida (se vende aparte).
    pub fn locked(&self) -> bool {
        self.get("CipherKey").is_some_and(|k| k.trim().is_empty())
    }

    pub fn data_path(&self) -> String {
        self.get("DataPath")
            .unwrap_or("")
            .trim_start_matches("./")
            .to_string()
    }

    pub fn versification(&self) -> &str {
        self.get("Versification").unwrap_or("KJV")
    }

    pub fn markup(&self) -> Markup {
        match self.get("SourceType").unwrap_or("").to_ascii_lowercase().as_str() {
            "osis" => Markup::Osis,
            "gbf" => Markup::Gbf,
            "thml" => Markup::Thml,
            "tei" => Markup::Tei,
            "mybible" => Markup::MyBible,
            _ => Markup::Plain,
        }
    }

    pub fn is_utf8(&self) -> bool {
        self.get("Encoding")
            .is_some_and(|e| e.eq_ignore_ascii_case("UTF-8"))
    }

    pub fn compress(&self) -> &str {
        self.get("CompressType").unwrap_or("LZSS")
    }

    pub fn version(&self) -> &str {
        self.get("Version").unwrap_or("1.0")
    }

    pub fn license(&self) -> &str {
        self.get("DistributionLicense").unwrap_or("?")
    }

    pub fn install_size(&self) -> Option<u64> {
        self.get("InstallSize").and_then(|s| s.trim().parse().ok())
    }

    /// Nombre del archivo `.conf` dentro de `mods.d/`.
    pub fn file_name(&self) -> String {
        format!("{}.conf", self.name.to_ascii_lowercase())
    }
}

fn strip_continuation(s: &str) -> (&str, bool) {
    match s.strip_suffix('\\') {
        Some(rest) => (rest, true),
        None => (s, false),
    }
}

/// `About` usa un subconjunto de RTF: `\par` es salto de línea, `\qc`
/// centrado, `\uNNNN?` un carácter Unicode.
pub fn rtf_to_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let word: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        rest = &rest[word.len()..];
        match word.as_str() {
            "par" => out.push('\n'),
            "u" => {
                let num: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '-')
                    .collect();
                rest = &rest[num.len()..];
                if let Some(c) = num.parse::<i32>().ok().and_then(|n| char::from_u32(n as u16 as u32)) {
                    out.push(c);
                }
                rest = rest.strip_prefix('?').unwrap_or(rest);
            }
            "" => {
                // `\\`, `\{`... o una barra suelta
                if let Some(c) = rest.chars().next() {
                    out.push(c);
                    rest = &rest[c.len_utf8()..];
                }
            }
            _ => {}
        }
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    out.push_str(rest);
    out.replace("\n ", "\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_conf() {
        let c = Conf::parse(
            "[SpaRV]\nDescription=La Santa Biblia\nDescription_en=Spanish\nModDrv=zText\n\
             Feature=StrongsNumbers\nAbout=Uno\\par Dos \\\ntres\nLang=es\n",
        )
        .unwrap();
        assert_eq!(c.name, "SpaRV");
        assert_eq!(c.kind(), Kind::Bible);
        assert!(c.has_strongs());
        assert_eq!(c.description("en"), "Spanish");
        assert_eq!(c.description("es"), "La Santa Biblia");
        assert_eq!(c.about("es").unwrap(), "Uno\nDos\ntres");
        assert_eq!(c.versification(), "KJV");
    }

    #[test]
    fn locked_only_when_cipherkey_empty() {
        assert!(Conf::parse("[X]\nCipherKey=\n").unwrap().locked());
        assert!(!Conf::parse("[X]\nCipherKey=abc\n").unwrap().locked());
        assert!(!Conf::parse("[X]\n").unwrap().locked());
    }
}
