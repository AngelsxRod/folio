//! Exportación a HTML autocontenido y a PDF (maquetación propia con fuentes estándar de PDF).

use crate::diagram;
use pulldown_cmark::{html, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

const CSS: &str = r#"
:root{color-scheme:light dark;--bg:#fff;--fg:#1f2328;--dim:#6a7280;--bd:#dadde2;--code:#f1f3f5;--ac:#2563eb}
@media (prefers-color-scheme:dark){:root{--bg:#1e1f22;--fg:#dfe1e5;--dim:#8a8f98;--bd:#393b40;--code:#26282c;--ac:#5b9cfa}}
body{background:var(--bg);color:var(--fg);font:16px/1.65 Inter,system-ui,sans-serif;margin:0}
main{max-width:720px;margin:0 auto;padding:48px 24px}
h1,h2,h3,h4{line-height:1.25;margin:1.8em 0 .6em}h1{font-size:2em}h2{font-size:1.5em;border-bottom:1px solid var(--bd);padding-bottom:.2em}
a{color:var(--ac)}img,svg{max-width:100%}
code{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:.9em;background:var(--code);padding:.1em .35em;border-radius:4px}
pre{background:var(--code);padding:14px 16px;border-radius:6px;overflow:auto}pre code{background:none;padding:0}
blockquote{margin:1em 0;padding:.1em 1em;border-left:3px solid var(--bd);color:var(--dim)}
table{border-collapse:collapse}th,td{border:1px solid var(--bd);padding:6px 12px}
hr{border:0;border-top:1px solid var(--bd)}
@media print{:root{color-scheme:light;--bg:#fff;--fg:#000}main{max-width:none;padding:0}pre{white-space:pre-wrap}}
"#;

/// HTML autocontenido. Los bloques Mermaid se incrustan como SVG si `mmdc` está instalado.
pub fn to_html(title: &str, md: &str) -> String {
    let with_mmdc = md.contains("mermaid") && diagram::mmdc_available();
    let mut in_meta = false;
    let mut mermaid: Option<String> = None;
    let events = Parser::new_ext(md, options()).filter_map(|ev| match ev {
        Event::Start(Tag::MetadataBlock(_)) => {
            in_meta = true;
            None
        }
        Event::End(TagEnd::MetadataBlock(_)) => {
            in_meta = false;
            None
        }
        _ if in_meta => None,
        Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang)))
            if lang.trim().eq_ignore_ascii_case("mermaid") =>
        {
            mermaid = Some(String::new());
            None
        }
        Event::Text(t) if mermaid.is_some() => {
            mermaid.as_mut().unwrap().push_str(&t);
            None
        }
        Event::End(TagEnd::CodeBlock) if mermaid.is_some() => {
            let code = mermaid.take().unwrap();
            let svg = with_mmdc
                .then(|| diagram::render(&code).and_then(|p| diagram::read_svg(&p)))
                .flatten();
            Some(Event::Html(
                match svg {
                    Some(svg) => format!("<div class=\"mermaid\">{svg}</div>\n"),
                    None => format!("<pre class=\"mermaid\">{}</pre>\n", escape(&code)),
                }
                .into(),
            ))
        }
        other => Some(other),
    });
    let mut body = String::new();
    html::push_html(&mut body, events);
    format!(
        "<!DOCTYPE html>\n<html lang=\"es\"><head><meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
         <title>{}</title>\n<style>{CSS}</style></head>\n<body><main>\n{body}</main></body></html>\n",
        escape(title)
    )
}

// ------------------------------------------------------------------- PDF

#[derive(Debug, Clone, PartialEq)]
pub enum PdfBlock {
    Heading(u8, String),
    Para(String),
    Code(Vec<String>),
    Item {
        depth: usize,
        marker: String,
        text: String,
    },
    Quote(String),
    Rule,
    Table(Vec<Vec<String>>),
}

/// Reduce el Markdown a bloques de texto plano para maquetar.
pub fn pdf_blocks(md: &str) -> Vec<PdfBlock> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut heading: Option<u8> = None;
    let mut in_code = false;
    let mut quote = 0usize;
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item_marker: Option<String> = None;
    let mut meta = false;
    let mut table: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut in_table = false;
    let mut link_url: Option<String> = None;

    let flush_para = |text: &mut String, out: &mut Vec<PdfBlock>, quote: usize| {
        let t = text.trim().to_string();
        text.clear();
        if !t.is_empty() {
            out.push(if quote > 0 {
                PdfBlock::Quote(t)
            } else {
                PdfBlock::Para(t)
            });
        }
    };

    for ev in Parser::new_ext(md, options()) {
        match ev {
            Event::Start(Tag::MetadataBlock(_)) => meta = true,
            Event::End(TagEnd::MetadataBlock(_)) => meta = false,
            _ if meta => {}
            Event::Start(Tag::Heading { level, .. }) => heading = Some(level as u8),
            Event::End(TagEnd::Heading(_)) => {
                out.push(PdfBlock::Heading(
                    heading.take().unwrap_or(1),
                    text.trim().to_string(),
                ));
                text.clear();
            }
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => {
                in_code = false;
                let lines: Vec<String> = text
                    .trim_end_matches('\n')
                    .split('\n')
                    .map(String::from)
                    .collect();
                out.push(PdfBlock::Code(lines));
                text.clear();
            }
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => {
                flush_para(&mut text, &mut out, quote);
                quote = quote.saturating_sub(1);
            }
            Event::Start(Tag::List(start)) => {
                // El texto del elemento padre se emite antes de entrar en la sublista.
                if let Some(marker) = item_marker.take() {
                    let t = text.trim().to_string();
                    text.clear();
                    if !t.is_empty() {
                        out.push(PdfBlock::Item {
                            depth: lists.len().saturating_sub(1),
                            marker,
                            text: t,
                        });
                    }
                }
                lists.push(start)
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                item_marker = Some(match lists.last_mut() {
                    Some(Some(n)) => {
                        let m = format!("{n}.");
                        *n += 1;
                        m
                    }
                    _ => "-".into(),
                });
            }
            Event::End(TagEnd::Item) => {
                let t = text.trim().to_string();
                text.clear();
                if let Some(marker) = item_marker.take() {
                    if !t.is_empty() {
                        out.push(PdfBlock::Item {
                            depth: lists.len().saturating_sub(1),
                            marker,
                            text: t,
                        });
                    }
                }
            }
            Event::TaskListMarker(done) => text.push_str(if done { "[x] " } else { "[ ] " }),
            Event::End(TagEnd::Paragraph) => {
                // Un párrafo dentro de un elemento de lista se emite en el elemento.
                if item_marker.is_none() && !in_table {
                    flush_para(&mut text, &mut out, quote);
                } else if item_marker.is_some() {
                    // Conserva el texto para End(Item), pero separa párrafos.
                    text.push(' ');
                }
            }
            Event::Start(Tag::Table(_)) => {
                in_table = true;
                table.clear();
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                out.push(PdfBlock::Table(std::mem::take(&mut table)));
            }
            Event::Start(Tag::TableRow) | Event::Start(Tag::TableHead) => row.clear(),
            Event::End(TagEnd::TableCell) => {
                row.push(text.trim().to_string());
                text.clear();
            }
            Event::End(TagEnd::TableRow) | Event::End(TagEnd::TableHead) => {
                table.push(std::mem::take(&mut row));
            }
            Event::Start(Tag::Link { dest_url, .. }) => link_url = Some(dest_url.to_string()),
            Event::End(TagEnd::Link) => {
                if let Some(u) = link_url.take() {
                    if !u.starts_with('#') {
                        text.push_str(&format!(" ({u})"));
                    }
                }
            }
            Event::Start(Tag::Image { .. }) => text.push_str("[imagen: "),
            Event::End(TagEnd::Image) => text.push(']'),
            Event::Text(t) => text.push_str(&t),
            Event::Code(t) => text.push_str(&t),
            Event::SoftBreak => text.push(' '),
            Event::HardBreak => text.push('\n'),
            Event::Rule => out.push(PdfBlock::Rule),
            _ => {}
        }
        let _ = in_code;
    }
    flush_para(&mut text, &mut out, quote);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Bold,
    Mono,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfLine {
    pub x: f32,
    /// Distancia desde el borde superior de la página, en puntos.
    pub y: f32,
    pub size: f32,
    pub face: Face,
    pub text: String,
}

pub const PAGE_W: f32 = 595.0;
pub const PAGE_H: f32 = 842.0;
pub const MARGIN: f32 = 57.0;

/// Sustituye caracteres fuera de Latin-1 (las fuentes estándar de PDF no los tienen).
pub fn latin1(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '—' | '–' => vec!['-'],
            '“' | '”' | '«' | '»' => vec!['"'],
            '‘' | '’' => vec!['\''],
            '…' => vec!['.', '.', '.'],
            '•' | '·' => vec!['-'],
            '→' => vec!['-', '>'],
            '←' => vec!['<', '-'],
            '\t' => vec![' ', ' ', ' ', ' '],
            c if (c as u32) < 256 && (c as u32) >= 32 => vec![c],
            c if c == '\n' => vec![c],
            _ => vec!['?'],
        })
        .collect()
}

/// Ancho aproximado de un carácter en unidades de em (Helvetica / Courier).
pub fn char_width(c: char, face: Face) -> f32 {
    if face == Face::Mono {
        return 0.6;
    }
    let w = match c {
        'i' | 'l' | 'j' | '.' | ',' | ';' | ':' | '\'' | '|' | '!' | ' ' | 'I' | 't' | 'f'
        | 'r' | '(' | ')' | '[' | ']' => 0.3,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.85,
        c if c.is_ascii_uppercase() => 0.68,
        _ => 0.54,
    };
    if face == Face::Bold {
        w * 1.06
    } else {
        w
    }
}

pub fn text_width(s: &str, size: f32, face: Face) -> f32 {
    s.chars().map(|c| char_width(c, face)).sum::<f32>() * size
}

fn wrap(text: &str, size: f32, face: Face, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split(' ').filter(|w| !w.is_empty()) {
            let mut word = word.to_string();
            // Palabras más largas que la línea: se parten.
            while text_width(&word, size, face) > max_w {
                let mut cut = String::new();
                for ch in word.chars() {
                    if text_width(&format!("{cut}{ch}"), size, face) > max_w {
                        break;
                    }
                    cut.push(ch);
                }
                if cut.is_empty() {
                    break;
                }
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                word = word[cut.len()..].to_string();
                lines.push(cut);
            }
            let candidate = if cur.is_empty() {
                word.clone()
            } else {
                format!("{cur} {word}")
            };
            if text_width(&candidate, size, face) <= max_w {
                cur = candidate;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur = word;
            }
        }
        lines.push(cur);
    }
    lines
}

/// Maqueta los bloques en páginas de líneas posicionadas.
pub fn layout(blocks: &[PdfBlock]) -> Vec<Vec<PdfLine>> {
    let content_w = PAGE_W - 2.0 * MARGIN;
    let bottom = PAGE_H - MARGIN;
    let mut pages: Vec<Vec<PdfLine>> = vec![Vec::new()];
    let mut y = MARGIN;

    let put = |pages: &mut Vec<Vec<PdfLine>>,
               y: &mut f32,
               x: f32,
               size: f32,
               lead: f32,
               face: Face,
               text: String| {
        if *y + lead > bottom {
            pages.push(Vec::new());
            *y = MARGIN;
        }
        *y += lead;
        pages.last_mut().unwrap().push(PdfLine {
            x,
            y: *y - lead * 0.25,
            size,
            face,
            text,
        });
    };

    for b in blocks {
        match b {
            PdfBlock::Heading(level, t) => {
                let (size, gap) = match level {
                    1 => (22.0, 16.0),
                    2 => (17.0, 12.0),
                    3 => (14.0, 10.0),
                    _ => (12.0, 8.0),
                };
                y += gap;
                // Evita encabezados huérfanos al final de la página.
                if y + size * 3.0 > bottom {
                    pages.push(Vec::new());
                    y = MARGIN;
                }
                for l in wrap(&latin1(t), size, Face::Bold, content_w) {
                    put(&mut pages, &mut y, MARGIN, size, size * 1.3, Face::Bold, l);
                }
                y += 4.0;
            }
            PdfBlock::Para(t) => {
                for l in wrap(&latin1(t), 11.0, Face::Regular, content_w) {
                    put(&mut pages, &mut y, MARGIN, 11.0, 15.0, Face::Regular, l);
                }
                y += 7.0;
            }
            PdfBlock::Quote(t) => {
                for l in wrap(&latin1(t), 11.0, Face::Regular, content_w - 24.0) {
                    put(
                        &mut pages,
                        &mut y,
                        MARGIN + 24.0,
                        11.0,
                        15.0,
                        Face::Regular,
                        l,
                    );
                }
                y += 7.0;
            }
            PdfBlock::Code(lines) => {
                y += 2.0;
                for raw in lines {
                    let s = latin1(raw);
                    let max_chars = ((content_w - 12.0) / (9.0 * 0.6)) as usize;
                    let chars: Vec<char> = s.chars().collect();
                    if chars.is_empty() {
                        put(
                            &mut pages,
                            &mut y,
                            MARGIN + 6.0,
                            9.0,
                            12.0,
                            Face::Mono,
                            String::new(),
                        );
                    }
                    for chunk in chars.chunks(max_chars.max(1)) {
                        put(
                            &mut pages,
                            &mut y,
                            MARGIN + 6.0,
                            9.0,
                            12.0,
                            Face::Mono,
                            chunk.iter().collect(),
                        );
                    }
                }
                y += 8.0;
            }
            PdfBlock::Item {
                depth,
                marker,
                text,
            } => {
                let indent = 14.0 * (*depth as f32 + 1.0);
                let lines = wrap(
                    &latin1(text),
                    11.0,
                    Face::Regular,
                    content_w - indent - 14.0,
                );
                for (i, l) in lines.into_iter().enumerate() {
                    if i == 0 {
                        put(
                            &mut pages,
                            &mut y,
                            MARGIN + indent,
                            11.0,
                            15.0,
                            Face::Regular,
                            format!("{marker} {l}"),
                        );
                    } else {
                        put(
                            &mut pages,
                            &mut y,
                            MARGIN + indent + 14.0,
                            11.0,
                            15.0,
                            Face::Regular,
                            l,
                        );
                    }
                }
                y += 2.0;
            }
            PdfBlock::Rule => {
                y += 6.0;
                put(
                    &mut pages,
                    &mut y,
                    MARGIN,
                    11.0,
                    6.0,
                    Face::Regular,
                    "-".repeat(60),
                );
                y += 6.0;
            }
            PdfBlock::Table(rows) => {
                let ncols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let col_w = (content_w - 8.0) / ncols as f32;
                for (ri, r) in rows.iter().enumerate() {
                    let face = if ri == 0 { Face::Bold } else { Face::Regular };
                    let cells: Vec<Vec<String>> = (0..ncols)
                        .map(|i| {
                            wrap(
                                &latin1(r.get(i).map(String::as_str).unwrap_or("")),
                                10.0,
                                face,
                                col_w - 8.0,
                            )
                        })
                        .collect();
                    let h = cells.iter().map(Vec::len).max().unwrap_or(1);
                    for k in 0..h {
                        if y + 14.0 > bottom {
                            pages.push(Vec::new());
                            y = MARGIN;
                        }
                        let top = y;
                        for (ci, c) in cells.iter().enumerate() {
                            if let Some(l) = c.get(k) {
                                let mut yy = top;
                                put(
                                    &mut pages,
                                    &mut yy,
                                    MARGIN + 4.0 + ci as f32 * col_w,
                                    10.0,
                                    14.0,
                                    face,
                                    l.clone(),
                                );
                            }
                        }
                        y = top + 14.0;
                    }
                }
                y += 8.0;
            }
        }
    }
    pages
}

pub fn to_pdf(title: &str, md: &str) -> Vec<u8> {
    use printpdf::*;
    let pages = layout(&pdf_blocks(md));
    let mut doc = PdfDocument::new(title);
    let pdf_pages: Vec<PdfPage> = pages
        .iter()
        .map(|lines| {
            let mut ops = vec![Op::StartTextSection];
            for l in lines {
                let font = match l.face {
                    Face::Regular => BuiltinFont::Helvetica,
                    Face::Bold => BuiltinFont::HelveticaBold,
                    Face::Mono => BuiltinFont::Courier,
                };
                ops.push(Op::SetFont {
                    font: PdfFontHandle::Builtin(font),
                    size: Pt(l.size),
                });
                ops.push(Op::SetTextMatrix {
                    matrix: TextMatrix::Translate(Pt(l.x), Pt(PAGE_H - l.y)),
                });
                ops.push(Op::ShowText {
                    items: vec![TextItem::Text(l.text.clone())],
                });
            }
            ops.push(Op::EndTextSection);
            PdfPage::new(Mm(PAGE_W / 2.834_645_7), Mm(PAGE_H / 2.834_645_7), ops)
        })
        .collect();
    let mut warnings = Vec::new();
    doc.with_pages(pdf_pages)
        .save(&PdfSaveOptions::default(), &mut warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_basico_sin_metadatos() {
        let h = to_html(
            "T <x>",
            "---\ntitulo: secreto\n---\n# Hola\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] hecho\n",
        );
        assert!(h.contains("<h1>Hola</h1>"));
        assert!(h.contains("<table>"));
        assert!(h.contains("checked"));
        assert!(!h.contains("secreto"));
        assert!(h.contains("<title>T &lt;x&gt;</title>"));
        assert!(h.contains("prefers-color-scheme:dark"));
    }

    #[test]
    fn mermaid_sin_mmdc_queda_como_pre() {
        let h = to_html("t", "```mermaid\ngraph TD\nA-->B\n```\n");
        assert!(h.contains("class=\"mermaid\""));
        assert!(h.contains("A--&gt;B") || h.contains("<svg"));
    }

    #[test]
    fn bloques_pdf() {
        let b = pdf_blocks("# T\n\nPárrafo *uno*.\n\n1. a\n2. b\n\n```\ncod\n```\n\n---\n");
        assert_eq!(b[0], PdfBlock::Heading(1, "T".into()));
        assert_eq!(b[1], PdfBlock::Para("Párrafo uno.".into()));
        assert!(matches!(&b[2], PdfBlock::Item { marker, .. } if marker == "1."));
        assert!(matches!(&b[3], PdfBlock::Item { marker, .. } if marker == "2."));
        assert_eq!(b[4], PdfBlock::Code(vec!["cod".into()]));
        assert_eq!(b[5], PdfBlock::Rule);
    }

    #[test]
    fn listas_anidadas_no_mezclan_texto() {
        let b = pdf_blocks("- uno\n  - dentro\n- dos\n");
        let items: Vec<(usize, String)> = b
            .iter()
            .filter_map(|x| match x {
                PdfBlock::Item { depth, text, .. } => Some((*depth, text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            items,
            vec![(0, "uno".into()), (1, "dentro".into()), (0, "dos".into())]
        );
    }

    #[test]
    fn latin1_sustituye() {
        assert_eq!(latin1("canción — “x” 日"), "canción - \"x\" ?");
    }

    #[test]
    fn las_lineas_caben_en_el_ancho() {
        let texto = "palabra ".repeat(300);
        let pages = layout(&[PdfBlock::Para(texto)]);
        let max = PAGE_W - 2.0 * MARGIN;
        for p in &pages {
            for l in p {
                assert!(
                    text_width(&l.text, l.size, l.face) <= max + 0.5,
                    "{}",
                    l.text
                );
            }
        }
    }

    #[test]
    fn muchos_parrafos_pasan_de_pagina() {
        let blocks: Vec<PdfBlock> = (0..120)
            .map(|i| PdfBlock::Para(format!("línea número {i}")))
            .collect();
        let pages = layout(&blocks);
        assert!(pages.len() >= 3);
        for p in &pages {
            for l in p {
                assert!(l.y <= PAGE_H - MARGIN + 1.0 && l.y >= MARGIN);
            }
        }
    }

    #[test]
    fn el_pdf_generado_es_valido() {
        let pdf = to_pdf(
            "Prueba",
            "# Hola\n\ntexto con acentos: canción.\n\n```\ncódigo\n```\n",
        );
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf.len() > 500);
    }

    #[test]
    fn palabra_larga_se_parte() {
        let l = wrap(&"x".repeat(500), 11.0, Face::Regular, 200.0);
        assert!(l.len() > 1);
        assert!(l
            .iter()
            .all(|s| text_width(s, 11.0, Face::Regular) <= 200.5));
    }
}

#[cfg(test)]
mod salida_manual {
    /// Escribe un PDF y un HTML de muestra en $FOLIO_OUT (solo si la variable existe).
    #[test]
    fn escribe_muestras() {
        let Ok(dir) = std::env::var("FOLIO_OUT") else {
            return;
        };
        let mut md = std::fs::read_to_string("assets/ejemplo.md").unwrap();
        md.push_str("\n## Más\n\nPárrafo largo con acentos, ñ y «comillas». ");
        md.push_str(&"Texto de relleno que debe ajustarse al ancho de la página. ".repeat(12));
        md.push_str("\n\n1. uno\n2. dos\n   - anidado\n\n> cita larga que también se ajusta\n");
        std::fs::write(format!("{dir}/muestra.pdf"), super::to_pdf("Muestra", &md)).unwrap();
        std::fs::write(
            format!("{dir}/muestra.html"),
            super::to_html("Muestra", &md),
        )
        .unwrap();
    }
}
