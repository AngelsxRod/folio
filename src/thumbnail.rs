//! Miniaturas para el gestor de archivos: `folio --thumbnail <entrada.md> <salida.png> <tamaño>`.
//! Dibuja la estructura del documento (títulos, párrafos, listas, código, tablas) sobre una hoja.

use crate::export::{pdf_blocks, PdfBlock};
use image::{Rgba, RgbaImage};

const PAGE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BORDER: Rgba<u8> = Rgba([214, 218, 224, 255]);
const HEADING: Rgba<u8> = Rgba([37, 99, 235, 255]);
const TEXT: Rgba<u8> = Rgba([160, 166, 176, 255]);
const CODE_BG: Rgba<u8> = Rgba([236, 239, 243, 255]);
const BULLET: Rgba<u8> = Rgba([37, 99, 235, 255]);

fn rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, c: Rgba<u8>) {
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = (x.round() as i64, y.round() as i64);
    let (x1, y1) = (
        (x + w).round() as i64,
        (y + h).round().max(y.round() + 1.0) as i64,
    );
    for yy in y0.max(0)..y1.min(ih) {
        for xx in x0.max(0)..x1.min(iw) {
            img.put_pixel(xx as u32, yy as u32, c);
        }
    }
}

/// Anchura relativa (0..1) de una línea según la longitud del texto.
fn bar(len: usize) -> f32 {
    (len as f32 / 70.0).clamp(0.15, 1.0)
}

pub fn render(md: &str, size: u32) -> RgbaImage {
    let size = size.clamp(16, 1024);
    let s = size as f32;
    let mut img = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    let margin = s * 0.06;
    rect(
        &mut img,
        margin,
        margin * 0.6,
        s - 2.0 * margin,
        s - 1.2 * margin,
        BORDER,
    );
    rect(
        &mut img,
        margin + 1.0,
        margin * 0.6 + 1.0,
        s - 2.0 * margin - 2.0,
        s - 1.2 * margin - 2.0,
        PAGE,
    );

    let pad = s * 0.12;
    let (left, width) = (pad, s - 2.0 * pad);
    let bottom = s - pad * 0.9;
    let unit = (s / 64.0).max(1.0); // grosor de línea de texto
    let mut y = pad * 0.9;

    for b in pdf_blocks(md) {
        if y > bottom {
            break;
        }
        match b {
            PdfBlock::Heading(level, t) => {
                let h = unit * (3.4 - level.min(4) as f32 * 0.35);
                rect(&mut img, left, y, width * bar(t.len()).max(0.3), h, HEADING);
                y += h + unit * 2.4;
            }
            PdfBlock::Para(t) | PdfBlock::Quote(t) => {
                let lines = (t.len() / 70 + 1).min(4);
                for i in 0..lines {
                    let w = if i + 1 == lines {
                        bar(t.len() % 70 + 20)
                    } else {
                        1.0
                    };
                    rect(&mut img, left, y, width * w, unit * 1.3, TEXT);
                    y += unit * 2.6;
                }
                y += unit * 1.4;
            }
            PdfBlock::Item { depth, text, .. } => {
                let ind = depth as f32 * unit * 3.0;
                rect(&mut img, left + ind, y, unit * 1.5, unit * 1.5, BULLET);
                rect(
                    &mut img,
                    left + ind + unit * 3.0,
                    y,
                    (width - ind - unit * 3.0) * bar(text.len()),
                    unit * 1.3,
                    TEXT,
                );
                y += unit * 2.6;
            }
            PdfBlock::Code(lines) => {
                let h = (lines.len().min(5) as f32) * unit * 2.4 + unit * 2.0;
                rect(&mut img, left, y, width, h, CODE_BG);
                for (i, l) in lines.iter().take(5).enumerate() {
                    rect(
                        &mut img,
                        left + unit * 1.5,
                        y + unit + i as f32 * unit * 2.4,
                        (width - unit * 3.0) * bar(l.len()),
                        unit * 1.2,
                        TEXT,
                    );
                }
                y += h + unit * 2.0;
            }
            PdfBlock::Table(rows) => {
                for (ri, r) in rows.iter().take(5).enumerate() {
                    rect(
                        &mut img,
                        left,
                        y,
                        width,
                        unit * 2.6,
                        if ri == 0 { CODE_BG } else { PAGE },
                    );
                    rect(&mut img, left, y + unit * 2.6, width, 1.0, BORDER);
                    let n = r.len().max(1) as f32;
                    for c in 0..r.len() {
                        rect(
                            &mut img,
                            left + width * c as f32 / n + unit,
                            y + unit * 0.7,
                            width / n * 0.5,
                            unit * 1.2,
                            TEXT,
                        );
                    }
                    y += unit * 2.6 + 1.0;
                }
                y += unit * 2.0;
            }
            PdfBlock::Rule => {
                rect(&mut img, left, y + unit, width, 1.0, BORDER);
                y += unit * 3.0;
            }
        }
    }
    img
}

/// Interpreta los argumentos de la línea de comandos. `Some(código)` si era una miniatura.
pub fn cli(args: &[String]) -> Option<i32> {
    if args.first().map(String::as_str) != Some("--thumbnail") {
        return None;
    }
    let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
        eprintln!("uso: folio --thumbnail <entrada.md> <salida.png> [tamaño]");
        return Some(2);
    };
    let size = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(256);
    let Ok(md) = std::fs::read_to_string(input) else {
        eprintln!("no se pudo leer {input}");
        return Some(1);
    };
    match render(&md, size).save_with_format(output, image::ImageFormat::Png) {
        Ok(()) => Some(0),
        Err(e) => {
            eprintln!("no se pudo escribir {output}: {e}");
            Some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_miniatura_tiene_el_tamano_pedido_y_contenido() {
        let img = render(
            "# Título\n\nTexto largo.\n\n- a\n- b\n\n```\ncódigo\n```\n",
            128,
        );
        assert_eq!((img.width(), img.height()), (128, 128));
        let hojas = img.pixels().filter(|p| **p == PAGE).count();
        let titulos = img.pixels().filter(|p| **p == HEADING).count();
        assert!(hojas > 1000 && titulos > 20);
    }

    #[test]
    fn documentos_vacios_o_enormes_no_fallan() {
        assert_eq!(render("", 64).width(), 64);
        let grande = "# T\n\n".to_string() + &"palabra ".repeat(50_000);
        assert_eq!(render(&grande, 64).height(), 64);
        assert_eq!(render("x", 1).width(), 16); // tamaño acotado
    }

    #[test]
    fn cli_escribe_un_png_valido() {
        let dir = std::env::temp_dir().join(format!("folio-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (i, o) = (dir.join("a.md"), dir.join("a.png"));
        std::fs::write(&i, "# Hola\n\ntexto").unwrap();
        let args: Vec<String> = [
            "--thumbnail",
            i.to_str().unwrap(),
            o.to_str().unwrap(),
            "96",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(cli(&args), Some(0));
        assert!(crate::clipboard::is_png(&std::fs::read(&o).unwrap()));
        assert_eq!(cli(&["--otra".to_string()]), None);
        assert_eq!(cli(&["--thumbnail".to_string()]), Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
