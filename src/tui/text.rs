//! Partir un versículo en palabras y acomodarlas en líneas del ancho del
//! panel, con el cursor de palabra y los números Strong.

use std::collections::BTreeMap;

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::sword::bible::Verse;
use crate::sword::markup::{self, Style as MStyle};

/// Un pedazo del versículo: una palabra (con la puntuación pegada) o un
/// salto de línea.
#[derive(Clone, Debug)]
pub enum Chunk {
    Word {
        text: String,
        style: MStyle,
        /// Números Strong del fragmento al que pertenece la palabra.
        strongs: Vec<String>,
        /// Última palabra de su fragmento: ahí se dibujan los números.
        last_of_span: bool,
        /// Había espacio antes.
        space: bool,
    },
    Break,
}

pub fn chunks(spans: &[markup::Span]) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut space = false;
    for s in spans {
        let start = out.len();
        let mut cur = String::new();
        let flush = |cur: &mut String, out: &mut Vec<Chunk>, space: &mut bool| {
            if !cur.is_empty() {
                out.push(Chunk::Word {
                    text: std::mem::take(cur),
                    style: s.style,
                    strongs: s.strongs.clone(),
                    last_of_span: false,
                    space: *space,
                });
                *space = false;
            }
        };
        for c in s.text.chars() {
            if c == '\n' {
                flush(&mut cur, &mut out, &mut space);
                out.push(Chunk::Break);
                space = false;
            } else if c.is_whitespace() && c != '\u{a0}' {
                flush(&mut cur, &mut out, &mut space);
                space = true;
            } else {
                cur.push(c);
            }
        }
        flush(&mut cur, &mut out, &mut space);
        // El primer elemento sin espacio antes queda pegado al anterior
        // ("principio" + "," ...).
        let last_word = out[start..]
            .iter()
            .rposition(|c| matches!(c, Chunk::Word { .. }))
            .map(|i| start + i);
        match last_word {
            Some(i) => {
                if let Chunk::Word { last_of_span, .. } = &mut out[i] {
                    *last_of_span = true;
                }
            }
            None if !s.strongs.is_empty() => {
                // Números Strong sin palabra propia: se suman a la anterior.
                if let Some(Chunk::Word { strongs, last_of_span, .. }) =
                    out[..start].iter_mut().rev().find(|c| matches!(c, Chunk::Word { .. }))
                {
                    strongs.extend(s.strongs.iter().cloned());
                    *last_of_span = true;
                }
            }
            None => {}
        }
    }
    if let Some(Chunk::Word { space, .. }) = out.first_mut() {
        *space = false;
    }
    out
}

/// Palabras (sin saltos) de un versículo: lo que recorre `w`/`b`/`e`.
pub fn words(spans: &[markup::Span]) -> Vec<(String, Vec<String>)> {
    chunks(spans)
        .into_iter()
        .filter_map(|c| match c {
            Chunk::Word { text, strongs, .. } => Some((text, strongs)),
            Chunk::Break => None,
        })
        .collect()
}

pub struct Laid {
    pub lines: Vec<Line<'static>>,
    /// (número de versículo, primera línea) de cada versículo.
    pub starts: Vec<(u16, usize)>,
    /// Línea de la palabra bajo el cursor (o del versículo actual).
    pub cursor_line: usize,
    /// (línea, columna inicial, columna final, palabra) de cada palabra.
    pub words: Vec<(usize, u16, u16, usize)>,
}

pub struct Theme {
    pub text: Style,
    pub jesus: Style,
    pub added: Style,
    pub heading: Style,
    pub strong: Style,
    pub number: Style,
    pub number_current: Style,
    /// Fondo tenue de todas las líneas del versículo actual.
    pub verse: Style,
    /// Fondo de la palabra bajo el cursor.
    pub cursor: Style,
    /// Fondo de los versículos seleccionados en modo visual.
    pub selection: Style,
}

impl Default for Theme {
    fn default() -> Self {
        super::theme::THEMES[0].text()
    }
}

const GUTTER: usize = 5;

/// Acomoda los versículos en líneas de `width` columnas. `cursor` es
/// (número de versículo, palabra); la palabra `None` no se resalta.
/// `marks` da el estilo de los versículos resaltados (como un marcador:
/// solo el texto, no el número ni el resto de la línea).
pub fn layout(
    verses: &[Verse],
    width: u16,
    show_strongs: bool,
    cursor: (u16, Option<usize>),
    selection: Option<(u16, u16)>,
    marks: &BTreeMap<u16, Style>,
    theme: &Theme,
) -> Laid {
    let width = (width as usize).max(GUTTER + 10);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut starts = Vec::new();
    let mut words = Vec::new();
    let mut cursor_line = 0;

    for verse in verses {
        let current = verse.num == cursor.0;
        let mark = marks.get(&verse.num).copied().filter(|_| verse.num > 0);
        let number_style = if current { theme.number_current } else { theme.number };
        let mut line: Vec<Span<'static>> = Vec::new();
        let mut used = GUTTER;
        let mut numbered = false;
        let first_line = lines.len();
        starts.push((verse.num, first_line));
        if current {
            cursor_line = first_line;
        }

        let gutter = |numbered: &mut bool, heading: bool| -> Span<'static> {
            if heading || *numbered || verse.num == 0 {
                Span::raw(" ".repeat(GUTTER))
            } else {
                *numbered = true;
                let mark = if current { '▌' } else { ' ' };
                Span::styled(format!("{mark}{:>3} ", verse.num), number_style)
            }
        };

        let chunks = chunks(&verse.spans);
        let mut word_idx = 0usize;
        let flush = |line: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>| {
            lines.push(Line::from(std::mem::take(line)));
        };
        for chunk in &chunks {
            match chunk {
                Chunk::Break => {
                    if !line.is_empty() {
                        flush(&mut line, &mut lines);
                        used = GUTTER;
                    }
                }
                Chunk::Word { text, style, strongs, last_of_span, space } => {
                    let marker = if show_strongs && *last_of_span && !strongs.is_empty() {
                        format!("⟨{}⟩", strongs.join(" "))
                    } else {
                        String::new()
                    };
                    let w = text.width() + marker.width();
                    let sep = usize::from(*space && used > GUTTER);
                    if used > GUTTER && used + sep + w > width {
                        flush(&mut line, &mut lines);
                        used = GUTTER;
                    }
                    let is_heading = *style == MStyle::Heading;
                    let mark = mark.filter(|_| !is_heading);
                    if line.is_empty() {
                        // El número va en la primera línea que no es título.
                        line.push(gutter(&mut numbered, is_heading));
                    } else if *space {
                        // El espacio entre dos palabras resaltadas, también.
                        line.push(Span::styled(" ", mark.unwrap_or_default()));
                        used += 1;
                    }
                    let mut st = match style {
                        MStyle::Normal => theme.text,
                        MStyle::Jesus => theme.jesus,
                        MStyle::Added => theme.added,
                        MStyle::Heading => theme.heading,
                    };
                    if let Some(m) = mark {
                        st = st.patch(m);
                    }
                    if current && cursor.1 == Some(word_idx) {
                        st = st.patch(theme.cursor);
                        cursor_line = lines.len();
                    }
                    words.push((lines.len(), used as u16, (used + w) as u16, word_idx));
                    line.push(Span::styled(text.clone(), st));
                    if !marker.is_empty() {
                        line.push(Span::styled(marker, theme.strong));
                    }
                    used += w;
                    word_idx += 1;
                }
            }
        }
        if !line.is_empty() {
            flush(&mut line, &mut lines);
        }
        let selected = selection.is_some_and(|(a, b)| verse.num >= a && verse.num <= b && verse.num > 0);
        if selected {
            for l in &mut lines[first_line..] {
                l.style = l.style.patch(theme.selection);
            }
        } else if current {
            for l in &mut lines[first_line..] {
                l.style = l.style.patch(theme.verse);
            }
        }
    }
    Laid { lines, starts, cursor_line, words }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sword::conf::Markup;

    #[test]
    fn chunks_keep_punctuation_and_strongs() {
        let spans = markup::render(
            r#"<w lemma="strong:H7225">In the beginning</w> <w lemma="strong:H430">God</w>."#,
            Markup::Osis,
        );
        let w = words(&spans);
        let texts: Vec<&str> = w.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(texts, ["In", "the", "beginning", "God", "."]);
        assert_eq!(w[0].1, ["H7225"]);
        assert_eq!(w[3].1, ["H430"]);
    }

    #[test]
    fn layout_wraps_and_finds_cursor() {
        let spans = markup::render("uno dos tres cuatro cinco seis siete ocho", Markup::Plain);
        let verses = vec![Verse { num: 1, spans }];
        let laid = layout(&verses, 20, false, (1, Some(7)), None, &BTreeMap::new(), &Theme::default());
        assert!(laid.lines.len() > 1);
        assert_eq!(laid.cursor_line, laid.lines.len() - 1);
        // Las columnas de cada palabra son las que se dibujan.
        let (line, from, to, _) = laid.words[7];
        let drawn: String = laid.lines[line].spans.iter().map(|s| s.content.as_ref()).collect();
        let cells: String = drawn.chars().skip(from.into()).take((to - from).into()).collect();
        assert_eq!(cells, "ocho");
    }

    #[test]
    fn marks_paint_words_not_gutter() {
        use ratatui::style::Color;
        let spans = markup::render("uno dos", Markup::Plain);
        let verses = vec![Verse { num: 1, spans }];
        let mark = Style::new().bg(Color::Rgb(1, 2, 3));
        let marks = BTreeMap::from([(1, mark)]);
        let laid = layout(&verses, 40, false, (2, None), None, &marks, &Theme::default());
        let spans = &laid.lines[0].spans;
        assert_eq!(spans[0].style.bg, None); // número
        assert!(spans[1..].iter().all(|s| s.style.bg == Some(Color::Rgb(1, 2, 3))));
    }
}
