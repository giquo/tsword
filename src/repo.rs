//! Repositorios SWORD remotos: catálogo (`mods.d.tar.gz`), búsqueda e
//! instalación de módulos.
//!
//! Para instalar se baja el `.conf` del catálogo y se copian por HTTPS los
//! archivos del directorio `DataPath` del módulo (los repositorios sirven
//! listados de directorio), igual que hace `installmgr` de SWORD.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::paths;
use crate::sword::conf::{decode, Conf};

pub struct Repo {
    pub name: &'static str,
    pub base: &'static str,
}

/// Repositorios HTTPS de la lista maestra de CrossWire
/// (`masterRepoList.conf`).
pub const REPOS: &[Repo] = &[
    Repo { name: "CrossWire", base: "https://crosswire.org/ftpmirror/pub/sword/raw" },
    Repo { name: "eBible.org", base: "https://ebible.org/sword" },
    Repo { name: "CrossWire Beta", base: "https://crosswire.org/ftpmirror/pub/sword/betaraw" },
    Repo { name: "CrossWire Attic", base: "https://crosswire.org/ftpmirror/pub/sword/atticraw" },
    Repo { name: "CrossWire Wycliffe", base: "https://crosswire.org/ftpmirror/pub/sword/wyclifferaw" },
    Repo { name: "Bible.org", base: "https://crosswire.org/ftpmirror/pub/bible.org/sword" },
    Repo { name: "Deutsche Bibelgesellschaft", base: "https://crosswire.org/ftpmirror/pub/sword/dbgraw" },
    Repo { name: "Lockman Foundation", base: "https://crosswire.org/ftpmirror/pub/sword/lockmanraw" },
];

/// Origen de los módulos instalados a mano (sin catálogo), para el gestor.
pub const LOCAL: Repo = Repo { name: "Local", base: "" };

pub fn find_repo(name: &str) -> Option<&'static Repo> {
    let n = name.to_lowercase();
    REPOS
        .iter()
        .find(|r| r.name.to_lowercase() == n)
        .or_else(|| REPOS.iter().find(|r| r.name.to_lowercase().starts_with(&n)))
}

impl Repo {
    fn slug(&self) -> String {
        self.name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect()
    }

    fn catalog_path(&self) -> PathBuf {
        paths::cache_dir().join("catalogs").join(format!("{}.tar.gz", self.slug()))
    }
}

#[derive(Clone)]
pub struct Entry {
    pub repo: &'static Repo,
    pub conf: Conf,
}

#[derive(Debug)]
pub enum Error {
    Http(String),
    Io(io::Error),
    NotFound,
    Locked,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Http(e) => write!(f, "HTTP: {e}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::NotFound => write!(f, "{}", crate::i18n::t("error.not_found")),
            Error::Locked => write!(f, "{}", crate::i18n::t("error.locked")),
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .user_agent(concat!("console-word/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, Error> {
    match agent.get(url).call() {
        Ok(resp) => {
            let mut buf = Vec::new();
            resp.into_reader().take(512 * 1024 * 1024).read_to_end(&mut buf)?;
            Ok(buf)
        }
        Err(ureq::Error::Status(404, _)) => Err(Error::NotFound),
        Err(e) => Err(Error::Http(e.to_string())),
    }
}

/// Descarga el catálogo de `repo` a la caché; devuelve cuántos módulos trae.
pub fn update(repo: &Repo) -> Result<usize, Error> {
    let data = get(&agent(), &format!("{}/mods.d.tar.gz", repo.base))?;
    let count = parse_catalog(&data)?.len();
    let path = repo.catalog_path();
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("part");
    fs::write(&tmp, &data)?;
    fs::rename(tmp, path)?;
    Ok(count)
}

fn parse_catalog(data: &[u8]) -> Result<Vec<Conf>, Error> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data));
    let mut out = Vec::new();
    for file in archive.entries()? {
        let mut file = file?;
        let is_conf = file
            .path()
            .ok()
            .is_some_and(|p| p.extension().is_some_and(|e| e == "conf"));
        if !is_conf {
            continue;
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        if let Some(conf) = Conf::parse(&decode(&bytes)) {
            out.push(conf);
        }
    }
    Ok(out)
}

pub fn has_catalogs() -> bool {
    REPOS.iter().any(|r| r.catalog_path().exists())
}

/// Todos los módulos de los catálogos descargados.
pub fn catalog() -> Vec<Entry> {
    let mut out = Vec::new();
    for repo in REPOS {
        let Ok(data) = fs::read(repo.catalog_path()) else { continue };
        if let Ok(confs) = parse_catalog(&data) {
            out.extend(confs.into_iter().map(|conf| Entry { repo, conf }));
        }
    }
    out
}

/// Módulos instalados en la biblioteca local.
pub fn installed() -> Vec<Conf> {
    let dir = paths::data_dir().join("mods.d");
    let mut out: Vec<Conf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "conf"))
        .filter_map(|e| fs::read(e.path()).ok())
        .filter_map(|b| Conf::parse(&decode(&b)))
        .collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    out
}

pub fn find_installed(name: &str) -> Option<Conf> {
    installed().into_iter().find(|c| c.name.eq_ignore_ascii_case(name))
}

/// Archivos (no subdirectorios) de un listado de directorio HTML.
fn listing(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("href=\"") {
        rest = &rest[i + 6..];
        let Some(end) = rest.find('"') else { break };
        let href = &rest[..end];
        rest = &rest[end..];
        if href.is_empty()
            || href.starts_with('?')
            || href.starts_with('/')
            || href.starts_with('.')
            || href.contains("://")
            || href.ends_with('/')
        {
            continue;
        }
        if !out.iter().any(|h| h == href) {
            out.push(href.to_string());
        }
    }
    out
}

/// Directorio del módulo (relativo a la biblioteca). En diccionarios y
/// libros, `DataPath` es un prefijo de archivo: se usa su directorio.
fn module_dir(conf: &Conf) -> String {
    let dp = conf.data_path();
    if dp.ends_with('/') {
        return dp;
    }
    match conf.kind() {
        crate::sword::conf::Kind::Bible | crate::sword::conf::Kind::Commentary => format!("{dp}/"),
        _ => match dp.rfind('/') {
            Some(i) => dp[..=i].to_string(),
            None => String::new(),
        },
    }
}

/// Instala `entry` en la biblioteca local. `progress` recibe
/// (archivo, bytes) por cada archivo bajado.
pub fn install(entry: &Entry, mut progress: impl FnMut(&str, usize)) -> Result<(), Error> {
    if entry.conf.locked() {
        return Err(Error::Locked);
    }
    let agent = agent();
    let library = paths::data_dir();
    let dir = module_dir(&entry.conf);
    if dir.is_empty() || dir.contains("..") {
        return Err(Error::NotFound);
    }
    let url = format!("{}/{}", entry.repo.base, dir);
    let html = String::from_utf8_lossy(&get(&agent, &url)?).into_owned();
    let files = listing(&html);
    if files.is_empty() {
        return Err(Error::NotFound);
    }
    // Se baja todo a un directorio temporal y se mueve al final, para no
    // dejar módulos a medias.
    let target = library.join(&dir);
    let staging = target.with_file_name(format!(
        ".{}.part",
        target.file_name().and_then(|n| n.to_str()).unwrap_or("module")
    ));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let mut download = || -> Result<(), Error> {
        for file in &files {
            if file.contains('/') || file.contains("..") {
                continue;
            }
            let data = get(&agent, &format!("{url}{file}"))?;
            progress(file, data.len());
            fs::write(staging.join(percent_decode(file)), data)?;
        }
        Ok(())
    };
    if let Err(e) = download() {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
    fs::rename(&staging, &target)?;

    let confs = library.join("mods.d");
    fs::create_dir_all(&confs)?;
    let raw = raw_conf(entry)?;
    fs::write(confs.join(entry.conf.file_name()), raw)?;
    Ok(())
}

/// El `.conf` tal cual viene en el catálogo (se guarda sin reescribirlo).
fn raw_conf(entry: &Entry) -> Result<Vec<u8>, Error> {
    let data = fs::read(entry.repo.catalog_path())?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(&data[..]));
    for file in archive.entries()? {
        let mut file = file?;
        let name = file
            .path()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        if name.as_deref() == Some(entry.conf.file_name().as_str()) {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            return Ok(bytes);
        }
    }
    Err(Error::NotFound)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let Some(Ok(b)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(b);
                i += 3;
                continue;
            }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Borra un módulo instalado (su `.conf` y sus datos).
pub fn remove(conf: &Conf) -> io::Result<()> {
    let library = paths::data_dir();
    let dir = module_dir(conf);
    if !dir.is_empty() && !dir.contains("..") {
        let path = library.join(&dir);
        if path.exists() {
            fs::remove_dir_all(path)?;
        }
    }
    let confs = library.join("mods.d");
    for e in fs::read_dir(&confs)?.flatten() {
        let matches = fs::read(e.path())
            .ok()
            .and_then(|b| Conf::parse(&decode(&b)))
            .is_some_and(|c| c.name.eq_ignore_ascii_case(&conf.name));
        if matches {
            fs::remove_file(e.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apache_and_nginx_listings() {
        let apache = r#"<a href="?C=N;O=D">Name</a><a href="/ftpmirror/pub/">Parent</a><a href="nt.bzs">nt.bzs</a><a href="ot.bzz">x</a><a href="sub/">sub/</a>"#;
        assert_eq!(listing(apache), vec!["nt.bzs", "ot.bzz"]);
        let nginx = r#"<a href="../">../</a><a href="ot.bzv">ot.bzv</a>"#;
        assert_eq!(listing(nginx), vec!["ot.bzv"]);
    }
}
