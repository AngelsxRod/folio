//! Resaltado de sintaxis Markdown para el editor (resaltador propio, línea a línea).

use crate::search;
use crate::theme::{Tokens, MONO_FONT};
use iced::advanced::text::highlighter::Format;
use iced::advanced::text::Highlighter;
use iced::font::Weight;
use iced::{Color, Font, Theme};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Heading,
    Marker,
    Bold,
    Italic,
    Strike,
    Code,
    Quote,
    Link,
    Meta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Fm {
    #[default]
    Unknown,
    In,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    /// Valla de código abierta: carácter y longitud.
    fence: Option<(u8, usize)>,
    fm: Fm,
}

fn find_from(s: &str, from: usize, pat: &str) -> Option<usize> {
    s.get(from..)?.find(pat).map(|i| i + from)
}

fn inline(line: &str, from: usize, out: &mut Vec<(Range<usize>, Kind)>) {
    let b = line.as_bytes();
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'`' => {
                if let Some(j) = find_from(line, i + 1, "`") {
                    out.push((i..j + 1, Kind::Code));
                    i = j + 1;
                    continue;
                }
            }
            b'*' if line[i..].starts_with("**") => {
                if let Some(j) = find_from(line, i + 2, "**").filter(|j| *j > i + 2) {
                    out.push((i..j + 2, Kind::Bold));
                    i = j + 2;
                    continue;
                }
            }
            b'~' if line[i..].starts_with("~~") => {
                if let Some(j) = find_from(line, i + 2, "~~").filter(|j| *j > i + 2) {
                    out.push((i..j + 2, Kind::Strike));
                    i = j + 2;
                    continue;
                }
            }
            c @ (b'*' | b'_') => {
                let intraword = c == b'_' && i > 0 && b[i - 1].is_ascii_alphanumeric();
                let opens = b
                    .get(i + 1)
                    .is_some_and(|n| !n.is_ascii_whitespace() && *n != c);
                if !intraword && opens {
                    let closer = (i + 2..b.len()).find(|&j| {
                        b[j] == c && !b[j - 1].is_ascii_whitespace() && b.get(j + 1) != Some(&c)
                    });
                    if let Some(j) = closer {
                        out.push((i..j + 1, Kind::Italic));
                        i = j + 1;
                        continue;
                    }
                }
            }
            b'[' => {
                if let Some(m) = find_from(line, i + 1, "](") {
                    if let Some(e) = find_from(line, m + 2, ")") {
                        out.push((i..e + 1, Kind::Link));
                        i = e + 1;
                        continue;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Analiza una línea y devuelve sus tramos (se pintan en orden: los últimos mandan)
/// junto con el estado para la línea siguiente.
pub fn scan(line: &str, st: State, idx: usize) -> (Vec<(Range<usize>, Kind)>, State) {
    let mut out = Vec::new();
    let mut next = st;
    let trimmed = line.trim_end();
    let len = line.len();

    if st.fm == Fm::Unknown && idx == 0 {
        if trimmed == "---" {
            next.fm = Fm::In;
            out.push((0..len, Kind::Meta));
            return (out, next);
        }
        next.fm = Fm::Done;
    } else if st.fm == Fm::Unknown {
        next.fm = Fm::Done;
    }
    if st.fm == Fm::In {
        if trimmed == "---" || trimmed == "..." {
            next.fm = Fm::Done;
        }
        out.push((0..len, Kind::Meta));
        return (out, next);
    }

    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];

    if let Some((ch, n)) = st.fence {
        out.push((0..len, Kind::Code));
        let run = rest.bytes().take_while(|c| *c == ch).count();
        if run >= n && rest[run..].trim().is_empty() {
            next.fence = None;
            out.push((0..len, Kind::Marker));
        }
        return (out, next);
    }
    for ch in *b"`~" {
        let run = rest.bytes().take_while(|c| *c == ch).count();
        if run >= 3 && !(ch == b'`' && rest[run..].contains('`')) {
            next.fence = Some((ch, run));
            out.push((0..len, Kind::Marker));
            return (out, next);
        }
    }

    let hashes = rest.bytes().take_while(|c| *c == b'#').count();
    if (1..=6).contains(&hashes) && (rest.len() == hashes || rest[hashes..].starts_with(' ')) {
        out.push((indent..len, Kind::Heading));
        out.push((indent..indent + hashes, Kind::Marker));
        return (out, next);
    }
    if !trimmed.is_empty()
        && trimmed.len() >= 3
        && trimmed
            .bytes()
            .all(|c| c == b'-' || c == b'*' || c == b'_' || c == b' ')
        && trimmed
            .bytes()
            .filter(|c| *c != b' ')
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[0] == w[1])
    {
        out.push((0..len, Kind::Marker));
        return (out, next);
    }

    let mut content_start = indent;
    if rest.starts_with('>') {
        let m = if rest.starts_with("> ") { 2 } else { 1 };
        out.push((indent + m..len, Kind::Quote));
        out.push((indent..indent + m, Kind::Marker));
        content_start = indent + m;
    } else {
        for p in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ "] {
            if rest.starts_with(p) {
                out.push((indent..indent + p.len(), Kind::Marker));
                content_start = indent + p.len();
                break;
            }
        }
        if content_start == indent {
            let d = rest.bytes().take_while(u8::is_ascii_digit).count();
            if d > 0 && rest[d..].starts_with(". ") {
                out.push((indent..indent + d + 2, Kind::Marker));
                content_start = indent + d + 2;
            }
        }
    }
    let mut spans = Vec::new();
    inline(line, content_start, &mut spans);
    out.extend(spans);
    (out, next)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hl {
    pub color: Color,
    pub bold: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub tokens: Tokens,
    pub query: String,
    pub case_sensitive: bool,
}

fn kind_style(k: Kind, t: &Tokens) -> Hl {
    let (color, bold) = match k {
        Kind::Heading => (t.syn_heading, true),
        Kind::Marker => (t.syn_marker, false),
        Kind::Bold => (t.text, true),
        Kind::Italic => (t.syn_quote, false),
        Kind::Strike => (t.syn_marker, false),
        Kind::Code => (t.syn_code, false),
        Kind::Quote => (t.syn_quote, false),
        Kind::Link => (t.syn_link, false),
        Kind::Meta => (t.syn_meta, false),
    };
    Hl { color, bold }
}

/// Convierte los tramos en rangos disjuntos, pintando encima las coincidencias de búsqueda.
fn resolve(
    len: usize,
    spans: &[(Range<usize>, Kind)],
    line: &str,
    s: &Settings,
) -> Vec<(Range<usize>, Hl)> {
    let mut paint: Vec<Option<Hl>> = vec![None; len];
    for (r, k) in spans {
        let hl = kind_style(*k, &s.tokens);
        for cell in paint.iter_mut().take(r.end.min(len)).skip(r.start.min(len)) {
            *cell = Some(hl);
        }
    }
    if !s.query.is_empty() {
        let hl = Hl {
            color: s.tokens.warning,
            bold: true,
        };
        for m in search::find_all(line, &s.query, s.case_sensitive) {
            for cell in paint.iter_mut().take(m.end.min(len)).skip(m.start) {
                *cell = Some(hl);
            }
        }
    }
    let mut out: Vec<(Range<usize>, Hl)> = Vec::new();
    let mut i = 0;
    while i < len {
        if let Some(hl) = paint[i] {
            let mut j = i + 1;
            while j < len && paint[j] == Some(hl) {
                j += 1;
            }
            out.push((i..j, hl));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

pub struct MdHighlighter {
    settings: Settings,
    /// `states[i]` es el estado previo a la línea `i`.
    states: Vec<State>,
    current: usize,
}

impl Highlighter for MdHighlighter {
    type Settings = Settings;
    type Highlight = Hl;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Hl)>;

    fn new(settings: &Self::Settings) -> Self {
        MdHighlighter {
            settings: settings.clone(),
            states: vec![State::default()],
            current: 0,
        }
    }

    fn update(&mut self, new_settings: &Self::Settings) {
        self.settings = new_settings.clone();
        self.states.truncate(1);
        self.current = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.states.truncate(line + 1);
        while self.states.len() < line + 1 {
            self.states.push(State::default());
        }
        self.current = line;
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let st = self.states.get(self.current).copied().unwrap_or_default();
        let (spans, next) = scan(line, st, self.current);
        self.current += 1;
        if self.states.len() <= self.current {
            self.states.push(next);
        } else {
            self.states[self.current] = next;
        }
        resolve(line.len(), &spans, line, &self.settings).into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}

pub fn format(h: &Hl, _theme: &Theme) -> Format<Font> {
    Format {
        color: Some(h.color),
        font: h.bold.then_some(Font {
            weight: Weight::Bold,
            ..MONO_FONT
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str, st: State) -> (Vec<(String, Kind)>, State) {
        let (s, n) = scan(line, st, 5);
        (
            s.into_iter()
                .map(|(r, k)| (line[r].to_string(), k))
                .collect(),
            n,
        )
    }

    #[test]
    fn encabezado() {
        let (k, _) = kinds("## Título", State::default());
        assert!(k.contains(&("## Título".into(), Kind::Heading)));
        assert!(k.contains(&("##".into(), Kind::Marker)));
    }

    #[test]
    fn inline_basico() {
        let (k, _) = kinds("a **neg** y `cod` y [e](u) y *it*", State::default());
        assert!(k.contains(&("**neg**".into(), Kind::Bold)));
        assert!(k.contains(&("`cod`".into(), Kind::Code)));
        assert!(k.contains(&("[e](u)".into(), Kind::Link)));
        assert!(k.contains(&("*it*".into(), Kind::Italic)));
    }

    #[test]
    fn guion_bajo_dentro_de_palabra_no_es_cursiva() {
        let (k, _) = kinds("snake_case_name", State::default());
        assert!(k.is_empty());
    }

    #[test]
    fn valla_de_codigo_con_estado() {
        let (_, s1) = kinds("```rust", State::default());
        assert!(s1.fence.is_some());
        let (k, s2) = kinds("# no es título", s1);
        assert_eq!(k, vec![("# no es título".into(), Kind::Code)]);
        let (_, s3) = kinds("```", s2);
        assert!(s3.fence.is_none());
    }

    #[test]
    fn listas_y_citas() {
        let (k, _) = kinds("- [ ] tarea", State::default());
        assert!(k.contains(&("- [ ] ".into(), Kind::Marker)));
        let (k, _) = kinds("12. x", State::default());
        assert!(k.contains(&("12. ".into(), Kind::Marker)));
        let (k, _) = kinds("> cita", State::default());
        assert!(k.contains(&("cita".into(), Kind::Quote)));
    }

    #[test]
    fn frontmatter_solo_al_inicio() {
        let (s, n) = scan("---", State::default(), 0);
        assert_eq!(s[0].1, Kind::Meta);
        assert_eq!(n.fm, Fm::In);
        let (s, n) = scan("title: x", n, 1);
        assert_eq!(s[0].1, Kind::Meta);
        let (_, n) = scan("---", n, 2);
        assert_eq!(n.fm, Fm::Done);
        // Un '---' en otra línea es una regla horizontal.
        let (s, n) = scan("---", State::default(), 3);
        assert_eq!(s[0].1, Kind::Marker);
        assert_eq!(n.fm, Fm::Done);
    }

    #[test]
    fn no_hay_rangos_solapados_ni_fuera_de_la_linea() {
        let line = "## **negrita `código` [x](y)** final ñandú";
        let s = Settings {
            tokens: Tokens::DARK,
            query: "ñ".into(),
            case_sensitive: false,
        };
        let (spans, _) = scan(line, State::default(), 0);
        let r = resolve(line.len(), &spans, line, &s);
        let mut prev = 0;
        for (range, _) in &r {
            assert!(range.start >= prev && range.end <= line.len());
            assert!(line.is_char_boundary(range.start) && line.is_char_boundary(range.end));
            prev = range.end;
        }
        assert!(!r.is_empty());
    }

    #[test]
    fn el_resaltador_se_reanuda_desde_una_linea_cambiada() {
        let s = Settings {
            tokens: Tokens::LIGHT,
            query: String::new(),
            case_sensitive: false,
        };
        let mut h = MdHighlighter::new(&s);
        for l in ["```", "# dentro", "```", "# fuera"] {
            let _ = h.highlight_line(l);
        }
        // Editar la línea 0 (quitar la valla) cambia cómo se ve la 1.
        h.change_line(0);
        let _ = h.highlight_line("texto");
        let v: Vec<_> = h.highlight_line("# dentro").collect();
        assert!(v.iter().any(|(_, h)| h.bold));
        // Y con la valla intacta, esa misma línea es código (no negrita).
        h.change_line(0);
        let _ = h.highlight_line("```");
        let v: Vec<_> = h.highlight_line("# dentro").collect();
        assert!(!v.iter().any(|(_, h)| h.bold));
    }
}
