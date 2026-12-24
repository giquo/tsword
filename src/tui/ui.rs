//! Dibujo de la TUI.

use super::app::settings::Row as Setting;
use super::links::{self, Link};
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use super::app::{Align, App, HighlightMenu, Mode, Overlay, PaneView, ThemePicker};
use super::finder::{self, Finder, Hit, Index};
use super::help::{self, Help};
use super::highlight;
use super::packages::{Packages, Typing};
use super::picker::{Kind, Picker};
use super::state::DictPos;
use super::text;
use super::theme::{self, Palette};
use crate::i18n::{t, tf};
use crate::sword::books;

const SCROLLOFF: usize = 2;
/// Alto de ventana desde el que se ve el título del programa.
const TITLE_FROM: u16 = 16;
/// Ancho desde el que el diccionario está siempre a la vista.
const WIDE: u16 = 110;
/// Ancho desde el que el diccionario cabe al lado.
const MEDIUM: u16 = 72;

pub fn draw(f: &mut Frame, app: &mut App) {
    // Arriba, el título; en ventanas muy bajas se deja el sitio al texto.
    let title_h = if f.area().height >= TITLE_FROM { 2 } else { 0 };
    let [header, main, status, cmdline] = Layout::vertical([
        Constraint::Length(title_h),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Block::new().style(Style::new().bg(theme::current().base).fg(theme::current().fg)), f.area());

    draw_header(f, header);

    // Los paneles de lectura y el diccionario, que va donde diga
    // `:set dict=…`. A los lados, en pantallas anchas está siempre (salvo que
    // se oculte con `gd`); en las medianas solo con una entrada abierta (K)
    // y en las estrechas pasa abajo.
    let wide = main.width >= WIDE;
    let medium = main.width >= MEDIUM;
    let has_strong = app.strong.is_some();
    let side = app.dict_pos != DictPos::Bottom;
    let beside = side && ((wide && app.show_dict) || (medium && has_strong));
    let below = !beside && (has_strong || (!side && app.show_dict));
    app.dict_at = if beside { app.dict_pos } else { DictPos::Bottom };

    let dict_w = if beside { (main.width / 4).clamp(24.min(main.width), 50) } else { 0 };
    let (reader, dict) = if below {
        // Sin entrada abierta basta con poco alto.
        let share = if has_strong { 40 } else { 20 };
        let [r, d] = Layout::vertical([Constraint::Percentage(100 - share), Constraint::Percentage(share)]).areas(main);
        (r, d)
    } else if app.dict_pos == DictPos::Left {
        let [d, r] = Layout::horizontal([Constraint::Length(dict_w), Constraint::Min(20)]).areas(main);
        (r, d)
    } else {
        let [r, d] = Layout::horizontal([Constraint::Min(20), Constraint::Length(dict_w)]).areas(main);
        (r, d)
    };

    app.views.clear();
    app.dict_rect = Rect::default();
    draw_panes(f, app, reader, main);
    if beside || below {
        app.dict_rect = dict;
        draw_strong(f, app, dict, main);
    }
    draw_status(f, app, status);
    draw_cmdline(f, app, cmdline);
    // Con un diálogo abierto, lo de detrás se apaga. Los desplegables de los
    // selectores no cuentan: se usan mirando el panel.
    let menu = app.highlight_menu();
    if menu.is_some() || !matches!(app.overlay, Overlay::None | Overlay::Picker(_)) {
        dim(f, main);
    }
    if let Some(menu) = menu {
        draw_highlight_menu(f, menu, reader);
    }

    match &mut app.overlay {
        Overlay::Packages(p) => draw_packages(f, p, main),
        Overlay::Help(h) => draw_help(f, h, main),
        Overlay::About => draw_about(f, app.newer_version(), main),
        Overlay::Finder(fd) => draw_finder(f, fd, main),
        Overlay::Picker(p) => draw_picker(f, p, app.selector_rects[p.kind as usize], main),
        Overlay::Themes(p) => draw_themes(f, p, app.show_strongs, main),
        Overlay::Settings(_) => {}
        Overlay::None => {}
    }
    draw_settings(f, app, main);
    draw_completion(f, app, main);
}

/// El título: dos líneas sobre negro, con el nombre y la versión en la
/// primera.
fn draw_header(f: &mut Frame, area: Rect) {
    if area.height == 0 {
        return;
    }
    let name = Line::from(vec![
        Span::styled("tSword", Style::new().fg(theme::current().accent).add_modifier(Modifier::BOLD)),
        Span::styled(concat!("  ", env!("CARGO_PKG_VERSION")), Style::new().fg(theme::current().dim)),
    ]);
    let p = Paragraph::new(vec![name]).centered().style(Style::new().bg(Color::Rgb(0, 0, 0)));
    f.render_widget(p, area);
}

/// Cuánto brillo le queda a lo que está detrás de un diálogo (de 100).
const BACKDROP: u16 = 45;

/// Oscurece lo ya dibujado en `area`. Los colores RGB se mezclan con negro;
/// los de la paleta de la terminal no se pueden mezclar y van en tenue.
fn dim(f: &mut Frame, area: Rect) {
    let shade = |c: Color| match c {
        Color::Rgb(r, g, b) => {
            let s = |v: u8| (u16::from(v) * BACKDROP / 100) as u8;
            Color::Rgb(s(r), s(g), s(b))
        }
        other => other,
    };
    let buf = f.buffer_mut();
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            if !matches!(cell.fg, Color::Rgb(..)) {
                cell.modifier.insert(Modifier::DIM);
            }
            cell.fg = shade(cell.fg);
            cell.bg = shade(cell.bg);
        }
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
fn panel(f: &mut Frame, rect: Rect, bounds: Rect, title: impl Into<Line<'static>>, bg: Color) -> Rect {
    panel_in(f, theme::current(), rect, bounds, title, bg)
}

/// [`panel`] con los colores de `pal` (la vista previa de los temas).
fn panel_in(f: &mut Frame, pal: &Palette, rect: Rect, bounds: Rect, title: impl Into<Line<'static>>, bg: Color) -> Rect {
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
    f.render_widget(Paragraph::new(title.into()), head);
    body
}

fn panel_bg(focused: bool) -> Color {
    if focused { theme::current().panel_focus } else { theme::current().panel }
}

fn draw_panes(f: &mut Frame, app: &mut App, area: Rect, bounds: Rect) {
    if app.panes.is_empty() {
        let inner = panel(f, area, bounds, title(" tSword ".into(), false), theme::current().panel);
        let p = Paragraph::new(vec![Line::raw(""), Line::raw(t("tui.install_first"))]).centered();
        f.render_widget(p, inner);
        return;
    }
    let areas = app.layout.rects(area, app.panes.len());
    app.pane_rects = areas.clone();
    let theme = theme::current().text();
    for (i, &rect) in areas.iter().enumerate() {
        let focused = i == app.focus && !app.strong_focus;
        let pos = app.pane_pos(i);
        let pane = &app.panes[i];

        // Cada panel lleva su propio fondo y, arriba, sus selectores de
        // versión, libro y capítulo.
        let open = match &app.overlay {
            Overlay::Picker(p) if i == app.focus => Some(p.kind as usize),
            _ => None,
        };
        let chips = [
            pane.bible.name().to_string(),
            books::display_name(pane.bible.book(pos)),
            pos.chapter.to_string(),
        ];
        let mut head = Vec::new();
        let mut x = rect.x;
        let mut view = PaneView::default();
        for (k, chip) in chips.into_iter().enumerate() {
            let chip = format!(" {chip} ▾ ");
            let width = chip.width() as u16;
            view.chips[k] = Rect { x, y: rect.y, width, height: 1 }.intersection(rect);
            if i == app.focus {
                app.selector_rects[k] = Rect { x, y: rect.y, width, height: 1 };
            }
            x = x.saturating_add(width);
            let mut span = title(chip, focused);
            if open == Some(k) {
                span.style = span.style.bg(theme::current().sel);
            }
            head.push(span);
        }
        if !pane.linked && app.panes.len() > 1 {
            head.push(title(format!(" · {} ", t("tui.free")), focused));
        }
        let inner = panel(f, rect, bounds, Line::from(head), panel_bg(focused)).inner(Margin::new(2, 0));

        let height = inner.height as usize;
        if pane.verses.is_empty() {
            let p = Paragraph::new(vec![Line::raw(""), Line::styled(t("tui.no_text"), Style::new().fg(theme::current().dim))])
                .centered();
            f.render_widget(p, inner);
            app.views.push(view);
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
        view.body = inner;
        view.scroll = pane.scroll;
        view.starts = laid.starts.clone();
        view.words = laid.words;
        app.views.push(view);

        if i == app.focus {
            app.view_height = height;
            app.starts = laid.starts;
            app.cursor_line = cursor;
        }
    }
    app.align = None;
}

/// El desplegable de un selector, justo debajo de su botón.
fn draw_picker(f: &mut Frame, p: &mut Picker, anchor: Rect, area: Rect) {
    let pal = theme::current();
    let grid = p.kind == Kind::Chapter;
    let labels = p.items.iter().map(|i| i.label.width()).max().unwrap_or(0);
    let (width, rows) = if grid {
        (6 * 5 + 2, p.matches.len().div_ceil(6))
    } else {
        (labels.max(16) + 6, p.matches.len())
    };
    let width = (width as u16).min(area.width);
    let y = anchor.y + 1;
    // Las filas, la línea del filtro y el margen de abajo.
    let height = (rows.max(1) as u16 + 2).min(area.bottom().saturating_sub(y));
    let x = anchor.x.min(area.right().saturating_sub(width));
    let rect = Rect { x, y, width, height };
    f.render_widget(Clear, rect);
    f.render_widget(Block::new().style(Style::new().bg(pal.overlay).fg(pal.fg)), rect);
    p.area = rect;
    p.body = Rect::default();
    if height < 2 {
        return;
    }
    let [query, body, _] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(rect);
    let body = body.inner(Margin::new(1, 0));
    p.body = body;
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" / ", Style::new().fg(pal.accent).add_modifier(Modifier::BOLD)),
            Span::raw(p.query.clone()),
        ])),
        query,
    );
    f.set_cursor_position((query.x + 3 + p.query.width() as u16, query.y));

    let style = |i: usize| {
        let mut s = Style::new();
        if i == p.current {
            s = s.fg(pal.accent).add_modifier(Modifier::BOLD);
        }
        s
    };
    if grid {
        p.columns = (body.width as usize / 5).max(1);
        let row = p.selected / p.columns;
        let visible = body.height.max(1) as usize;
        p.offset = p.offset.min(row).max((row + 1).saturating_sub(visible));
        let lines: Vec<Line> = p
            .matches
            .chunks(p.columns)
            .enumerate()
            .skip(p.offset)
            .take(visible)
            .map(|(r, chunk)| {
                let cells = chunk.iter().enumerate().map(|(c, &i)| {
                    let mut s = style(i);
                    if r * p.columns + c == p.selected {
                        s = s.bg(pal.sel);
                    }
                    Span::styled(format!(" {:>3} ", p.items[i].label), s)
                });
                Line::from(cells.collect::<Vec<_>>())
            })
            .collect();
        f.render_widget(Paragraph::new(lines), body);
    } else {
        p.columns = 1;
        let items: Vec<ListItem> =
            p.matches.iter().map(|&i| ListItem::new(p.items[i].label.clone()).style(style(i))).collect();
        let list = List::new(items).highlight_style(Style::new().bg(pal.sel)).highlight_symbol("▌ ");
        let mut state = ListState::default().with_offset(p.offset).with_selected(Some(p.selected));
        f.render_stateful_widget(list, body, &mut state);
        p.offset = state.offset();
    }
}

/// El menú de `Tab`, encima de la línea de comandos.
fn draw_completion(f: &mut Frame, app: &App, area: Rect) {
    let Some(c) = &app.completion else { return };
    let pal = theme::current();
    let width = (c.labels.iter().map(|i| i.width()).max().unwrap_or(0).max(12) as u16 + 4).min(area.width);
    let height = (c.labels.len() as u16).min(area.height);
    let rect = Rect { x: area.x, y: area.bottom() - height, width, height };
    f.render_widget(Clear, rect);
    let items: Vec<ListItem> = c.labels.iter().map(|i| ListItem::new(i.clone())).collect();
    let list = List::new(items)
        .style(Style::new().bg(pal.overlay).fg(pal.fg))
        .highlight_style(Style::new().bg(pal.sel))
        .highlight_symbol("▌ ");
    let mut state = ListState::default().with_selected(Some(c.selected));
    f.render_stateful_widget(list, rect, &mut state);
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
    // De dónde se vino, si se llegó por una referencia.
    let from = view.back.last().map(|v| format!(" ← {}", v.numbers.join(" "))).unwrap_or_default();
    let head = format!(" Strong · {}{from} ", view.title);
    let inner = panel(f, area, bounds, title(head, focused), panel_bg(focused)).inner(Margin::new(1, 0));
    let width = inner.width.max(1) as usize;
    let mut lines = Vec::new();
    view.links.clear();
    for l in view.body.lines() {
        let header = l.starts_with("── ");
        // Las referencias a la propia entrada no llevan a ninguna parte.
        let mut refs = if header { Vec::new() } else { links::refs(l) };
        refs.retain(|r| !view.numbers.contains(&r.1));
        for row in links::wrap(l, width) {
            let text = &l[row.clone()];
            if header {
                lines.push(Line::styled(text.to_string(), Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)));
                continue;
            }
            let mut spans = Vec::new();
            let mut at = row.start;
            for (r, number) in refs.iter().filter(|r| r.0.start >= row.start && r.0.end <= row.end) {
                let x = l[row.start..r.start].width() as u16;
                let mut style = Style::new().fg(theme::current().accent).add_modifier(Modifier::UNDERLINED);
                if focused && view.selected == Some(view.links.len()) {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                view.links.push(Link { row: lines.len(), x: x..x + l[r.clone()].width() as u16, number: number.clone() });
                spans.push(Span::raw(l[at..r.start].to_string()));
                spans.push(Span::styled(l[r.clone()].to_string(), style));
                at = r.end;
            }
            spans.push(Span::raw(l[at..row.end].to_string()));
            lines.push(Line::from(spans));
        }
    }
    let height = inner.height as usize;
    if std::mem::take(&mut view.reveal)
        && let Some(link) = view.selected.and_then(|i| view.links.get(i))
    {
        if link.row < view.scroll {
            view.scroll = link.row;
        } else if link.row >= view.scroll + height {
            view.scroll = link.row + 1 - height;
        }
    }
    view.scroll = view.scroll.min(lines.len().saturating_sub(height));
    app.dict_body = inner;
    f.render_widget(Paragraph::new(lines).scroll((view.scroll as u16, 0)), inner);
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let (mode, color) = match (&app.mode, &app.overlay) {
        (Mode::Command(_), _) => (t("mode.command"), Color::Blue),
        (_, Overlay::Packages(_)) => (t("mode.packages"), Color::Green),
        (_, Overlay::Help(_) | Overlay::About) => (t("mode.help"), Color::Cyan),
        (_, Overlay::Finder(_)) => (t("mode.finder"), Color::Magenta),
        (_, Overlay::Picker(_)) => (t("mode.select"), Color::Cyan),
        (_, Overlay::Themes(_)) => (t("mode.themes"), theme::current().accent),
        (_, Overlay::Settings(_)) => (t("mode.settings"), theme::current().accent),
        _ if app.visual.is_some() => (t("mode.visual"), Color::Magenta),
        _ if app.strong_focus => ("STRONG".to_string(), Color::Yellow),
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

    let typed = |text: &str, which: Typing, empty: String| {
        if p.typing == Some(which) {
            Span::styled(format!("{text}▏"), Style::new().fg(theme::current().accent))
        } else {
            Span::raw(if text.is_empty() { empty } else { text.to_string() })
        }
    };
    let line = Line::from(vec![
        Span::styled(format!("{}: ", t("pkg.type")), Style::new().fg(theme::current().dim)),
        Span::raw(p.kind.label()),
        Span::styled(format!("   {}: ", t("info.lang")), Style::new().fg(theme::current().dim)),
        typed(&p.lang, Typing::Lang, t("pkg.all")),
        Span::styled(format!("   {}: ", t("col.strong")), Style::new().fg(theme::current().dim)),
        Span::raw(if p.only_strongs { t("pkg.strong_only") } else { t("pkg.all") }),
        Span::styled(format!("   {}: ", t("pkg.filter")), Style::new().fg(theme::current().dim)),
        typed(&p.filter, Typing::Text, String::new()),
        Span::styled(
            format!("   {}/{}", p.shown.len(), p.total()),
            Style::new().fg(theme::current().dim),
        ),
        Span::styled(
            if p.only_installed { format!("   ● {}", t("pkg.only_installed")) } else { String::new() },
            Style::new().fg(Color::Green),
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

/// Diálogo de búsqueda: consulta, versiones, estado y una línea por
/// versículo, con las coincidencias en otro color y en negrilla.
fn draw_finder(f: &mut Frame, fd: &mut Finder, area: Rect) {
    let rect = centered(area, 90, 85);
    f.render_widget(Clear, rect);
    let pal = theme::current();
    let head = Span::styled(format!(" {} ", t("finder.title")), Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, pal.overlay).inner(Margin::new(1, 0));
    // Abajo, a un lado cuántos resultados hay y al otro las teclas; si no
    // caben en una línea, en dos.
    let summary = if fd.index.is_none() {
        tf("finder.indexing", &[("module", &fd.version_name())])
    } else if fd.query.trim().is_empty() {
        t("finder.start")
    } else if finder::strong_query(&fd.query).is_some() && fd.index.as_ref().is_some_and(|i| !i.tagged()) {
        tf("finder.untagged", &[("module", &fd.version_name())])
    } else if fd.hits.is_empty() {
        tf("finder.none", &[("text", &fd.query)])
    } else {
        tf("finder.count", &[("n", &fd.hits.len())])
    };
    let hint = t(if fd.normal { "finder.hint_normal" } else { "finder.hint" });
    let stacked = summary.width() + 2 + hint.width() > usize::from(inner.width);
    // Con un número Strong, bajo las versiones van sus traducciones y los
    // libros donde más sale.
    let [qline, vline, info, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(if fd.stats.is_some() { 4 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(if stacked { 2 } else { 1 }),
    ])
    .areas(inner);

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("/ ", Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            Span::raw(fd.query.clone()),
        ])),
        qline,
    );
    if !fd.normal {
        f.set_cursor_position((qline.x + 2 + fd.query.width() as u16, qline.y));
    }

    // Las versiones en fila; si no caben, se corre hasta ver la elegida.
    let mut spans = Vec::new();
    let (mut x, mut end) = (0, 0);
    for (i, name) in fd.versions.iter().enumerate() {
        let style = if i == fd.version {
            Style::new().fg(Color::Black).bg(Color::Magenta).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(pal.dim)
        };
        let chip = format!(" {name} ");
        x += chip.width();
        if i == fd.version {
            end = x;
        }
        spans.push(Span::styled(chip, style));
    }
    let shift = end.saturating_sub(vline.width as usize) as u16;
    f.render_widget(Paragraph::new(Line::from(spans)).scroll((0, shift)), vline);

    let dim = Style::new().fg(pal.dim);
    if let Some(stats) = &fd.stats {
        let lines = vec![
            Line::raw(""),
            Line::styled(stats.words_line(12), Style::new().fg(pal.accent)),
            Line::styled(tf("strong.most", &[("books", &stats.books_line(6))]), dim),
        ];
        f.render_widget(Paragraph::new(lines), info);
    }
    let [left, right] = if stacked {
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(footer)
    } else {
        Layout::horizontal([Constraint::Min(0), Constraint::Length(hint.width() as u16)]).areas(footer)
    };
    f.render_widget(Paragraph::new(Line::styled(summary, dim)), left);
    f.render_widget(Paragraph::new(Line::styled(hint, dim)).right_aligned(), right);

    // La vista previa al lado si hay ancho; si no, debajo.
    let (list, preview) = if body.width >= 100 {
        let [l, _, p] =
            Layout::horizontal([Constraint::Percentage(55), Constraint::Length(1), Constraint::Min(20)]).areas(body);
        (l, p)
    } else {
        // Una línea separa los resultados de la vista previa.
        let [l, rule, p] =
            Layout::vertical([Constraint::Percentage(55), Constraint::Length(1), Constraint::Min(0)]).areas(body);
        let line = "─".repeat(rule.width as usize);
        f.render_widget(Paragraph::new(Line::styled(line, Style::new().fg(pal.dim))), rule);
        (l, p)
    };
    let h = list.height as usize;
    if fd.selected < fd.scroll {
        fd.scroll = fd.selected;
    }
    if h > 0 && fd.selected >= fd.scroll + h {
        fd.scroll = fd.selected + 1 - h;
    }
    let Some(index) = &fd.index else { return };
    // Solo se preparan los resultados que se ven.
    let visible: Vec<Hit> = fd.hits.iter().skip(fd.scroll).take(h).map(|&i| index.hit(i, &fd.query)).collect();
    let label_w = visible.iter().map(|h| h.label.width()).max().unwrap_or(0);
    let avail = (list.width as usize).saturating_sub(label_w + 2).max(10);
    let lines: Vec<Line> = visible
        .iter()
        .enumerate()
        .map(|(i, hit)| {
            let line = finder_line(hit, label_w, avail);
            if fd.scroll + i == fd.selected {
                line.style(Style::new().bg(pal.sel))
            } else {
                line
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines), list);
    if let Some(&i) = fd.hits.get(fd.selected) {
        draw_finder_preview(f, index, i, &fd.query, preview);
    }
}

/// El capítulo alrededor del resultado marcado.
fn draw_finder_preview(f: &mut Frame, index: &Index, hit: u32, query: &str, area: Rect) {
    let pal = theme::current();
    f.render_widget(Block::new().style(Style::new().bg(pal.panel)), area);
    let area = area.inner(Margin::new(1, 0));
    if area.height < 2 || area.width < 10 {
        return;
    }
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);
    let title = Span::styled(index.label(hit), Style::new().fg(pal.accent).add_modifier(Modifier::BOLD));
    f.render_widget(Paragraph::new(Line::from(title)), head);

    let mut lines = Vec::new();
    // Líneas que ocupa el versículo marcado.
    let (mut from, mut to) = (0, 0);
    for i in index.chapter_of(hit) {
        let (num, plain) = index.verse(i);
        let base = if i == hit { Style::new().bg(pal.sel) } else { Style::new() };
        if i == hit {
            from = lines.len();
        }
        let prefix = format!("{num} ");
        let marks = index.marks(i, query);
        lines.extend(wrap_marked(&prefix, plain, &marks, body.width as usize).into_iter().map(|l| l.style(base)));
        if i == hit {
            to = lines.len();
        }
    }
    // El versículo centrado, sin dejar hueco al final; si no cabe entero,
    // desde su primera línea.
    let h = body.height as usize;
    let top = from
        .saturating_sub(h.saturating_sub(to - from) / 2)
        .min(lines.len().saturating_sub(h).max(to.saturating_sub(h)))
        .min(from);
    f.render_widget(Paragraph::new(lines.into_iter().skip(top).take(h).collect::<Vec<_>>()), body);
}

/// Parte `plain` en líneas de `width` columnas, por palabras, con las
/// coincidencias resaltadas. `prefix` es el número del versículo.
fn wrap_marked(prefix: &str, plain: &str, marks: &[(usize, usize)], width: usize) -> Vec<Line<'static>> {
    let dim = Style::new().fg(theme::current().dim);
    let hl = Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD);
    let mut lines = Vec::new();
    let mut spans = vec![Span::styled(prefix.to_string(), dim)];
    let mut used = prefix.width();
    let mut at = 0;
    for word in plain.split_inclusive(char::is_whitespace) {
        if used + word.trim_end().width() > width && used > 0 {
            lines.push(Line::from(std::mem::take(&mut spans)));
            used = 0;
        }
        used += word.width();
        // La palabra, en tramos marcados y sin marcar.
        let mut run = String::new();
        let mut cur = false;
        for c in word.chars() {
            let marked = marks.iter().any(|&(a, b)| at >= a && at < b);
            if marked != cur && !run.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut run), if cur { hl } else { Style::new() }));
            }
            cur = marked;
            run.push(c);
            at += 1;
        }
        spans.push(Span::styled(run, if cur { hl } else { Style::new() }));
    }
    lines.push(Line::from(spans));
    lines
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

/// La espada de `:about`.
const SWORD: &str = r"    _  (O)
    \ \//
     \ \
    /// \
   /// \_\
  ///
 ///
|_/  t S w o r d";

/// Cuadro de `:about`: el logo, la versión y la licencia.
fn draw_about(f: &mut Frame, newer: Option<&str>, area: Rect) {
    let pal = theme::current();
    let dim = Style::new().fg(pal.dim);
    let logo = Style::new().fg(pal.accent).add_modifier(Modifier::BOLD);
    let mut text = vec![
        format!("tsword {}", env!("CARGO_PKG_VERSION")),
        t("about.text"),
        tf("about.license", &[("license", &env!("CARGO_PKG_LICENSE"))]),
    ];
    if let Some(version) = newer {
        text.push(tf("update.notice", &[("version", &version)]));
    }
    // La espada entera va centrada como un bloque, sin descuadrar sus líneas.
    let art_w = SWORD.lines().map(|l| l.width()).max().unwrap_or(0);
    let text_w = text.iter().map(|l| l.width()).max().unwrap_or(0);
    let width = (art_w.max(text_w) as u16 + 6).min(area.width);
    let height = (SWORD.lines().count() + text.len() + 5) as u16;
    let height = height.min(area.height);
    let rect = Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("about.title")), logo);
    let inner = panel(f, rect, rect, head, pal.overlay);
    let pad = " ".repeat((inner.width as usize).saturating_sub(art_w) / 2);
    let mut lines = vec![Line::raw("")];
    lines.extend(SWORD.lines().map(|l| Line::styled(format!("{pad}{l}"), logo)));
    lines.push(Line::raw(""));
    lines.extend(text.into_iter().map(|l| Line::raw(l).centered()));
    lines.push(Line::styled(t("about.close"), dim).centered());
    f.render_widget(Paragraph::new(lines), inner);
}

/// El cuadro de ajustes: nombre, valor y el comando que hace lo mismo.
fn draw_settings(f: &mut Frame, app: &mut App, area: Rect) {
    if !matches!(app.overlay, Overlay::Settings(_)) {
        return;
    }
    let rows = app.setting_rows();
    let Overlay::Settings(state) = &mut app.overlay else { return };
    let pal = theme::current();
    let dim = Style::new().fg(pal.dim);
    let hint = t("settings.hint");
    let widest = |w: fn(&Setting) -> &str| rows.iter().map(|r| w(r).width()).max().unwrap_or(0);
    let (label_w, value_w, command_w) = (widest(|r| &r.label), widest(|r| &r.value), widest(|r| &r.command));
    let wanted = (label_w + value_w + command_w + 12).max(hint.width() + 4);
    let width = (wanted as u16).min(area.width);
    let height = (rows.len() as u16 + 5).min(area.height);
    let rect = Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    f.render_widget(Clear, rect);
    let head = Span::styled(format!(" {} ", t("settings.title")), Style::new().fg(pal.accent).add_modifier(Modifier::BOLD));
    let inner = panel(f, rect, rect, head, pal.overlay).inner(Margin::new(1, 0));
    let [_, list, keys] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let visible = usize::from(list.height).max(1);
    state.scroll = state.scroll.min(state.selected).max((state.selected + 1).saturating_sub(visible));
    (state.area, state.list) = (rect, list);
    // En pantallas estrechas sobra el comando.
    let commands = usize::from(list.width) >= label_w + value_w + command_w + 6;
    for (y, (i, row)) in (list.y..list.bottom()).zip(rows.iter().enumerate().skip(state.scroll)) {
        let sel = i == state.selected;
        let line = Rect { y, height: 1, ..list };
        let pad = " ".repeat(label_w.saturating_sub(row.label.width()) + 2);
        let text = Line::from(vec![
            Span::styled(if sel { "▌ " } else { "  " }, Style::new().fg(pal.accent)),
            Span::raw(format!("{}{pad}", row.label)),
            Span::styled(row.value.clone(), Style::new().fg(pal.accent).add_modifier(Modifier::BOLD)),
        ]);
        let style = if sel { Style::new().bg(pal.sel) } else { Style::new() };
        f.render_widget(Paragraph::new(text).style(style), line);
        if commands {
            f.render_widget(Paragraph::new(Span::styled(row.command.clone(), dim)).right_aligned(), line);
        }
    }
    f.render_widget(Paragraph::new(Line::styled(hint, dim)), keys);
}

fn draw_help(f: &mut Frame, h: &mut Help, area: Rect) {
    let pal = theme::current();
    let width = area.width.saturating_sub(4).clamp(40.min(area.width), 100);
    let height = area.height.saturating_sub(2).max(8.min(area.height));
    let rect = Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    f.render_widget(Clear, rect);
    let context = t(help::SECTIONS[h.first].0);
    let head = Span::styled(
        format!(" {} ", tf("help.title", &[("where", &context)])),
        Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    );
    let inner = panel(f, rect, rect, head, pal.overlay).inner(Margin::new(1, 0));
    let [search, rule, list, hint] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    let dim = Style::new().fg(pal.dim);
    let search_line = if h.typing || !h.filter.is_empty() {
        Line::from(vec![
            Span::styled("/ ", Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            Span::raw(h.filter.clone()),
        ])
    } else {
        Line::styled(t("help.search_hint"), dim)
    };
    f.render_widget(Paragraph::new(search_line), search);
    if h.typing {
        f.set_cursor_position((search.x + 2 + h.filter.width() as u16, search.y));
    }
    f.render_widget(Paragraph::new(Line::styled("─".repeat(rule.width as usize), dim)), rule);
    let keys_hint = t(if h.typing { "help.hint_typing" } else { "help.hint" });
    f.render_widget(Paragraph::new(Line::styled(keys_hint, dim)), hint);

    let rows = h.rows();
    if rows.is_empty() {
        f.render_widget(Paragraph::new(Line::styled(t("help.none"), dim)), list);
        return;
    }
    h.cursor = h.cursor.min(rows.len() - 1);
    let visible = list.height.max(1) as usize;
    h.top = h
        .top
        .min(h.cursor)
        .max((h.cursor + 1).saturating_sub(visible))
        .min(rows.len().saturating_sub(visible));
    // Las teclas, a la derecha; en pantallas estrechas, sin pasar de 2/5.
    let keys_w = help::SECTIONS
        .iter()
        .flat_map(|s| s.1.iter())
        .map(|e| e.0.width() as u16)
        .max()
        .unwrap_or(0)
        .min(list.width * 2 / 5);
    for (y, (i, row)) in rows.iter().enumerate().skip(h.top).take(visible).enumerate() {
        let line = Rect { y: list.y + y as u16, height: 1, ..list };
        if i == h.cursor {
            f.render_widget(Block::new().style(Style::new().bg(pal.sel)), line);
        }
        let [desc_area, _, keys_area] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(1), Constraint::Length(keys_w)]).areas(line);
        match row {
            help::Row::Head { section, count, open } => {
                let arrow = if *open { "▾" } else { "▸" };
                let name = format!("{arrow} {}", t(help::SECTIONS[*section].0));
                let style = Style::new().fg(pal.accent).add_modifier(Modifier::BOLD);
                f.render_widget(Paragraph::new(Line::styled(name, style)), desc_area);
                if !*open {
                    f.render_widget(Paragraph::new(Line::styled(count.to_string(), dim)), keys_area);
                }
            }
            help::Row::Key { entry, .. } => {
                f.render_widget(Paragraph::new(format!("  {}", t(entry.1))), desc_area);
                let style = Style::new().fg(pal.accent);
                f.render_widget(Paragraph::new(Line::styled(entry.0, style)), keys_area);
            }
        }
    }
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
