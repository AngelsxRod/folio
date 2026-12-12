//! Utilidades puras sobre texto Markdown: metadatos YAML, encabezados (TOC) y contadores.

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Separa el bloque de metadatos YAML (`---` … `---`) del resto.
/// Devuelve (metadatos sin delimitadores, resto del texto).
pub fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (None, text);
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed == "---" || trimmed == "..." {
            let meta = &rest[..offset];
            let after = &rest[offset + line.len()..];
            return (Some(meta.trim_end_matches(['\n', '\r'])), after);
        }
        offset += line.len();
    }
    (None, text)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub title: String,
    /// Línea (desde 0) del encabezado en el texto fuente.
    pub line: usize,
}

fn level_num(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub fn headings(text: &str) -> Vec<Heading> {
    let opts = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_TABLES;
    let mut out = Vec::new();
    let mut current: Option<(u8, String, usize)> = None;
    // Los eventos llegan en orden: se cuentan los saltos de línea solo entre un encabezado y el anterior.
    let (mut counted_to, mut line) = (0usize, 0usize);
    for (ev, range) in Parser::new_ext(text, opts).into_offset_iter() {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                if range.start >= counted_to {
                    line += text.as_bytes()[counted_to..range.start]
                        .iter()
                        .filter(|b| **b == b'\n')
                        .count();
                    counted_to = range.start;
                }
                current = Some((level_num(level), String::new(), line));
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, title, _)) = current.as_mut() {
                    title.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, title, line)) = current.take() {
                    out.push(Heading { level, title, line });
                }
            }
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub words: usize,
    pub chars: usize,
    pub minutes: usize,
}

pub fn stats(text: &str) -> Stats {
    let words = text.split_whitespace().count();
    let chars = text.chars().filter(|c| !c.is_control()).count();
    Stats {
        words,
        chars,
        minutes: words.div_ceil(200),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_se_separa() {
        let t = "---\ntitle: Hola\ntags: [a]\n---\n# Título\n";
        let (fm, rest) = split_frontmatter(t);
        assert_eq!(fm, Some("title: Hola\ntags: [a]"));
        assert_eq!(rest, "# Título\n");
    }

    #[test]
    fn sin_frontmatter_o_sin_cierre() {
        assert_eq!(split_frontmatter("# a\n").0, None);
        assert_eq!(split_frontmatter("---\nsin cierre\n").0, None);
    }

    #[test]
    fn toc_con_lineas_y_codigo() {
        let t = "# Uno\n\ntexto\n\n```\n# no es título\n```\n\n## Dos `x`\n";
        let h = headings(t);
        assert_eq!(h.len(), 2);
        assert_eq!(
            h[0],
            Heading {
                level: 1,
                title: "Uno".into(),
                line: 0
            }
        );
        assert_eq!(h[1].level, 2);
        assert_eq!(h[1].title, "Dos x");
        assert_eq!(h[1].line, 8);
    }

    #[test]
    fn toc_ignora_frontmatter() {
        let h = headings("---\n# no\n---\n# sí\n");
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].title, "sí");
        assert_eq!(h[0].line, 3);
    }

    #[test]
    fn contadores() {
        let s = stats("uno dos tres\ncuatro");
        assert_eq!(s.words, 4);
        assert_eq!(s.minutes, 1);
        assert_eq!(stats("").minutes, 0);
        let largo = "palabra ".repeat(450);
        assert_eq!(stats(&largo).minutes, 3);
    }
}
