//! Diagramas Mermaid mediante la herramienta externa opcional `mmdc`.
//! Sin `mmdc`, los bloques ```mermaid se muestran como código.
//! (LaTeX no se renderiza: los bloques `math`/`latex` y `$$…$$` se ven como código.)

use crate::files;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Rango en bytes de la valla completa (incluye las líneas ``` ).
    pub range: std::ops::Range<usize>,
    pub code: String,
}

/// Localiza los bloques ```mermaid del texto.
pub fn extract(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut pos = 0;
    let mut open: Option<(usize, usize, String)> = None; // (inicio, longitud valla, código)
    for line in text.split_inclusive('\n') {
        let t = line.trim_end_matches(['\n', '\r']);
        let tt = t.trim_start();
        let run = tt.bytes().take_while(|c| *c == b'`').count();
        match &mut open {
            None => {
                if run >= 3 && tt[run..].trim().eq_ignore_ascii_case("mermaid") {
                    open = Some((pos, run, String::new()));
                }
            }
            Some((start, n, code)) => {
                if run >= *n && tt[run..].trim().is_empty() {
                    out.push(Block {
                        range: *start..pos + line.len(),
                        code: std::mem::take(code),
                    });
                    open = None;
                } else {
                    code.push_str(line);
                }
            }
        }
        pos += line.len();
    }
    out
}

pub fn cache_dir() -> PathBuf {
    files::state_dir().join("diagrams")
}

pub fn cache_path(code: &str) -> PathBuf {
    cache_dir().join(format!("{:016x}.svg", files::hash_str(code)))
}

/// Sustituye los diagramas ya renderizados por una imagen; el resto queda como código.
pub fn substitute(text: &str) -> String {
    if !text.contains("mermaid") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for b in extract(text) {
        let p = cache_path(&b.code);
        if p.exists() {
            out.push_str(&text[last..b.range.start]);
            out.push_str(&format!("![mermaid]({})\n", p.display()));
            last = b.range.end;
        }
    }
    out.push_str(&text[last..]);
    out
}

pub fn mmdc_available() -> bool {
    Command::new("mmdc")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Renderiza un diagrama a SVG y lo deja en la caché. Bloquea hasta 30 s.
pub fn render(code: &str) -> Option<PathBuf> {
    let out = cache_path(code);
    if out.exists() {
        return Some(out);
    }
    std::fs::create_dir_all(cache_dir()).ok()?;
    let input = cache_dir().join(format!("{:016x}.mmd", files::hash_str(code)));
    std::fs::write(&input, code).ok()?;
    let mut child = Command::new("mmdc")
        .args(["-q", "-i"])
        .arg(&input)
        .arg("-o")
        .arg(&out)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(30) => {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                break false;
            }
        }
    };
    let _ = std::fs::remove_file(&input);
    (ok && out.exists()).then_some(out)
}

/// Diagramas del texto que aún no están en la caché.
pub fn pending(text: &str) -> Vec<String> {
    if !text.contains("mermaid") {
        return Vec::new();
    }
    extract(text)
        .into_iter()
        .map(|b| b.code)
        .filter(|c| !cache_path(c).exists())
        .collect()
}

pub fn read_svg(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_bloques_mermaid() {
        let t = "intro\n```mermaid\ngraph TD\nA-->B\n```\ntexto\n```rust\nfn x(){}\n```\n";
        let b = extract(t);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].code, "graph TD\nA-->B\n");
        assert_eq!(&t[b[0].range.clone()], "```mermaid\ngraph TD\nA-->B\n```\n");
    }

    #[test]
    fn sin_cierre_no_es_bloque() {
        assert!(extract("```mermaid\ngraph TD\n").is_empty());
    }

    #[test]
    fn sin_cache_el_texto_no_cambia() {
        let t = "```mermaid\ngraph LR\nX-->Y_no_cacheado_unico_123\n```\n";
        assert_eq!(substitute(t), t);
        assert_eq!(pending(t).len(), 1);
    }
}
