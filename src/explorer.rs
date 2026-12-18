//! Explorador de archivos de la barra lateral: árbol de la carpeta de trabajo con sus
//! subcarpetas y documentos de texto. Las carpetas se leen al desplegarlas y se guardan
//! en caché hasta que se pide refrescar.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const TEXT_EXT: [&str; 5] = ["md", "markdown", "mdown", "mkd", "txt"];
const SKIP_DIRS: [&str; 6] = [
    "node_modules",
    "target",
    "__pycache__",
    "venv",
    "dist",
    "build",
];
/// Más entradas que esto en una carpeta se recortan (con un aviso en la vista).
pub const MAX_ENTRIES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
}

pub fn is_text(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| TEXT_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Contenido de una carpeta: subcarpetas primero y luego documentos, por nombre.
pub fn list(dir: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let path = e.path();
            // `metadata` sigue enlaces simbólicos.
            let dir = std::fs::metadata(&path).ok()?.is_dir();
            if dir && SKIP_DIRS.contains(&name.as_str()) {
                return None;
            }
            if !dir && !is_text(&path) {
                return None;
            }
            Some(Entry { path, name, dir })
        })
        .collect();
    out.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.truncate(MAX_ENTRIES);
    out
}

#[derive(Debug, Default)]
pub struct Explorer {
    pub expanded: HashSet<PathBuf>,
    cache: HashMap<PathBuf, Vec<Entry>>,
}

/// Una fila visible del árbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'a> {
    pub depth: usize,
    pub entry: &'a Entry,
    pub open: bool,
}

impl Explorer {
    /// Lee las carpetas visibles que aún no están en caché.
    pub fn ensure(&mut self, root: &Path) {
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if !self.cache.contains_key(&dir) {
                let entries = list(&dir);
                self.cache.insert(dir.clone(), entries);
            }
            for e in &self.cache[&dir] {
                if e.dir && self.expanded.contains(&e.path) {
                    stack.push(e.path.clone());
                }
            }
        }
    }

    pub fn toggle(&mut self, dir: &Path) {
        if !self.expanded.remove(dir) {
            self.expanded.insert(dir.to_path_buf());
        }
    }

    /// Despliega las carpetas que llevan hasta `file`, si está dentro de `root`.
    pub fn reveal(&mut self, root: &Path, file: &Path) {
        let Ok(rel) = file.strip_prefix(root) else {
            return;
        };
        let mut cur = root.to_path_buf();
        let parts: Vec<_> = rel.components().collect();
        for c in parts.iter().take(parts.len().saturating_sub(1)) {
            cur.push(c);
            self.expanded.insert(cur.clone());
        }
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
    }

    /// Filas visibles del árbol bajo `root`, en orden.
    pub fn rows(&self, root: &Path) -> Vec<Row<'_>> {
        let mut out = Vec::new();
        self.push_rows(root, 0, &mut out);
        out
    }

    fn push_rows<'a>(&'a self, dir: &Path, depth: usize, out: &mut Vec<Row<'a>>) {
        let Some(entries) = self.cache.get(dir) else {
            return;
        };
        for e in entries {
            let open = e.dir && self.expanded.contains(&e.path);
            out.push(Row {
                depth,
                entry: e,
                open,
            });
            if open {
                self.push_rows(&e.path, depth + 1, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Árbol de prueba en una carpeta propia de cada test (corren en paralelo).
    fn tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("folio-explorer-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["docs/guias", "node_modules/x", ".git", "Zeta"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        for f in [
            "README.md",
            "notas.txt",
            "foto.png",
            ".oculto.md",
            "docs/a.md",
            "docs/guias/b.markdown",
        ] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        d
    }

    #[test]
    fn lista_carpetas_y_documentos() {
        let d = tree("lista");
        let names: Vec<String> = list(&d).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["docs", "Zeta", "notas.txt", "README.md"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn arbol_desplegable() {
        let d = tree("arbol");
        let mut x = Explorer::default();
        x.ensure(&d);
        assert_eq!(x.rows(&d).len(), 4);
        x.reveal(&d, &d.join("docs/guias/b.markdown"));
        x.ensure(&d);
        let rows: Vec<(usize, String)> = x
            .rows(&d)
            .iter()
            .map(|r| (r.depth, r.entry.name.clone()))
            .collect();
        assert_eq!(
            rows,
            [
                (0, "docs".to_string()),
                (1, "guias".to_string()),
                (2, "b.markdown".to_string()),
                (1, "a.md".to_string()),
                (0, "Zeta".to_string()),
                (0, "notas.txt".to_string()),
                (0, "README.md".to_string()),
            ]
        );
        x.toggle(&d.join("docs"));
        x.ensure(&d);
        assert_eq!(x.rows(&d).len(), 4);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
