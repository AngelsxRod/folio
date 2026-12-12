//! Búsqueda y reemplazo sobre texto, por líneas (las coincidencias no cruzan líneas).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub line: usize,
    /// Desplazamientos en bytes dentro de la línea.
    pub start: usize,
    pub end: usize,
}

fn line_matches(line: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let (hay, needle) = if case_sensitive {
        (line.to_string(), query.to_string())
    } else {
        let (h, n) = (line.to_lowercase(), query.to_lowercase());
        // Si el pasaje a minúsculas cambia longitudes, los desplazamientos no valen.
        if h.len() == line.len() && n.len() == query.len() {
            (h, n)
        } else {
            (line.to_string(), query.to_string())
        }
    };
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = hay[from..].find(&needle) {
        let start = from + i;
        let end = start + needle.len();
        out.push((start, end));
        from = end;
    }
    out
}

pub fn find_all(text: &str, query: &str, case_sensitive: bool) -> Vec<Match> {
    text.split('\n')
        .enumerate()
        .flat_map(|(line, l)| {
            line_matches(l, query, case_sensitive)
                .into_iter()
                .map(move |(start, end)| Match { line, start, end })
        })
        .collect()
}

/// Reemplaza todas las coincidencias; devuelve el texto nuevo y cuántas hubo.
pub fn replace_all(text: &str, query: &str, with: &str, case_sensitive: bool) -> (String, usize) {
    let mut count = 0;
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            let ms = line_matches(l, query, case_sensitive);
            if ms.is_empty() {
                return l.to_string();
            }
            let mut out = String::with_capacity(l.len());
            let mut last = 0;
            for (s, e) in ms {
                out.push_str(&l[last..s]);
                out.push_str(with);
                last = e;
                count += 1;
            }
            out.push_str(&l[last..]);
            out
        })
        .collect();
    (lines.join("\n"), count)
}

/// Índice de la coincidencia siguiente (o anterior) a partir de `from`
/// (línea, columna), dando la vuelta al llegar al final.
pub fn step(matches: &[Match], from: (usize, usize), forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        matches
            .iter()
            .position(|m| (m.line, m.start) >= from)
            .or(Some(0))
    } else {
        matches
            .iter()
            .rposition(|m| (m.line, m.end) <= from)
            .or(Some(matches.len() - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encuentra_sin_distinguir_mayusculas() {
        let m = find_all("Hola hola\nHOLA", "hola", false);
        assert_eq!(m.len(), 3);
        assert_eq!(
            m[1],
            Match {
                line: 0,
                start: 5,
                end: 9
            }
        );
        assert_eq!(m[2].line, 1);
        assert_eq!(find_all("Hola hola", "hola", true).len(), 1);
    }

    #[test]
    fn consulta_vacia_no_coincide() {
        assert!(find_all("abc", "", false).is_empty());
    }

    #[test]
    fn acentos_y_bytes() {
        let m = find_all("canción canción", "canción", true);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].start, "canción ".len());
    }

    #[test]
    fn reemplaza_todo() {
        let (t, n) = replace_all("a b a\na", "a", "xx", true);
        assert_eq!(t, "xx b xx\nxx");
        assert_eq!(n, 3);
    }

    #[test]
    fn navegacion_circular() {
        let m = find_all("a a a", "a", true);
        assert_eq!(step(&m, (0, 0), true), Some(0));
        assert_eq!(step(&m, (0, 1), true), Some(1));
        assert_eq!(step(&m, (0, 5), true), Some(0));
        assert_eq!(step(&m, (0, 4), false), Some(1));
        assert_eq!(step(&m, (0, 0), false), Some(2));
    }
}
