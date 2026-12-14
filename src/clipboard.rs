//! Pegar imágenes del portapapeles: en macOS con `NSPasteboard`; en Linux con
//! `wl-paste` o `xclip` si están instalados.

use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const PNG_MAGIC: [u8; 4] = [0x89, b'P', b'N', b'G'];

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.len() > 8 && bytes[..4] == PNG_MAGIC
}

#[cfg(target_os = "macos")]
fn clipboard_png() -> Option<Vec<u8>> {
    crate::macos::clipboard_png().filter(|b| is_png(b))
}

#[cfg(not(target_os = "macos"))]
fn clipboard_png() -> Option<Vec<u8>> {
    let attempts: [(&str, &[&str]); 2] = [
        ("wl-paste", &["--type", "image/png"]),
        (
            "xclip",
            &["-selection", "clipboard", "-t", "image/png", "-o"],
        ),
    ];
    attempts.iter().find_map(|(cmd, args)| {
        let out = Command::new(cmd).args(*args).output().ok()?;
        (out.status.success() && is_png(&out.stdout)).then_some(out.stdout)
    })
}

/// Guarda la imagen en `<dir>/assets/` y devuelve la ruta relativa para el Markdown.
pub fn paste_image(dir: &Path) -> Result<String, String> {
    let bytes = clipboard_png().ok_or_else(|| "sin imagen".to_string())?;
    save_png(dir, &bytes)
}

pub fn save_png(dir: &Path, bytes: &[u8]) -> Result<String, String> {
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut name = format!("imagen-{stamp}.png");
    let mut n = 1;
    while assets.join(&name).exists() {
        name = format!("imagen-{stamp}-{n}.png");
        n += 1;
    }
    std::fs::write(assets.join(&name), bytes).map_err(|e| e.to_string())?;
    Ok(format!("assets/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_png() {
        assert!(is_png(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0]));
        assert!(!is_png(b"GIF89a....."));
        assert!(!is_png(&[]));
    }

    #[test]
    fn guarda_sin_pisar_archivos() {
        let d = std::env::temp_dir().join(format!("folio-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2];
        let a = save_png(&d, &png).unwrap();
        let b = save_png(&d, &png).unwrap();
        assert_ne!(a, b);
        assert!(d.join(&a).exists() && d.join(&b).exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
