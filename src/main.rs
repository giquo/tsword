//! tsword: una Biblia para la terminal.

mod i18n;
mod paths;
mod repo;
mod sword;
mod tui;
mod update;

use std::io::IsTerminal;
use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command};

use i18n::{t, tf};
use sword::books::{self, BookError, RefError};
use sword::conf::{Conf, Kind};
use sword::lexicon::{self, Lexicon};
use sword::markup::{self, Style};
use sword::mybible;
use sword::text::{self, TextModule};
use sword::versification;

fn cli() -> Command {
    Command::new("tsword")
        .version(env!("CARGO_PKG_VERSION"))
        .about(t("cli.about"))
        .arg(
            Arg::new("ui-lang")
                .long("ui-lang")
                .global(true)
                .value_name("en|es|pt|fr|it|de")
                .help(t("cli.ui_lang")),
        )
        .subcommand(Command::new("update").about(t("cli.update")))
        .subcommand(Command::new("refresh").about(t("cli.refresh")))
        .subcommand(Command::new("repos").about(t("cli.repos")))
        .subcommand(
            Command::new("search")
                .about(t("cli.search"))
                .arg(Arg::new("text").num_args(0..).help(t("cli.search.text")))
                .arg(Arg::new("lang").short('l').long("lang").value_name("es").help(t("cli.search.lang")))
                .arg(
                    Arg::new("strongs")
                        .short('s')
                        .long("strongs")
                        .action(ArgAction::SetTrue)
                        .help(t("cli.search.strongs")),
                )
                .arg(
                    Arg::new("type")
                        .short('t')
                        .long("type")
                        .value_parser(["bible", "commentary", "dictionary", "book", "all"])
                        .default_value("bible")
                        .help(t("cli.search.type")),
                )
                .arg(Arg::new("repo").short('r').long("repo").help(t("cli.search.repo")))
                .arg(
                    Arg::new("locked")
                        .long("locked")
                        .action(ArgAction::SetTrue)
                        .help(t("cli.search.locked")),
                ),
        )
        .subcommand(
            Command::new("info")
                .about(t("cli.info"))
                .arg(Arg::new("module").required(true))
                .arg(Arg::new("repo").short('r').long("repo").help(t("cli.search.repo"))),
        )
        .subcommand(
            Command::new("install")
                .about(t("cli.install"))
                .arg(Arg::new("module").required(true).num_args(1..))
                .arg(Arg::new("repo").short('r').long("repo").help(t("cli.search.repo"))),
        )
        .subcommand(Command::new("list").about(t("cli.list")))
        .subcommand(
            Command::new("import")
                .about(t("cli.import"))
                .arg(clap::Arg::new("path").required(true).value_parser(clap::value_parser!(std::path::PathBuf))),
        )
        .subcommand(
            Command::new("remove")
                .about(t("cli.remove"))
                .arg(Arg::new("module").required(true).num_args(1..)),
        )
        .subcommand(
            Command::new("read")
                .about(t("cli.read"))
                .arg(Arg::new("module").required(true).help(t("cli.read.module")))
                .arg(Arg::new("reference").required(true).num_args(1..).help(t("cli.read.reference")))
                .arg(
                    Arg::new("strongs")
                        .short('s')
                        .long("strongs")
                        .action(ArgAction::SetTrue)
                        .help(t("cli.read.strongs")),
                )
                .arg(
                    Arg::new("raw")
                        .long("raw")
                        .action(ArgAction::SetTrue)
                        .help(t("cli.read.raw")),
                ),
        )
        .subcommand(
            Command::new("strong")
                .about(t("cli.strong"))
                .arg(Arg::new("number").required(true).help(t("cli.strong.number")))
                .arg(Arg::new("dict").short('d').long("dict").help(t("cli.strong.dict"))),
        )
}

fn main() -> ExitCode {
    // Al cortar la salida (`tsword search | head`) se termina en
    // silencio en lugar de fallar al escribir.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    paths::migrate_old_dirs();
    // El idioma tiene que conocerse antes de armar la ayuda de clap.
    let args: Vec<String> = std::env::args().collect();
    let ui = args
        .iter()
        .position(|a| a == "--ui-lang")
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--ui-lang=").map(String::from)));
    i18n::init(ui.as_deref(), tui::saved_lang());

    let matches = cli().get_matches();
    let result = match matches.subcommand() {
        Some(("update", _)) => update::run(),
        Some(("refresh", _)) => cmd_refresh(),
        Some(("repos", _)) => cmd_repos(),
        Some(("search", m)) => cmd_search(m),
        Some(("info", m)) => cmd_info(m),
        Some(("install", m)) => cmd_install(m),
        Some(("list", _)) => cmd_list(),
        Some(("import", m)) => cmd_import(m),
        Some(("remove", m)) => cmd_remove(m),
        Some(("read", m)) => cmd_read(m),
        Some(("strong", m)) => cmd_strong(m),
        _ => {
            if !std::io::stdout().is_terminal() {
                let _ = cli().print_help();
                return ExitCode::SUCCESS;
            }
            tui::run().map_err(|e| e.to_string())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tsword: {e}");
            ExitCode::FAILURE
        }
    }
}

type Res = Result<(), String>;

fn ui_lang() -> &'static str {
    i18n::lang().code()
}

fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} B"),
    }
}

fn truncate(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn norm(s: &str) -> String {
    deunicode::deunicode(s).to_lowercase()
}

fn ensure_catalogs() -> Res {
    if !repo::has_catalogs() {
        eprintln!("{}", t("update.first"));
        cmd_refresh()?;
    }
    Ok(())
}

fn cmd_refresh() -> Res {
    let mut ok = 0;
    for r in repo::REPOS {
        match repo::update(r) {
            Ok(n) => {
                ok += 1;
                println!("  ✓ {:<28} {}", r.name, tf("update.modules", &[("n", &n)]));
            }
            Err(e) => println!("  ✗ {:<28} {e}", r.name),
        }
    }
    if ok == 0 {
        return Err(t("update.failed"));
    }
    Ok(())
}

fn cmd_repos() -> Res {
    for r in repo::REPOS {
        println!("{:<28} {}", r.name, r.base);
    }
    Ok(())
}

fn kind_matches(conf: &Conf, filter: &str) -> bool {
    match filter {
        "all" => true,
        "bible" => conf.kind() == Kind::Bible,
        "commentary" => conf.kind() == Kind::Commentary,
        "dictionary" => conf.kind() == Kind::Dictionary,
        "book" => conf.kind() == Kind::Book,
        _ => false,
    }
}

fn cmd_search(m: &ArgMatches) -> Res {
    ensure_catalogs()?;
    let words: Vec<String> = m
        .get_many::<String>("text")
        .map(|v| v.map(|s| norm(s)).collect())
        .unwrap_or_default();
    let lang = m.get_one::<String>("lang").map(|l| l.to_lowercase());
    let strongs = m.get_flag("strongs");
    let kind = m.get_one::<String>("type").unwrap();
    let repo_filter = match m.get_one::<String>("repo") {
        Some(r) => Some(repo::find_repo(r).ok_or_else(|| tf("error.no_repo", &[("repo", r)]))?.name),
        None => None,
    };
    let installed: Vec<String> = repo::installed().iter().map(|c| c.name.to_lowercase()).collect();

    let mut hits: Vec<repo::Entry> = repo::catalog()
        .into_iter()
        .filter(|e| kind_matches(&e.conf, kind))
        .filter(|e| !strongs || e.conf.has_strongs())
        .filter(|e| m.get_flag("locked") || !e.conf.locked())
        .filter(|e| repo_filter.is_none_or(|r| r == e.repo.name))
        .filter(|e| {
            lang.as_ref().is_none_or(|l| {
                let ml = e.conf.lang().to_lowercase();
                ml == *l || ml.split(['-', '_']).next() == Some(l.as_str())
            })
        })
        .filter(|e| {
            let hay = norm(&format!(
                "{} {} {} {}",
                e.conf.name,
                e.conf.description("en"),
                e.conf.description(ui_lang()),
                e.conf.lang()
            ));
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect();
    // Un mismo módulo puede estar en varios repositorios: se muestra el
    // del repositorio preferido (el primero en `repo::REPOS`).
    let mut seen = std::collections::HashSet::new();
    hits.retain(|e| seen.insert(e.conf.name.to_lowercase()));
    hits.sort_by(|a, b| {
        (a.conf.lang().to_lowercase(), a.conf.name.to_lowercase())
            .cmp(&(b.conf.lang().to_lowercase(), b.conf.name.to_lowercase()))
    });

    if hits.is_empty() {
        println!("{}", t("search.none"));
        return Ok(());
    }
    let tty = std::io::stdout().is_terminal();
    let width = std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(120usize);
    let desc_width = width.saturating_sub(18 + 7 + 8 + 9 + 16 + 6).max(20);
    let (bold, dim, green, reset) = if tty {
        ("\x1b[1m", "\x1b[2m", "\x1b[32m", "\x1b[0m")
    } else {
        ("", "", "", "")
    };
    println!(
        "{bold}  {:<18} {:<7} {:<8} {:>9} {:<16} {}{reset}",
        t("col.module"),
        t("col.lang"),
        t("col.strong"),
        t("col.size"),
        t("col.license"),
        t("col.description")
    );
    for e in &hits {
        let c = &e.conf;
        let mark = if installed.contains(&c.name.to_lowercase()) { "*" } else { " " };
        let strong_plain = match (c.strong_dict(), c.has_strongs()) {
            (Some('H'), _) => t("strong.dict_h"),
            (Some(_), _) => t("strong.dict_g"),
            (None, true) => "✓".to_string(),
            (None, false) => "-".to_string(),
        };
        let pad = " ".repeat(8usize.saturating_sub(strong_plain.chars().count()));
        let strong = if c.has_strongs() {
            format!("{green}{strong_plain}{reset}{pad}")
        } else {
            format!("{strong_plain}{pad}")
        };
        let size = c.install_size().map(human_size).unwrap_or_default();
        let mut desc = c.description(ui_lang());
        if c.locked() {
            desc = format!("[{}] {desc}", t("search.locked"));
        }
        println!(
            "{mark} {:<18} {:<7} {strong} {:>9} {:<16} {}",
            truncate(&c.name, 18),
            truncate(c.lang(), 7),
            size,
            truncate(c.license(), 16),
            truncate(&desc, desc_width)
        );
    }
    println!(
        "\n{dim}{}{reset}",
        tf("search.count", &[("n", &hits.len())])
    );
    Ok(())
}

/// Busca un módulo en los catálogos; si está en más de un repositorio y no
/// se dijo cuál, se prefiere el primero de la lista (CrossWire).
fn find_entry(name: &str, repo_name: Option<&String>) -> Result<repo::Entry, String> {
    ensure_catalogs()?;
    let wanted_repo = match repo_name {
        Some(r) => Some(repo::find_repo(r).ok_or_else(|| tf("error.no_repo", &[("repo", r)]))?.name),
        None => None,
    };
    repo::catalog()
        .into_iter()
        .filter(|e| wanted_repo.is_none_or(|r| r == e.repo.name))
        .find(|e| e.conf.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| tf("error.no_module", &[("module", &name)]))
}

fn cmd_info(m: &ArgMatches) -> Res {
    let name = m.get_one::<String>("module").unwrap();
    let (conf, repo_name) = match repo::find_installed(name) {
        Some(c) if m.get_one::<String>("repo").is_none() => (c, t("info.installed")),
        _ => {
            let e = find_entry(name, m.get_one::<String>("repo"))?;
            (e.conf, e.repo.name.to_string())
        }
    };
    let yes_no = |b: bool| if b { t("yes") } else { t("no") };
    let row = |k: &str, v: String| println!("{:<16} {v}", t(k));
    println!("{}\n", conf.name);
    row("info.description", conf.description(ui_lang()));
    row("info.repo", repo_name);
    row("info.kind", t(conf.kind().key()));
    row("info.lang", conf.lang().to_string());
    row("info.version", conf.version().to_string());
    row("info.license", conf.license().to_string());
    if let Some(s) = conf.install_size() {
        row("info.size", human_size(s));
    }
    if conf.kind() == Kind::Bible {
        row("info.versification", conf.versification().to_string());
    }
    let strongs = match conf.strong_dict() {
        Some(_) if conf.defines('H') && conf.defines('G') => yes_no(true),
        Some('H') => t("strong.dict_hebrew"),
        Some(_) => t("strong.dict_greek"),
        None => yes_no(conf.has_strongs()),
    };
    row("info.strongs", strongs);
    row("info.morph", yes_no(conf.has_morph()));
    if conf.locked() {
        row("info.locked", t("error.locked"));
    }
    if let Some(about) = conf.about(ui_lang()) {
        println!("\n{about}");
    }
    Ok(())
}

fn cmd_install(m: &ArgMatches) -> Res {
    let mut failed = false;
    for name in m.get_many::<String>("module").unwrap() {
        let e = match find_entry(name, m.get_one::<String>("repo")) {
            Ok(e) => e,
            Err(err) => {
                eprintln!("{err}");
                failed = true;
                continue;
            }
        };
        println!("{}", tf("install.start", &[("module", &e.conf.name), ("repo", &e.repo.name)]));
        let mut total = 0usize;
        let res = repo::install(&e, |file, bytes| {
            total += bytes;
            println!("    {file:<24} {}", human_size(bytes as u64));
        });
        match res {
            Ok(()) => println!("  ✓ {}", tf("install.done", &[("module", &e.conf.name), ("size", &human_size(total as u64))])),
            Err(err) => {
                eprintln!("  ✗ {}: {err}", e.conf.name);
                failed = true;
            }
        }
    }
    if failed { Err(t("install.some_failed")) } else { Ok(()) }
}

fn cmd_list() -> Res {
    let mods = repo::installed();
    if mods.is_empty() {
        println!("{}", t("list.empty"));
        return Ok(());
    }
    for c in mods {
        let strong = if c.has_strongs() { " [Strong]" } else { "" };
        println!(
            "{:<18} {:<12} {:<6} {}{strong}",
            c.name,
            t(c.kind().key()),
            c.lang(),
            c.description(ui_lang())
        );
    }
    Ok(())
}

fn cmd_import(m: &ArgMatches) -> Res {
    let path = m.get_one::<std::path::PathBuf>("path").unwrap();
    let taken: Vec<String> =
        repo::installed().into_iter().filter(|c| !c.driver().starts_with("MyBible")).map(|c| c.name).collect();
    let done = mybible::import(path, &paths::data_dir(), &taken).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut imported = 0;
    for outcome in &done {
        match outcome {
            mybible::Outcome::Bible(name) => println!("{}", tf("import.bible", &[("module", name)])),
            mybible::Outcome::Dictionary(name) => println!("{}", tf("import.dictionary", &[("module", name)])),
            mybible::Outcome::Skipped(file) => println!("{}", tf("import.skipped", &[("file", file)])),
            mybible::Outcome::Failed(file, why) => {
                eprintln!("{}", tf("import.failed", &[("file", file), ("error", why)]))
            }
        }
        imported += matches!(outcome, mybible::Outcome::Bible(_) | mybible::Outcome::Dictionary(_)) as usize;
    }
    println!("{}", tf("import.done", &[("count", &imported)]));
    Ok(())
}

fn cmd_remove(m: &ArgMatches) -> Res {
    for name in m.get_many::<String>("module").unwrap() {
        let conf = repo::find_installed(name).ok_or_else(|| tf("error.not_installed", &[("module", name)]))?;
        repo::remove(&conf).map_err(|e| e.to_string())?;
        println!("{}", tf("remove.done", &[("module", &conf.name)]));
    }
    Ok(())
}

fn text_error(e: text::Error) -> String {
    match e {
        text::Error::Io(e) => e.to_string(),
        text::Error::Unsupported(what) => tf("error.unsupported", &[("what", &what)]),
    }
}

fn cmd_read(m: &ArgMatches) -> Res {
    let name = m.get_one::<String>("module").unwrap();
    let reference: Vec<String> = m.get_many::<String>("reference").unwrap().cloned().collect();
    let reference = reference.join(" ");
    let conf = repo::find_installed(name).ok_or_else(|| tf("error.not_installed", &[("module", name)]))?;
    if conf.kind() != Kind::Bible && conf.kind() != Kind::Commentary {
        return Err(tf("error.not_bible", &[("module", &conf.name)]));
    }
    let sys = versification::system(conf.versification())
        .ok_or_else(|| tf("error.unsupported", &[("what", &format!("Versification={}", conf.versification()))]))?;
    let passage = books::parse_ref(sys, &reference).map_err(|e| match e {
        RefError::Book(BookError::Unknown) => tf("ref.unknown_book", &[("ref", &reference)]),
        RefError::Book(BookError::Ambiguous(opts)) => tf("ref.ambiguous", &[("books", &opts.join(", "))]),
        RefError::Syntax => tf("ref.syntax", &[("ref", &reference)]),
        RefError::OutOfRange => tf("ref.range", &[("ref", &reference)]),
    })?;
    let module = TextModule::open(&paths::data_dir(), &conf).map_err(text_error)?;
    let show_strongs = m.get_flag("strongs");
    let tty = std::io::stdout().is_terminal();
    let book_name = books::display_name(passage.book);

    let mut last_chapter = 0;
    let mut printed = 0;
    for (c, v) in passage.verses() {
        if c != last_chapter {
            if last_chapter != 0 {
                println!();
            }
            if tty {
                println!("\x1b[1m{book_name} {c}\x1b[0m");
            } else {
                println!("{book_name} {c}");
            }
            last_chapter = c;
        }
        let (testament, index) = sys.index(passage.book.osis, c, v).unwrap();
        let Some(raw) = module.entry(testament, index).map_err(text_error)? else { continue };
        if m.get_flag("raw") {
            println!("{v:>3} {raw}");
            printed += 1;
            continue;
        }
        let spans = markup::render(&raw, conf.markup());
        printed += 1;
        let mut line = String::new();
        for s in &spans {
            let text = &s.text;
            let styled = match (tty, s.style) {
                (true, Style::Jesus) => format!("\x1b[31m{text}\x1b[0m"),
                (true, Style::Added) => format!("\x1b[3m{text}\x1b[0m"),
                (true, Style::Heading) => format!("\x1b[1;36m{text}\x1b[0m"),
                _ => text.clone(),
            };
            line.push_str(&styled);
            if show_strongs && !s.strongs.is_empty() {
                let nums = s.strongs.join(" ");
                if tty {
                    line.push_str(&format!("\x1b[2;33m⟨{nums}⟩\x1b[0m"));
                } else {
                    line.push_str(&format!("⟨{nums}⟩"));
                }
            }
        }
        let num = if tty { format!("\x1b[2m{v:>3}\x1b[0m") } else { format!("{v:>3}") };
        println!("{num} {}", line.trim());
    }
    if printed == 0 {
        println!("{}", t("read.empty"));
    }
    Ok(())
}

fn cmd_strong(m: &ArgMatches) -> Res {
    let number = m.get_one::<String>("number").unwrap().trim().to_uppercase();
    let prefix = match number.chars().next() {
        Some(c @ ('H' | 'G')) => c,
        _ => return Err(tf("strong.bad_number", &[("number", &number)])),
    };
    let dicts: Vec<Conf> = match m.get_one::<String>("dict") {
        Some(d) => vec![repo::find_installed(d).ok_or_else(|| tf("error.not_installed", &[("module", d)]))?],
        None => repo::installed().into_iter().filter(|c| c.defines(prefix)).collect(),
    };
    if dicts.is_empty() {
        let suggestion = if prefix == 'H' { "StrongsHebrew" } else { "StrongsGreek" };
        return Err(tf("strong.no_dict", &[("module", &suggestion)]));
    }
    let mut found = false;
    for conf in &dicts {
        let lex = Lexicon::open(&paths::data_dir(), conf).map_err(text_error)?;
        let mut hit = None;
        for key in lexicon::strong_keys(&number) {
            if let Some(h) = lex.lookup(&key).map_err(text_error)? {
                hit = Some(h);
                break;
            }
        }
        let Some((_, body)) = hit else { continue };
        found = true;
        println!("── {} · {} ──", conf.name, number);
        let spans = markup::render(&body, conf.markup());
        println!("{}\n", markup::tidy(&markup::to_plain(&spans, false)));
    }
    if !found {
        return Err(tf("strong.not_found", &[("number", &number)]));
    }
    Ok(())
}

