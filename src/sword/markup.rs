//! Convierte el marcado de los módulos (OSIS, GBF, ThML) en fragmentos de
//! texto con estilo y sus números Strong, listos para la terminal o la TUI.

use super::conf::Markup;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Normal,
    /// Palabras de Jesús ("letra roja").
    Jesus,
    /// Palabras añadidas por el traductor (cursiva en las Biblias impresas).
    Added,
    Heading,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// Números Strong normalizados: `H7225`, `G25`.
    pub strongs: Vec<String>,
}

/// `strong:H07225` / `H07225` / `07225` → `H7225`.
pub fn normalize_strong(raw: &str, default_prefix: char) -> Option<String> {
    let s = raw.trim().trim_start_matches("strong:").trim_start_matches("Strong:");
    let mut chars = s.chars();
    let (prefix, rest) = match chars.next()? {
        c @ ('H' | 'G' | 'h' | 'g') => (c.to_ascii_uppercase(), chars.as_str()),
        c if c.is_ascii_digit() => (default_prefix, s),
        _ => return None,
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u32 = digits.parse().ok()?;
    let tail: String = rest[digits.len()..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    Some(format!("{prefix}{n}{tail}"))
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest[..i].ends_with(|c: char| c.is_whitespace());
        let after = rest[i + name.len()..].trim_start();
        rest = &rest[i + name.len()..];
        if !before_ok {
            continue;
        }
        let Some(after) = after.strip_prefix('=') else { continue };
        let after = after.trim_start();
        let quote = after.chars().next()?;
        if quote == '"' || quote == '\'' {
            let body = &after[1..];
            return body.find(quote).map(|end| decode_entities(&body[..end]));
        }
        let end = after.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(after.len());
        return Some(after[..end].to_string());
    }
    None
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                _ if name.starts_with("#x") => char::from_u32(u32::from_str_radix(&name[2..], 16).ok()?)?,
                _ if name.starts_with('#') => char::from_u32(name[1..].parse().ok()?)?,
                _ => return None,
            };
            Some((c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

struct Builder {
    spans: Vec<Span>,
}

impl Builder {
    fn push(&mut self, text: &str, style: Style, strongs: Vec<String>) {
        let text = decode_entities(text);
        if text.is_empty() && strongs.is_empty() {
            return;
        }
        if let Some(last) = self.spans.last_mut()
            && last.style == style && last.strongs.is_empty() && strongs.is_empty() {
                last.text.push_str(&text);
                return;
            }
        self.spans.push(Span { text, style, strongs });
    }

    /// GBF y ThML ponen el número Strong *después* de la palabra: se
    /// separa la última palabra del texto anterior y se le asigna.
    fn attach_to_previous(&mut self, strong: String) {
        let Some(last) = self.spans.last_mut() else { return };
        if !last.strongs.is_empty() {
            last.strongs.push(strong);
            return;
        }
        let trimmed = last.text.trim_end();
        let word_start = trimmed
            .rfind(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’' && c != '-')
            .map(|i| i + trimmed[i..].chars().next().unwrap().len_utf8())
            .unwrap_or(0);
        if word_start >= trimmed.len() {
            last.strongs.push(strong);
            return;
        }
        let word = trimmed[word_start..].to_string();
        let tail = last.text[trimmed.len()..].to_string();
        let style = last.style;
        last.text.truncate(word_start);
        if last.text.is_empty() {
            self.spans.pop();
        }
        self.spans.push(Span { text: word, style, strongs: vec![strong] });
        if !tail.is_empty() {
            self.spans.push(Span { text: tail, style, strongs: vec![] });
        }
    }

    /// En MyBible el número sigue a todas las palabras que lo traducen
    /// (`de tal manera<S>3779</S>`): se le asigna el texto aún sin número,
    /// sin la puntuación inicial.
    fn attach_to_phrase(&mut self, strong: String) {
        let Some(last) = self.spans.last_mut() else { return };
        if last.strongs.is_empty()
            && let Some(start) = last.text.find(|c: char| c.is_alphanumeric())
        {
            let phrase = last.text.split_off(start);
            let style = last.style;
            let tail = phrase.trim_end().len();
            if last.text.is_empty() {
                self.spans.pop();
            }
            self.spans.push(Span { text: phrase[..tail].to_string(), style, strongs: vec![strong] });
            if tail < phrase.len() {
                self.spans.push(Span { text: phrase[tail..].to_string(), style, strongs: vec![] });
            }
            return;
        }
        // Sin palabras nuevas: el número es de las anteriores.
        if let Some(tagged) = self.spans.iter_mut().rev().find(|s| !s.strongs.is_empty()) {
            tagged.strongs.push(strong);
        }
    }

    /// Deja `n` saltos de línea al final, si ya hay texto.
    fn new_line(&mut self, n: usize) {
        let Some(last) = self.spans.last() else { return };
        let have = last.text.chars().rev().take_while(|&c| c == '\n').count();
        for _ in have..n {
            self.push("\n", Style::Normal, vec![]);
        }
    }

    fn finish(mut self) -> Vec<Span> {
        // Espacios repetidos y saltos de línea del marcado.
        for s in &mut self.spans {
            let mut out = String::with_capacity(s.text.len());
            let mut prev_space = false;
            for c in s.text.chars() {
                let space = c.is_whitespace() && c != '\u{a0}' && c != '\n';
                if space && prev_space {
                    continue;
                }
                out.push(if space { ' ' } else { c });
                prev_space = space;
            }
            s.text = out;
        }
        self.spans.retain(|s| !s.text.is_empty() || !s.strongs.is_empty());
        self.spans
    }
}

/// Divide `raw` en (texto, Some(etiqueta)) alternados.
fn tokens(raw: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(i) = rest.find('<') {
        if i > 0 {
            out.push((&rest[..i], false));
        }
        match rest[i..].find('>') {
            Some(e) => {
                out.push((&rest[i + 1..i + e], true));
                rest = &rest[i + e + 1..];
            }
            None => {
                rest = &rest[i..];
                break;
            }
        }
    }
    if !rest.is_empty() {
        out.push((rest, false));
    }
    out
}

fn tag_name(tag: &str) -> (&str, bool, bool) {
    let closing = tag.starts_with('/');
    let t = tag.trim_start_matches('/');
    let name = t.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
    (name, closing, tag.ends_with('/'))
}

pub fn render(raw: &str, markup: Markup) -> Vec<Span> {
    match markup {
        Markup::Gbf => render_gbf(raw),
        Markup::MyBible => render_mybible(raw),
        _ => render_xml(raw, markup),
    }
}

fn render_xml(raw: &str, markup: Markup) -> Vec<Span> {
    let mut b = Builder { spans: vec![] };
    let mut skip = 0usize; // dentro de <note>, <rdg>...
    let mut jesus = 0usize;
    let mut added = 0usize;
    let mut heading = 0usize;
    let mut jesus_milestone = false;
    let mut word: Option<Vec<String>> = None;

    for (tok, is_tag) in tokens(raw) {
        if !is_tag {
            if skip > 0 {
                continue;
            }
            let style = if heading > 0 {
                Style::Heading
            } else if jesus > 0 || jesus_milestone {
                Style::Jesus
            } else if added > 0 {
                Style::Added
            } else {
                Style::Normal
            };
            match &word {
                Some(strongs) => b.push(tok, style, strongs.clone()),
                None => b.push(tok, style, vec![]),
            }
            continue;
        }
        let (name, closing, empty) = tag_name(tok);
        let depth = |n: &mut usize| {
            if closing {
                *n = n.saturating_sub(1)
            } else if !empty {
                *n += 1
            }
        };
        match name {
            "note" | "rdg" => depth(&mut skip),
            "w" => {
                if closing {
                    word = None;
                } else if !empty {
                    let strongs: Vec<String> = attr(tok, "lemma")
                        .unwrap_or_default()
                        .split_whitespace()
                        .filter(|l| l.to_ascii_lowercase().starts_with("strong:"))
                        .filter_map(|l| normalize_strong(l, 'H'))
                        .collect();
                    word = Some(strongs);
                }
            }
            "q" => {
                let is_jesus = attr(tok, "who").as_deref() == Some("Jesus");
                if attr(tok, "sID").is_some() && is_jesus {
                    jesus_milestone = true;
                } else if attr(tok, "eID").is_some() {
                    jesus_milestone = false;
                } else if is_jesus || (closing && jesus > 0) {
                    depth(&mut jesus);
                }
            }
            "transChange" => depth(&mut added),
            "title" => {
                if !closing && heading == 0 && !b.spans.is_empty() {
                    b.push("\n", Style::Normal, vec![]);
                }
                depth(&mut heading);
                if closing && heading == 0 {
                    b.push("\n", Style::Heading, vec![]);
                }
            }
            "lb" | "br" => b.push("\n", Style::Normal, vec![]),
            "milestone" if attr(tok, "type").as_deref() == Some("x-p") => {}
            "sync" if markup == Markup::Thml => {
                if attr(tok, "type").is_some_and(|t| t.eq_ignore_ascii_case("strongs"))
                    && let Some(s) = attr(tok, "value").and_then(|v| normalize_strong(&v, 'H')) {
                        b.attach_to_previous(s);
                    }
            }
            "font" if markup == Markup::Thml && attr(tok, "color").is_some_and(|c| c.contains("red")) => {
                depth(&mut jesus)
            }
            "font" if markup == Markup::Thml && closing && jesus > 0 => depth(&mut jesus),
            _ => {}
        }
    }
    b.finish()
}

fn render_gbf(raw: &str) -> Vec<Span> {
    let mut b = Builder { spans: vec![] };
    let mut skip = false;
    let mut jesus = false;
    let mut added = false;
    let mut heading = false;
    for (tok, is_tag) in tokens(raw) {
        if !is_tag {
            if !skip {
                let style = if heading {
                    Style::Heading
                } else if jesus {
                    Style::Jesus
                } else if added {
                    Style::Added
                } else {
                    Style::Normal
                };
                b.push(tok, style, vec![]);
            }
            continue;
        }
        match tok.get(..2).unwrap_or(tok) {
            "RF" => skip = true,
            "Rf" => skip = false,
            "FR" => jesus = true,
            "Fr" => jesus = false,
            "FI" => added = true,
            "Fi" => added = false,
            "TS" => heading = true,
            "Ts" => {
                heading = false;
                b.push("\n", Style::Heading, vec![]);
            }
            "CL" | "CM" => b.push("\n", Style::Normal, vec![]),
            "WH" | "WG" if !skip => {
                if let Some(s) = normalize_strong(&tok[1..], 'H') {
                    b.attach_to_previous(s);
                }
            }
            _ => {}
        }
    }
    b.finish()
}

/// Biblias y diccionarios de MyBible (etiquetas al estilo HTML).
fn render_mybible(raw: &str) -> Vec<Span> {
    let mut b = Builder { spans: vec![] };
    let (mut skip, mut jesus, mut added, mut heading, mut number) = (0usize, 0usize, 0usize, 0usize, false);
    for (tok, is_tag) in tokens(raw) {
        if !is_tag {
            if number {
                if let Some(s) = normalize_strong(tok, 'H') {
                    b.attach_to_phrase(s);
                }
            } else if skip == 0 {
                let style = if heading > 0 {
                    Style::Heading
                } else if jesus > 0 {
                    Style::Jesus
                } else if added > 0 {
                    Style::Added
                } else {
                    Style::Normal
                };
                // El espacio entre dos números no va antes de la puntuación.
                if tok.starts_with([',', '.', ';', ':']) && b.spans.last().is_some_and(|s| s.text == " ") {
                    b.spans.pop();
                }
                b.push(tok, style, vec![]);
            }
            continue;
        }
        let (name, closing, empty) = tag_name(tok);
        let depth = |n: &mut usize| {
            if closing {
                *n = n.saturating_sub(1)
            } else if !empty {
                *n += 1
            }
        };
        match name {
            "S" => number = !closing,
            "f" | "m" | "x" => depth(&mut skip),
            "J" => depth(&mut jesus),
            "i" | "n" => depth(&mut added),
            "h" => {
                depth(&mut heading);
                if closing {
                    b.push("\n", Style::Heading, vec![]);
                }
            }
            // Versos, párrafos y saltos de línea.
            "t" | "pb" | "br" | "li" if !closing && !b.spans.is_empty() => b.new_line(1),
            "p" | "div" => b.new_line(2),
            _ => {}
        }
    }
    b.finish()
}

/// Texto sin marcas; con `strongs`, cada palabra lleva sus números entre
/// `⟨ ⟩` detrás.
pub fn to_plain(spans: &[Span], strongs: bool) -> String {
    let mut out = String::new();
    for s in spans {
        out.push_str(&s.text);
        if strongs && !s.strongs.is_empty() {
            out.push('⟨');
            out.push_str(&s.strongs.join(" "));
            out.push('⟩');
        }
    }
    out.trim().to_string()
}

/// Quita espacios al inicio y final de cada línea y deja como mucho una
/// línea en blanco seguida.
pub fn tidy(s: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in s.lines().map(str::trim) {
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osis_words_notes_and_red_letter() {
        let raw = r#"<w lemma="strong:H07225">In the beginning</w> <w lemma="strong:H0430">God</w><note type="x-study">nota</note> <q who="Jesus" marker="">Follow me</q> <transChange type="added">is</transChange>."#;
        let spans = render(raw, Markup::Osis);
        assert_eq!(to_plain(&spans, false), "In the beginning God Follow me is.");
        assert_eq!(
            to_plain(&spans, true),
            "In the beginning⟨H7225⟩ God⟨H430⟩ Follow me is."
        );
        assert!(spans.iter().any(|s| s.style == Style::Jesus && s.text == "Follow me"));
        assert!(spans.iter().any(|s| s.style == Style::Added && s.text == "is"));
    }

    #[test]
    fn gbf_strongs_after_word() {
        let spans = render("En el principio<WH7225> crió<WH1254> Dios<WH430>.<RF>nota<Rf>", Markup::Gbf);
        assert_eq!(to_plain(&spans, true), "En el principio⟨H7225⟩ crió⟨H1254⟩ Dios⟨H430⟩.");
    }

    #[test]
    fn thml_sync() {
        let spans = render(r#"amó<sync type="Strongs" value="G25" /> Dios &amp; mundo"#, Markup::Thml);
        assert_eq!(to_plain(&spans, true), "amó⟨G25⟩ Dios & mundo");
    }

    #[test]
    fn normalizes_strongs() {
        assert_eq!(normalize_strong("strong:H07225", 'H').as_deref(), Some("H7225"));
        assert_eq!(normalize_strong("G0025", 'H').as_deref(), Some("G25"));
        assert_eq!(normalize_strong("strong:H1254a", 'H').as_deref(), Some("H1254a"));
    }
}
