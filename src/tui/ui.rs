//! Dibujo de la TUI.

use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use super::app::{Align, App, HighlightMenu, Mode, Overlay, Side, ThemePicker};
use super::finder::{self, Finder, Hit};
use super::highlight;
use super::packages::Packages;
use super::text;
use super::theme::{self, Palette};
use crate::i18n::{t, tf};
use crate::sword::books;

const SCROLLOFF: usize = 2;
/// Ancho desde el que se ven las cuatro columnas.
const WIDE: u16 = 110;
/// Ancho desde el que se ve la columna de capítulos y el diccionario al lado.
const MEDIUM: u16 = 72;

pub fn draw(f: &mut Frame, app: &mut App) {
    let [main, status, cmdline] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(1), Constraint::Length(1)]).areas(f.area());
    f.render_widget(Block::new().style(Style::new().bg(theme::current().base).fg(theme::current().fg)), f.area());

    // Cuatro columnas: libros | capítulos | lectura | diccionario. En
    // pantallas estrechas se ocultan las que sobran: libros y capítulos
    // solo aparecen con foco (Ctrl-w h), y el diccionario solo con una
    // entrada abierta (K), debajo del texto si no cabe al lado. En pantallas
    // anchas el diccionario está siempre, salvo que se oculte con `gd`.
    let wide = main.width >= WIDE;
    let medium = main.width >= MEDIUM;
    let side = app.side.is_some() && !app.panes.is_empty();
    let has_strong = app.strong.is_some();
    let show_books = side || (wide && !app.panes.is_empty());
    let show_chapters = side || (medium && !app.panes.is_empty());
    let dict_right = (wide && app.show_dict) || (medium && has_strong);
    let dict_below = !dict_right && has_strong;

    let books_w = if show_books { side_books_width(app) } else { 0 };
    let chap_w = if show_chapters { 8 } else { 0 };
    let dict_w = if dict_right { (main.width / 4).clamp(24.min(main.width), 50) } else { 0 };
    let [books, chapters, center, dict] = Layout::horizontal([
        Constraint::Length(books_w),
        Constraint::Length(chap_w),
        Constraint::Min(20),
        Constraint::Length(dict_w),
    ])
    .areas(main);
    let (reader, dict) = if dict_below {
        let [r, d] = Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(center);
        (r, d)
    } else {
        (center, dict)
    };

    if show_books {
        draw_books(f, app, books, main);
    }
    if show_chapters {
        draw_chapters(f, app, chapters, main);
    }
    draw_panes(f, app, reader, main);
    if dict_right || dict_below {
        draw_strong(f, app, dict, main);
    }
    draw_status(f, app, status);
    draw_cmdline(f, app, cmdline);
    if let Some(menu) = app.highlight_menu() {
        draw_highlight_menu(f, menu, reader);
    }

    match &mut app.overlay {
        Overlay::Packages(p) => draw_packages(f, p, main),
        Overlay::Help { scroll } => draw_help(f, scroll, main),
        Overlay::Finder(fd) => draw_finder(f, fd, main),
        Overlay::Themes(p) => draw_themes(f, p, app.show_strongs, main),
        Overlay::None => {}
    }
}

/// Título de un panel: amarillo con el foco, gris sin él.
fn title(text: String, focused: bool) -> Span<'static> {
    let color = if focused { theme::current().accent } else { theme::current().dim };
    Span::styled(text, Style::new().fg(color).add_modifier(Modifier::BOLD))
}

/// Panel sin borde: un fondo un poco más claro que el de la pantalla y el
/// título en la primera fila. Si hay otro panel a la derecha o debajo
/// (dentro de `bounds`), deja una celda libre para que se vea el fondo de
/// la pantalla entre los dos. Devuelve el área para el contenido.
fn panel(f: &mut Frame, rect: Rect, bounds: Rect, title: Span, bg: Color) -> Rect {
    panel_in(f, theme::current(), rect, bounds, title, bg)
}

/// [`panel`] con los colores de `pal` (la vista previa de los temas).
fn panel_in(f: &mut Frame, pal: &Palette, rect: Rect, bounds: Rect, title: Span, bg: Color) -> Rect {
    let mut r = rect;
    if r.right() < bounds.right() && r.width > 1 {
        r.width -= 1;
    }
    if r.bottom() < bounds.bottom() && r.height > 1 {
        r.height -= 1;
    }
    f.render_widget(Block::new().style(Style::new().bg(bg).fg(pal.fg)), r);
    if r.height == 0 {
        return r;
    }
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(r);
    f.render_widget(Paragraph::new(title), head);
    body
}

fn panel_bg(focused: bool) -> Color {
    if focused { theme::current().panel_focus } else { theme::current().panel }
}

fn draw_panes(f: &mut Frame, app: &mut App, area: Rect, bounds: Rect) {
    if app.panes.is_empty() {
        let inner = panel(f, area, bounds, title(" The Console Word ".into(), false), theme::current().panel);
        let p = Paragraph::new(vec![Line::raw(""), Line::raw(t("tui.install_first"))]).centered();
        f.render_widget(p, inner);
        return;
    }
    let areas = app.layout.rects(area, app.panes.len());
    app.pane_rects = areas.clone();
    let theme = theme::current().text();
    for (i, &rect) in areas.iter().enumerate() {
        let focused = i == app.focus && !app.strong_focus && app.side.is_none();
        let pos = app.pane_pos(i);
        let pane = &app.panes[i];

        // Cada panel lleva su propio fondo, con la versión en el título.
        let mut head = format!(" {} · {} {} ", pane.bible.name(), books::display_name(pane.bible.book(pos)), pos.chapter);
        if !pane.linked && app.panes.len() > 1 {
            head.push_str(&format!("· {} ", t("tui.free")));
        }
        let inner = panel(f, rect, bounds, title(head, focused), panel_bg(focused)).inner(Margin::new(2, 0));

        let height = inner.height as usize;
        if pane.verses.is_empty() {
            let p = Paragraph::new(vec![Line::raw(""), Line::styled(t("tui.no_text"), Style::new().fg(theme::current().dim))])
                .centered();
            f.render_widget(p, inner);
            continue;
        }
        let word = if i == app.focus { pane.word } else { None };
        let marks = app.verse_marks(i, pos);
        let laid = text::layout(&pane.verses, inner.width.saturating_sub(1), app.show_strongs, (pos.verse, word), if i == app.focus { app.selection() } else { None }, &marks, &theme);

        // Que el cursor quede visible (o alineado, tras zz/zt/zb).
        let total = laid.lines.len();
        let cursor = laid.cursor_line;
        let verse_start = laid.starts.iter().find(|s| s.0 == pos.verse).map(|s| s.1).unwrap_or(cursor);
        let so = SCROLLOFF.min(height / 4);
        let pane = &mut app.panes[i];
        if i == app.focus {
            match app.align {
                Some(Align::Center) => pane.scroll = verse_start.saturating_sub(height / 3),
                Some(Align::Top) => pane.scroll = verse_start.saturating_sub(so.min(1)),
                Some(Align::Bottom) => pane.scroll = (cursor + 1).saturating_sub(height),
                None => {
                    if cursor < pane.scroll + so {
                        pane.scroll = cursor.saturating_sub(so);
                    } else if cursor + so >= pane.scroll + height {
                        pane.scroll = (cursor + so + 1).saturating_sub(height);
                    }
                }
            }
        } else if app.align.is_some() || verse_start < pane.scroll || verse_start >= pane.scroll + height {
            // Los otros paneles siguen al versículo actual.
            pane.scroll = verse_start.saturating_sub(height / 3);
        }
        pane.scroll = pane.scroll.min(total.saturating_sub(1));

        let visible: Vec<Line> = laid.lines.into_iter().skip(pane.scroll).take(height).collect();
        f.render_widget(Paragraph::new(visible), inner);

        if i == app.focus {
            app.view_height = height;
            app.starts = laid.starts;
            app.cursor_line = cursor;
        }
    }
    app.align = None;
}

/// Ancho de la columna de libros: el nombre más largo más el margen.
fn side_books_width(app: &App) -> u16 {
    let Some(b) = app.main() else { return 0 };
    let w = b.sys.books.iter().map(|b| books::display_name(b).width()).max().unwrap_or(10);
    (w as u16 + 4).min(24)
}

/// Lista con la fila `sel` resaltada, desplazada para que se vea.
#[allow(clippy::too_many_arguments)]
fn draw_list(f: &mut Frame, area: Rect, bounds: Rect, name: &str, items: Vec<String>, sel: usize, current: Option<usize>, focused: bool) {
    let inner = panel(f, area, bounds, title(format!(" {name} "), focused), panel_bg(focused));
    let height = inner.height as usize;
    if height == 0 {
        return;
    }
    let top = sel.saturating_sub(height / 2).min(items.len().saturating_sub(height));
    let lines: Vec<Line> = items
        .into_iter()
        .enumerate()
        .skip(top)
        .take(height)
        .map(|(i, name)| {
            let mut style = Style::new();
            if Some(i) == current {
                style = style.fg(theme::current().accent).add_modifier(Modifier::BOLD);
            }
            if i == sel {
                style = style.bg(if focused { theme::current().sel } else { theme::current().sel_dim });
            }
            Line::styled(format!(" {name:<w$}", w = inner.width.saturating_sub(1) as usize), style)
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_books(f: &mut Frame, app: &App, area: Rect, bounds: Rect) {
    let Some(b) = app.main() else { return };
    let focused = app.side.is_some();
    let names = b.sys.books.iter().map(books::display_name).collect();
    let sel = if focused { app.side_book } else { app.pos.book };
    draw_list(f, area, bounds, &t("side.books"), names, sel, Some(app.pos.book), app.side == Some(Side::Books));
}

fn draw_chapters(f: &mut Frame, app: &App, area: Rect, bounds: Rect) {
    let focused = app.side.is_some();
    let (book, sel) = if focused { (app.side_book, app.side_chapter) } else { (app.pos.book, app.pos.chapter) };
    let n = if focused {
        app.side_chapters()
    } else {
        app.main().map(|b| b.book(app.pos).chapters()).unwrap_or(1)
    };
    let items = (1..=n).map(|c| c.to_string()).collect();
    let current = (book == app.pos.book).then(|| app.pos.chapter as usize - 1);
    draw_list(f, area, bounds, &t("side.chapters"), items, sel as usize - 1, current, app.side == Some(Side::Chapters));
}

fn draw_strong(f: &mut Frame, app: &mut App, area: Rect, bounds: Rect) {
    let Some(view) = &mut app.strong else {
        let inner = panel(f, area, bounds, title(format!(" {} ", t("side.dict")), false), theme::current().panel).inner(Margin::new(1, 0));
        let p = Paragraph::new(vec![Line::raw(""), Line::styled(t("side.dict_empty"), Style::new().fg(theme::current().dim))])
            .wrap(Wrap { trim: true })
            .centered();
        f.render_widget(p, inner);
        return;
    };
    let focused = app.strong_focus;
    let inner = panel(f, area, bounds, title(format!(" Strong · {} ", view.title), focused), panel_bg(focused)).inner(Margin::new(1, 0));
    let lines: Vec<Line> = view
        .body
        .lines()
        .map(|l| {
            if l.starts_with("── ") {
                Line::styled(l.to_string(), Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD))
            } else {
                Line::raw(l.to_string())
            }
        })
        .collect();
    let width = inner.width.max(1) as usize;
    let total: usize = lines.iter().map(|l| l.width().div_ceil(width).max(1)).sum();
    let p = Paragraph::new(lines).wrap(Wrap { trim: false });
    view.scroll = view.scroll.min(total.saturating_sub(inner.height as usize));
    f.render_widget(p.scroll((view.scroll as u16, 0)), inner);
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let (mode, color) = match (&app.mode, &app.overlay) {
        (Mode::Command(_), _) => (t("mode.command"), Color::Blue),
        (Mode::Search { .. }, _) => (t("mode.search"), Color::Magenta),
        (_, Overlay::Packages(_)) => (t("mode.packages"), Color::Green),
        (_, Overlay::Help { .. }) => (t("mode.help"), Color::Cyan),
        (_, Overlay::Finder(_)) => (t("mode.finder"), Color::Magenta),
        (_, Overlay::Themes(_)) => (t("mode.themes"), theme::current().accent),
        _ if app.visual.is_some() => (t("mode.visual"), Color::Magenta),
        _ if app.strong_focus => ("STRONG".to_string(), Color::Yellow),
        _ if app.side == Some(Side::Books) => (t("mode.books"), Color::Cyan),
        _ if app.side == Some(Side::Chapters) => (t("mode.chapters"), Color::Cyan),
        _ => (t("mode.normal"), theme::current().accent),
    };
    let mut left = vec![
        Span::styled(format!(" {mode} "), Style::new().fg(Color::Black).bg(color).add_modifier(Modifier::BOLD)),
        Span::raw(" "),
        Span::styled(app.reference(), Style::new().add_modifier(Modifier::BOLD)),
    ];
    let names: Vec<String> = app.panes.iter().map(|p| p.bible.name().to_string()).collect();
    if !names.is_empty() {
        left.push(Span::styled(format!("  {}", names.join(" │ ")), Style::new().fg(theme::current().dim)));
    }
    let strong = if app.show_strongs { "Strong ✓" } else { "Strong ✗" };
    let right = format!("{}  {}  {}  ", app.pending_label(), strong, crate::i18n::lang().code());
    let bar = Style::new().bg(theme::current().bar);
    f.render_widget(Paragraph::new(Line::from(left)).style(bar), area);
    f.render_widget(Paragraph::new(right).right_aligned().style(bar.fg(Color::Gray)), area);
}

fn draw_cmdline(f: &mut Frame, app: &App, area: Rect) {
    match &app.mode {
        Mode::Command(buf) => {
            f.render_widget(Paragraph::new(format!(":{buf}")), area);
            f.set_cursor_position((area.x + 1 + buf.width() as u16, area.y));
        }
        Mode::Search { forward, text } => {
            let c = if *forward { '/' } else { '?' };
            f.render_widget(Paragraph::new(format!("{c}{text}")), area);
            f.set_cursor_position((area.x + 1 + text.width() as u16, area.y));
        }
        Mode::Normal => {
            if let Some((msg, err)) = &app.message {
                let style = if *err { Style::new().fg(Color::Red) } else { Style::new() };
                f.render_widget(Paragraph::new(Span::styled(msg.clone(), style)), area);
            } else {
                let hint = Span::styled(t("tui.hint"), Style::new().fg(theme::current().dim));
                f.render_widget(Paragraph::new(hint), area);
            }
        }
    }
}

/// El cuadro de `r`: cada color con su número, pintado como se verá.
fn draw_highlight_menu(f: &mut Frame, menu: HighlightMenu, area: Rect) {
    let HighlightMenu { verses: n, common, user } = menu;
    let pal = theme::current();
    let key = Style::new().fg(pal.accent).add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(pal.dim);
    let mut lines = vec![Line::raw("")];
    for (i, m) in highlight::MARKS.iter().enumerate() {
        let name = format!(" {:<10}", m.name());
        let mut row = vec![
            Span::styled(format!("  {} ", i + 1), key),
            Span::styled(name, Style::new().fg(pal.fg).patch(pal.hl.style(*m, user))),
        ];
        if common == Some(*m) {
            // Ya lo tienen: pulsarlo lo quita.
            row.push(Span::styled(format!(" ✓ {}", t("hl.remove")), dim));
        }
        lines.push(Line::from(row));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![Span::styled("  x ", key), Span::styled(format!(" {}", t("hl.remove")), dim)]));
    lines.push(Line::from(vec![Span::styled("  Esc", key), Span::styled(format!(" {}", t("hl.cancel")), dim)]));

    let head = format!(" {} ", tf("hl.title", &[("n", &n)]));
    let w = (head.width() as u16 + 2).max(28).min(area.width);
    let h = (lines.len() as u16 + 1).min(area.height);
    // Abajo a la derecha del texto, como una ventanita de vim.
    let rect = Rect {
        x: area.right().saturating_sub(w + 2).max(area.x),
        y: area.bottom().saturating_sub(h + 1).max(area.y),
        width: w,
        height: h,
    };
    f.render_widget(Clear, rect);
    let inner = panel(f, rect, rect, title(head, true), pal.overlay);
    f.render_widget(Paragraph::new(lines), inner);
}

fn centered(area: Rect, w_pct: u16, h_pct: u16) -> Rect {
    let w = (area.width * w_pct / 100).max(40.min(area.width));
    let h = (area.height * h_pct / 100).max(10.min(area.height));
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b => format!("{} KB", b >> 10),
    }
}

fn draw_packages(f: &mut Frame, p: &mut Packages, area: Rect) {
    let rect = centered(area, 94, 90);
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("pkg.title")), Style::new().fg(Color::Green).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, theme::current().overlay).inner(Margin::new(1, 0));
    let [filters, table_area, details, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(inner);

    let filter_text = if p.typing { format!("{}▏", p.filter) } else { p.filter.clone() };
    let line = Line::from(vec![
        Span::styled(format!("{}: ", t("pkg.type")), Style::new().fg(theme::current().dim)),
        Span::raw(p.kind.label()),
        Span::styled(format!("   {}: ", t("col.strong")), Style::new().fg(theme::current().dim)),
        Span::raw(if p.only_strongs { t("pkg.strong_only") } else { t("pkg.all") }),
        Span::styled(format!("   {}: ", t("pkg.filter")), Style::new().fg(theme::current().dim)),
        Span::styled(filter_text, if p.typing { Style::new().fg(theme::current().accent) } else { Style::new() }),
        Span::styled(
            format!("   {}/{}", p.shown.len(), p.total()),
            Style::new().fg(theme::current().dim),
        ),
    ]);
    f.render_widget(Paragraph::new(line), filters);

    let header = Row::new(
        ["", &t("col.module"), &t("col.lang"), &t("col.strong"), &t("col.size"), &t("col.license"), &t("col.description")]
            .map(|h| Cell::from(h.to_string())),
    )
    .style(Style::new().add_modifier(Modifier::BOLD).fg(Color::Gray));
    let rows: Vec<Row> = (0..p.shown.len())
        .filter_map(|i| p.entry(i))
        .map(|e| {
            let c = &e.conf;
            let mark = if p.installed.contains(&c.name.to_lowercase()) { "●" } else { " " };
            let strong = match (c.strong_dict(), c.has_strongs()) {
                (Some('H'), _) => t("strong.dict_h"),
                (Some(_), _) => t("strong.dict_g"),
                (None, true) => "✓".to_string(),
                (None, false) => "".to_string(),
            };
            Row::new(vec![
                Cell::from(mark).style(Style::new().fg(Color::Green)),
                Cell::from(c.name.clone()),
                Cell::from(c.lang().to_string()),
                Cell::from(strong).style(Style::new().fg(Color::Green)),
                Cell::from(c.install_size().map(human_size).unwrap_or_default()),
                Cell::from(c.license().to_string()),
                Cell::from(c.description(crate::i18n::lang().code())),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(1),
            Constraint::Length(18),
            Constraint::Length(7),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(16),
            Constraint::Min(10),
        ],
    )
    .header(header)
    .row_highlight_style(Style::new().bg(theme::current().sel).add_modifier(Modifier::BOLD));
    let mut state = TableState::default().with_selected(Some(p.selected)).with_offset(p.scroll);
    f.render_stateful_widget(table, table_area, &mut state);
    p.scroll = state.offset();

    let detail = match p.entry(p.selected) {
        Some(e) => {
            let c = &e.conf;
            vec![
                Line::from(vec![
                    Span::styled(c.name.clone(), Style::new().add_modifier(Modifier::BOLD)),
                    Span::styled(format!("  · {} · {} · v{}", e.repo.name, c.license(), c.version()), Style::new().fg(theme::current().dim)),
                ]),
                Line::raw(c.description(crate::i18n::lang().code())),
            ]
        }
        None => vec![Line::raw(t("search.none"))],
    };
    f.render_widget(Paragraph::new(detail).wrap(Wrap { trim: true }), details);

    let keys_line = match &p.busy {
        Some(b) => Line::styled(format!("⟳ {b}"), Style::new().fg(theme::current().accent)),
        None => Line::styled(t("pkg.keys"), Style::new().fg(theme::current().dim)),
    };
    f.render_widget(Paragraph::new(keys_line), keys);
}

/// (teclas, clave de traducción)
const HELP: &[(&str, &str)] = &[
    ("j k", "help.jk"),
    ("w b  W B", "help.wb"),
    ("{ }", "help.chapter"),
    ("[[ ]]", "help.book"),
    ("gg G  12G", "help.gg"),
    ("^d ^u ^f ^b", "help.page"),
    ("^e ^y", "help.scroll"),
    ("H M L", "help.hml"),
    ("zz zt zb", "help.zz"),
    (":Jn 3:16  :16", "help.goto"),
    ("?  F1", "help.help"),
    ("/  n N", "help.search"),
    (":find TEXTO", "help.find"),
    ("v V  y  Y", "help.visual"),
    ("r1-5  ra rz rv rn ru  rx", "help.highlight"),
    (":hl COLOR  :hl user #RRGGBB", "help.hl_cmd"),
    ("K", "help.k"),
    ("gd  :set nodict", "help.dict"),
    ("s", "help.s"),
    ("^h ^j ^k ^l", "help.move"),
    ("^w v/s  ^w q  ^w o", "help.window"),
    ("^w b  :set nosync", "help.sync"),
    (":v MOD  gv", "help.version"),
    ("m{a-z}  '{a-z}  ''", "help.marks"),
    ("^o ^i", "help.jumps"),
    ("gp", "help.gp"),
    (":tema  :tema NOMBRE", "help.theme"),
    (":strong G26", "help.strong"),
    (":set strongs", "help.set"),
    ("q  :q", "help.q"),
];

/// Resultados de `:find`: consulta, estado y una línea por versículo, con
/// las coincidencias en otro color y en negrilla.
fn draw_finder(f: &mut Frame, fd: &mut Finder, area: Rect) {
    let rect = centered(area, 90, 85);
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("finder.title")), Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, theme::current().overlay).inner(Margin::new(1, 0));
    let [qline, status, list] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(1)]).areas(inner);

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("/ ", Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            Span::raw(fd.query.clone()),
        ])),
        qline,
    );
    if fd.typing {
        f.set_cursor_position((qline.x + 2 + fd.query.width() as u16, qline.y));
    }

    let status_text = if !fd.searched {
        t("finder.start")
    } else if fd.hits.is_empty() {
        tf("finder.none", &[("text", &fd.query)])
    } else {
        let mut s = tf("finder.count", &[("n", &fd.hits.len())]);
        if fd.truncated {
            s.push_str(&format!("  {}", tf("finder.truncated", &[("n", &finder::LIMIT)])));
        }
        s.push_str(&format!("  ·  {}", t("finder.hint")));
        s
    };
    f.render_widget(Paragraph::new(Line::styled(status_text, Style::new().fg(theme::current().dim))), status);

    let h = list.height as usize;
    if fd.selected < fd.scroll {
        fd.scroll = fd.selected;
    }
    if h > 0 && fd.selected >= fd.scroll + h {
        fd.scroll = fd.selected + 1 - h;
    }
    let label_w = fd.hits.iter().map(|h| h.label.width()).max().unwrap_or(0);
    let avail = (list.width as usize).saturating_sub(label_w + 2).max(10);
    let lines: Vec<Line> = fd
        .hits
        .iter()
        .enumerate()
        .skip(fd.scroll)
        .take(h)
        .map(|(i, hit)| {
            let line = finder_line(hit, label_w, avail);
            if i == fd.selected {
                line.style(Style::new().bg(theme::current().sel))
            } else {
                line
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines), list);
}

/// Una línea de resultado: referencia y un trozo del versículo alrededor de
/// la primera coincidencia.
fn finder_line(hit: &Hit, label_w: usize, avail: usize) -> Line<'static> {
    let chars: Vec<char> = hit.plain.chars().collect();
    let first = hit.marks.first().map(|m| m.0).unwrap_or(0);
    let mut start = first.saturating_sub(avail / 3);
    let mut end = (start + avail).min(chars.len());
    if end == chars.len() && end > avail {
        start = end - avail;
    }
    end = end.min(chars.len());
    let lead = start > 0;
    let trail = end < chars.len();
    let (cs, ce) = (start + lead as usize, end - trail as usize);

    let hl = Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD);
    let mut spans = vec![Span::styled(
        format!("{}{}  ", hit.label, " ".repeat(label_w - hit.label.width())),
        Style::new().fg(theme::current().accent),
    )];
    if lead {
        spans.push(Span::styled("…", Style::new().fg(theme::current().dim)));
    }
    let mut buf = String::new();
    let mut cur = false;
    for i in cs..ce {
        let marked = hit.marks.iter().any(|&(a, b)| i >= a && i < b);
        if marked != cur && !buf.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut buf), if cur { hl } else { Style::new() }));
        }
        cur = marked;
        buf.push(chars[i]);
    }
    if !buf.is_empty() {
        spans.push(Span::styled(buf, if cur { hl } else { Style::new() }));
    }
    if trail {
        spans.push(Span::styled("…", Style::new().fg(theme::current().dim)));
    }
    Line::from(spans)
}

fn draw_help(f: &mut Frame, scroll: &mut usize, area: Rect) {
    let rect = centered(area, 70, 85);
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("help.title")), Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, theme::current().overlay);
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(k, d)| {
            Line::from(vec![
                Span::styled(format!("  {k:<28}"), Style::new().fg(theme::current().accent)),
                Span::raw(t(d)),
            ])
        })
        .chain([Line::raw(""), Line::styled(format!("  {}", tf("help.close", &[])), Style::new().fg(theme::current().dim))])
        .collect();
    *scroll = (*scroll).min(lines.len().saturating_sub(inner.height as usize));
    f.render_widget(Paragraph::new(lines).scroll((*scroll as u16, 0)), inner);
}

/// Cuadro de temas: a la izquierda los nombres, cada uno con sus colores;
/// a la derecha, sobre negro, cómo se ve Jeremías 9:23 con el tema marcado.
fn draw_themes(f: &mut Frame, p: &ThemePicker, show_strongs: bool, area: Rect) {
    let cur = theme::current();
    let n = theme::THEMES.len() as u16;
    let w = 86.min(area.width);
    let h = (n * 2 + 5).max(14).min(area.height);
    let rect = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("theme.title")), Style::new().fg(cur.accent).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, cur.overlay).inner(Margin::new(1, 0));
    let [body, keys] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(inner);
    let [list, _, preview] =
        Layout::horizontal([Constraint::Length(26), Constraint::Length(1), Constraint::Min(20)]).areas(body);

    // Una fila por tema, separadas por una línea: el nombre con el acento
    // del tema sobre su fondo de panel, y muestras de sus colores de texto.
    for (i, pal) in theme::THEMES.iter().enumerate() {
        let y = list.y + 1 + i as u16 * 2;
        if y >= list.bottom() {
            break;
        }
        let row = Rect { y, height: 1, ..list };
        let sel = i == p.selected;
        let mut name = Style::new().fg(pal.accent);
        if sel {
            name = name.add_modifier(Modifier::BOLD);
        }
        let line = Line::from(vec![
            Span::styled(if sel { "▌ " } else { "  " }, Style::new().fg(pal.accent)),
            Span::styled(pal.name(), name),
            Span::styled(if i == theme::index() { " ✓" } else { "" }, Style::new().fg(pal.fg)),
        ]);
        let bg = Style::new().bg(if sel { pal.sel } else { pal.panel });
        f.render_widget(Paragraph::new(line).style(bg), row);
        let swatch = Line::from(
            [pal.heading, pal.jesus, pal.strong, pal.dim]
                .map(|c| Span::styled("● ", Style::new().fg(c)))
                .to_vec(),
        );
        f.render_widget(Paragraph::new(swatch).right_aligned(), row);
    }

    draw_theme_preview(f, &theme::THEMES[p.selected], p, show_strongs, preview);
    f.render_widget(Paragraph::new(Line::styled(t("theme.hint"), Style::new().fg(cur.dim))), keys);
}

/// Una pantalla en miniatura con los colores de `pal`: un panel con foco
/// con el versículo de muestra y la barra de estado.
fn draw_theme_preview(f: &mut Frame, pal: &Palette, p: &ThemePicker, show_strongs: bool, area: Rect) {
    f.render_widget(Block::new().style(Style::new().bg(Color::Rgb(0, 0, 0))), area);
    let screen = area.inner(Margin::new(2, 1));
    f.render_widget(Block::new().style(Style::new().bg(pal.base).fg(pal.fg)), screen);
    let [body, bar] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(screen);
    let rect = body.inner(Margin::new(1, 1));
    let head = Span::styled(p.label.clone(), Style::new().fg(pal.accent).add_modifier(Modifier::BOLD));
    let inner = panel_in(f, pal, rect, rect, head, pal.panel_focus).inner(Margin::new(2, 0));
    let laid = text::layout(&p.sample, inner.width.saturating_sub(1), show_strongs, (23, Some(4)), None, &Default::default(), &pal.text());
    let lines: Vec<Line> = std::iter::once(Line::raw("")).chain(laid.lines).collect();
    f.render_widget(Paragraph::new(lines), inner);

    let status = Line::from(vec![
        Span::styled(
            format!(" {} ", t("mode.normal")),
            Style::new().fg(Color::Black).bg(pal.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {}", p.reference), Style::new().fg(pal.fg).add_modifier(Modifier::BOLD)),
    ]);
    f.render_widget(Paragraph::new(status).style(Style::new().bg(pal.bar)), bar);
}
