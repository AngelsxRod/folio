//! Formato Markdown: funciones puras sobre texto (se aplican al editor desde `document.rs`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inline {
    Bold,
    Italic,
    Strike,
    Code,
}

impl Inline {
    pub fn marker(self) -> &'static str {
        match self {
            Inline::Bold => "**",
            Inline::Italic => "*",
            Inline::Strike => "~~",
            Inline::Code => "`",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Heading(u8),
    Bullet,
    Numbered,
    Task,
    Quote,
}

/// Envuelve (o desenvuelve) la selección. Devuelve el texto nuevo y cuántos
/// caracteres hay que retroceder el cursor (para dejarlo entre los marcadores).
pub fn toggle_inline(sel: &str, kind: Inline) -> (String, usize) {
    let m = kind.marker();
    let ml = m.chars().count();
    if sel.is_empty() {
        return (format!("{m}{m}"), ml);
    }
    if sel.len() >= 2 * m.len() && sel.starts_with(m) && sel.ends_with(m) {
        return (sel[m.len()..sel.len() - m.len()].to_string(), 0);
    }
    (format!("{m}{sel}{m}"), 0)
}

pub fn make_link(sel: &str) -> String {
    let text = if sel.is_empty() { "texto" } else { sel };
    format!("[{text}](https://)")
}

/// Quita marcas de bloque (encabezado, lista, tarea, cita) conservando la sangría.
fn split_prefix(line: &str) -> (&str, &str) {
    let indent_len = line.len() - line.trim_start().len();
    let (indent, rest) = line.split_at(indent_len);
    let mut r = rest;
    loop {
        let before = r;
        if let Some(x) = r.strip_prefix("> ") {
            r = x;
        }
        let hashes = r.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && r[hashes..].starts_with(' ') {
            r = &r[hashes + 1..];
        }
        for p in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ "] {
            if let Some(x) = r.strip_prefix(p) {
                r = x;
                break;
            }
        }
        let digits = r.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && r[digits..].starts_with(". ") {
            r = &r[digits + 2..];
        }
        if r == before {
            break;
        }
    }
    (indent, r)
}

fn has_prefix(line: &str, kind: Block) -> bool {
    let (_, rest) = (
        &line[..line.len() - line.trim_start().len()],
        line.trim_start(),
    );
    match kind {
        Block::Heading(n) => {
            let hashes = rest.chars().take_while(|c| *c == '#').count();
            hashes == n as usize && rest[hashes..].starts_with(' ')
        }
        Block::Bullet => ["- ", "* ", "+ "].iter().any(|p| rest.starts_with(p)) && !is_task(rest),
        Block::Numbered => {
            let d = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            d > 0 && rest[d..].starts_with(". ")
        }
        Block::Task => is_task(rest),
        Block::Quote => rest.starts_with("> "),
    }
}

fn is_task(rest: &str) -> bool {
    rest.starts_with("- [ ] ") || rest.starts_with("- [x] ") || rest.starts_with("- [X] ")
}

/// Aplica (o quita, si todas las líneas no vacías ya lo tienen) un formato de bloque.
pub fn toggle_block(lines: &[String], kind: Block) -> Vec<String> {
    let non_empty = |l: &&String| !l.trim().is_empty();
    let all_have = lines.iter().filter(non_empty).count() > 0
        && lines.iter().filter(non_empty).all(|l| has_prefix(l, kind));
    let mut n = 0;
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() && lines.len() > 1 {
                return l.clone();
            }
            let (indent, rest) = split_prefix(l);
            if all_have {
                return format!("{indent}{rest}");
            }
            n += 1;
            let prefix = match kind {
                Block::Heading(h) => format!("{} ", "#".repeat(h as usize)),
                Block::Bullet => "- ".into(),
                Block::Numbered => format!("{n}. "),
                Block::Task => "- [ ] ".into(),
                Block::Quote => "> ".into(),
            };
            format!("{indent}{prefix}{rest}")
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListEnter {
    /// Insertar este prefijo en la línea nueva.
    Continue(String),
    /// El elemento está vacío: terminar la lista (quitar la marca).
    End,
}

/// Decide qué hace Enter al final de una línea de lista/cita.
pub fn list_enter(line: &str) -> Option<ListEnter> {
    let indent_len = line.len() - line.trim_start().len();
    let (indent, rest) = line.split_at(indent_len);
    let candidates: [(&str, &str); 6] = [
        ("- [ ] ", "- [ ] "),
        ("- [x] ", "- [ ] "),
        ("- [X] ", "- [ ] "),
        ("- ", "- "),
        ("* ", "* "),
        ("> ", "> "),
    ];
    for (mark, next) in candidates {
        if let Some(body) = rest.strip_prefix(mark) {
            return Some(if body.trim().is_empty() {
                ListEnter::End
            } else {
                ListEnter::Continue(format!("{indent}{next}"))
            });
        }
    }
    if let Some(body) = rest.strip_prefix("+ ") {
        return Some(if body.trim().is_empty() {
            ListEnter::End
        } else {
            ListEnter::Continue(format!("{indent}+ "))
        });
    }
    let d = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && rest[d..].starts_with(". ") {
        let body = &rest[d + 2..];
        return Some(if body.trim().is_empty() {
            ListEnter::End
        } else {
            let n: u64 = rest[..d].parse().unwrap_or(0);
            ListEnter::Continue(format!("{indent}{}. ", n + 1))
        });
    }
    None
}

pub fn table_template(rows: usize, cols: usize) -> String {
    let row = |s: &str| format!("| {} |", vec![s; cols].join(" | "));
    let mut out = vec![row("Columna"), row("---")];
    for _ in 0..rows {
        out.push(row("   "));
    }
    out.join("\n")
}

fn split_cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for c in t.chars() {
        if esc {
            cur.push(c);
            esc = false;
        } else if c == '\\' {
            cur.push(c);
            esc = true;
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':') && c.contains('-'))
}

/// Líneas contiguas que forman la tabla que contiene `idx`.
pub fn table_range(lines: &[&str], idx: usize) -> Option<(usize, usize)> {
    let is_row = |l: &str| l.contains('|') && !l.trim().is_empty();
    if idx >= lines.len() || !is_row(lines[idx]) {
        return None;
    }
    let mut s = idx;
    while s > 0 && is_row(lines[s - 1]) {
        s -= 1;
    }
    let mut e = idx;
    while e + 1 < lines.len() && is_row(lines[e + 1]) {
        e += 1;
    }
    (e > s).then_some((s, e))
}

/// Alinea las columnas de una tabla Markdown.
pub fn align_table(lines: &[&str]) -> Vec<String> {
    let rows: Vec<Vec<String>> = lines.iter().map(|l| split_cells(l)).collect();
    let ncols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![3usize; ncols];
    for r in rows.iter().filter(|r| !is_separator(r)) {
        for (i, c) in r.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    rows.iter()
        .map(|r| {
            let sep = is_separator(r);
            let cells: Vec<String> = (0..ncols)
                .map(|i| {
                    let c = r.get(i).map(String::as_str).unwrap_or("");
                    let w = widths[i];
                    if sep {
                        let left = c.starts_with(':');
                        let right = c.ends_with(':') && c.len() > 1;
                        let mut d = "-".repeat(w);
                        if left {
                            d.replace_range(0..1, ":");
                        }
                        if right {
                            d.replace_range(w - 1..w, ":");
                        }
                        d
                    } else {
                        format!("{c}{}", " ".repeat(w - c.chars().count()))
                    }
                })
                .collect();
            format!("| {} |", cells.join(" | "))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn negrita_envuelve_y_desenvuelve() {
        assert_eq!(toggle_inline("hola", Inline::Bold), ("**hola**".into(), 0));
        assert_eq!(toggle_inline("**hola**", Inline::Bold), ("hola".into(), 0));
        assert_eq!(toggle_inline("", Inline::Italic), ("**".into(), 1));
        assert_eq!(toggle_inline("", Inline::Bold), ("****".into(), 2));
        assert_eq!(toggle_inline("x", Inline::Code).0, "`x`");
    }

    #[test]
    fn enlace() {
        assert_eq!(make_link("web"), "[web](https://)");
        assert_eq!(make_link(""), "[texto](https://)");
    }

    #[test]
    fn lista_con_vinetas_multilinea() {
        let out = toggle_block(&v(&["uno", "dos"]), Block::Bullet);
        assert_eq!(out, v(&["- uno", "- dos"]));
        assert_eq!(toggle_block(&out, Block::Bullet), v(&["uno", "dos"]));
    }

    #[test]
    fn numerada_y_cambio_de_tipo() {
        let out = toggle_block(&v(&["- a", "- b"]), Block::Numbered);
        assert_eq!(out, v(&["1. a", "2. b"]));
    }

    #[test]
    fn encabezados() {
        assert_eq!(
            toggle_block(&v(&["Título"]), Block::Heading(2)),
            v(&["## Título"])
        );
        assert_eq!(
            toggle_block(&v(&["## Título"]), Block::Heading(2)),
            v(&["Título"])
        );
        assert_eq!(
            toggle_block(&v(&["## Título"]), Block::Heading(1)),
            v(&["# Título"])
        );
    }

    #[test]
    fn tarea_cita_y_sangria() {
        assert_eq!(toggle_block(&v(&["  x"]), Block::Task), v(&["  - [ ] x"]));
        assert_eq!(toggle_block(&v(&["x"]), Block::Quote), v(&["> x"]));
    }

    #[test]
    fn enter_continua_listas() {
        assert_eq!(list_enter("- a"), Some(ListEnter::Continue("- ".into())));
        assert_eq!(
            list_enter("  3. a"),
            Some(ListEnter::Continue("  4. ".into()))
        );
        assert_eq!(
            list_enter("- [x] hecho"),
            Some(ListEnter::Continue("- [ ] ".into()))
        );
        assert_eq!(list_enter("- "), Some(ListEnter::End));
        assert_eq!(list_enter("> cita"), Some(ListEnter::Continue("> ".into())));
        assert_eq!(list_enter("texto"), None);
    }

    #[test]
    fn tabla_se_alinea() {
        let t = ["|a|bb|", "|-|:-:|", "|ccc|d|"];
        let out = align_table(&t);
        assert_eq!(out[0], "| a   | bb  |");
        assert_eq!(out[1], "| --- | :-: |");
        assert_eq!(out[2], "| ccc | d   |");
    }

    #[test]
    fn rango_de_tabla() {
        let l = ["texto", "| a | b |", "|---|---|", "| 1 | 2 |", "", "otro"];
        assert_eq!(table_range(&l, 2), Some((1, 3)));
        assert_eq!(table_range(&l, 0), None);
    }

    #[test]
    fn plantilla_de_tabla() {
        let t = table_template(2, 3);
        assert_eq!(t.lines().count(), 4);
        assert!(t.lines().nth(1).unwrap().contains("---"));
    }
}
