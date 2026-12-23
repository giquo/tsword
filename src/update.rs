//! Versiones nuevas de tsword, como en tuinamp: la TUI pregunta a GitHub una
//! vez al día, en otro hilo, y solo avisa; `tsword update` actualiza según
//! cómo se instaló:
//!
//! - get.sh (`~/.local/bin`, `$PREFIX/bin` en Termux o cualquier otro
//!   `…/bin`): get.sh otra vez. Él comprueba la descarga; en las carpetas
//!   del usuario elige dónde y deja una sola copia.
//! - Carpeta de cargo (`~/.cargo/bin`): get.sh también, que pone ahí el
//!   binario ya compilado donde lo hay (compilar en un teléfono o un
//!   portátil pequeño tarda mucho). Si no, `cargo install` de la versión.
//! - Cualquier otra forma (un binario en `target/`, un paquete): dice dónde
//!   descargarlo.
//!
//! Sin conexión no se dice nada. `:set nocheckupdates` quita la consulta.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::i18n::{t, tf};

const REPO: &str = "https://github.com/giquo/tsword";
/// Redirige a la página del último release, que acaba en su tag. Así no hace
/// falta la API, que limita las consultas.
const LATEST: &str = "https://github.com/giquo/tsword/releases/latest";
const GET_SH: &str = "https://raw.githubusercontent.com/giquo/tsword/main/get.sh";

/// Cada cuánto se vuelve a preguntar, en segundos.
const EVERY: u64 = 24 * 60 * 60;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Segundos desde 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Si toca preguntar: nunca se hizo, pasó un día o el reloj retrocedió.
pub fn due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| now < last || now - last >= EVERY)
}

/// `v1.2.3` o `1.2.3` → (1, 2, 3).
fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Si `latest` es posterior a `current`. Lo que no es una versión, no.
pub fn newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(l), Some(c)) if l > c)
}

/// La versión del tag con que acaba la dirección de un release.
fn from_url(url: &str) -> Option<String> {
    let tag = url.rsplit_once("/releases/tag/")?.1;
    parse(tag).map(|_| tag.trim_start_matches('v').to_string())
}

/// La versión del último release publicado.
pub fn fetch() -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("tsword/", env!("CARGO_PKG_VERSION")))
        .build();
    let response = agent.head(LATEST).call().map_err(|e| e.to_string())?;
    from_url(response.get_url()).ok_or_else(|| t("update.no_release"))
}

/// Pregunta en otro hilo; la respuesta llega una vez por el canal.
pub fn spawn() -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(fetch());
    });
    rx
}

/// Cómo se instaló este tsword.
#[derive(Debug, PartialEq)]
enum Method {
    /// get.sh, en este prefijo (la carpeta que contiene `bin`).
    Script(PathBuf),
    Cargo,
    Other,
}

fn detect(exe: Option<&Path>, cargo_bin: Option<&Path>) -> Method {
    let Some(dir) = exe.and_then(Path::parent) else { return Method::Other };
    if Some(dir) == cargo_bin {
        return Method::Cargo;
    }
    // En /usr/bin lo habría puesto un paquete del sistema, no get.sh (salvo
    // en Termux, cuyo prefijo es otro).
    if dir == Path::new("/usr/bin") {
        return Method::Other;
    }
    match dir.parent() {
        Some(prefix) if dir.file_name().is_some_and(|n| n == "bin") => Method::Script(prefix.to_path_buf()),
        _ => Method::Other,
    }
}

/// `tsword update`.
pub fn run() -> Result<(), String> {
    let exe = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let cargo_bin = cargo_home().map(|c| c.join("bin"));
    let method = detect(exe.as_deref(), cargo_bin.as_deref());
    if method == Method::Other {
        return Err(tf("update.manual", &[("url", &LATEST)]));
    }
    eprintln!("{}", tf("update.asking", &[("version", &CURRENT)]));
    let latest = fetch()?;
    if !newer(&latest, CURRENT) {
        eprintln!("{}", t("update.current"));
        return Ok(());
    }
    eprintln!("{}", tf("update.out", &[("version", &latest)]));
    match method {
        Method::Script(prefix) => script(&prefix),
        // ~/.cargo, la carpeta sobre su bin.
        Method::Cargo => match cargo_home() {
            Some(prefix) if prebuilt() => script(&prefix),
            _ => command(Command::new("cargo").args(["install", "--locked", "--git", REPO, "--tag", &format!("v{latest}")])),
        },
        Method::Other => unreachable!(),
    }
}

fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".cargo")))
}

/// Si `prefix` es una de las carpetas entre las que get.sh elige solo:
/// `~/.local`, la de cargo o el `$PREFIX` de Termux.
fn own(prefix: &Path) -> bool {
    let usual = if cfg!(target_os = "android") {
        std::env::var_os("PREFIX").map(PathBuf::from)
    } else {
        dirs::home_dir().map(|h| h.join(".local"))
    };
    [cargo_home(), usual].into_iter().flatten().any(|p| p == prefix)
}

/// Si los releases traen un binario para este sistema (los que toma get.sh).
fn prebuilt() -> bool {
    let linux = cfg!(all(target_os = "linux", target_env = "gnu", target_arch = "x86_64"));
    let android = cfg!(all(target_os = "android", any(target_arch = "aarch64", target_arch = "arm")));
    linux || android
}

/// get.sh otra vez. En las carpetas del usuario él elige dónde (y deja una
/// sola copia); en otra, el mismo prefijo, con sudo si no se puede escribir
/// ahí. El script se descarga entero antes de ejecutarlo: si la descarga
/// falla, el error se ve en lugar de dar por buena una tubería vacía.
fn script(prefix: &Path) -> Result<(), String> {
    const RUN: &str = r#"script=$(curl -fsSL "$1") && printf '%s\n' "$script""#;
    let mut cmd = Command::new("sh");
    if own(prefix) {
        cmd.args(["-c", &format!("{RUN} | sh"), "sh", GET_SH]);
    } else {
        let probe = prefix.join("bin").join(".tsword-update");
        let sudo = if std::fs::write(&probe, b"").is_ok() { "" } else { "sudo" };
        let _ = std::fs::remove_file(&probe);
        cmd.args(["-c", &format!(r#"{RUN} | $3 sh -s -- --prefix "$2""#), "sh", GET_SH]).arg(prefix).arg(sudo);
    }
    command(&mut cmd)
}

fn command(cmd: &mut Command) -> Result<(), String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{name}: {s}")),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("v0.0.10", "0.0.9"));
        assert!(newer("1.0.0", "0.9.9"));
        assert!(!newer("0.0.4", "0.0.4"));
        assert!(!newer("0.0.3", "0.0.4"));
        assert!(!newer("1.0.0-rc1", "0.0.4"));
    }

    #[test]
    fn version_from_the_release_url() {
        assert_eq!(from_url("https://github.com/giquo/tsword/releases/tag/v0.0.5").as_deref(), Some("0.0.5"));
        // Sin releases, GitHub lleva a la lista.
        assert_eq!(from_url("https://github.com/giquo/tsword/releases"), None);
    }

    #[test]
    fn once_a_day() {
        assert!(due(None, 1000));
        assert!(!due(Some(1000), 1000 + EVERY - 1));
        assert!(due(Some(1000), 1000 + EVERY));
        assert!(due(Some(1000), 999));
    }

    #[test]
    fn how_it_was_installed() {
        let of = |exe: &str| detect(Some(Path::new(exe)), Some(Path::new("/home/me/.cargo/bin")));
        assert_eq!(of("/home/me/.local/bin/tsword"), Method::Script("/home/me/.local".into()));
        assert_eq!(
            of("/data/data/com.termux/files/usr/bin/tsword"),
            Method::Script("/data/data/com.termux/files/usr".into())
        );
        assert_eq!(of("/home/me/.cargo/bin/tsword"), Method::Cargo);
        assert_eq!(of("/usr/bin/tsword"), Method::Other);
        assert_eq!(of("/home/me/tsword/target/release/tsword"), Method::Other);
    }
}
