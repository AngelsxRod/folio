//! Iconos de la interfaz: SVG de trazo fino dibujados para Folio. Se tiñen con el color
//! del tema al mostrarse, así que el color del trazo da igual.

use iced::widget::svg;
use iced::{Element, Length};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Files,
    Outline,
    Search,
    Settings,
    Folder,
    FolderOpen,
    File,
    ChevronRight,
    ChevronDown,
    Plus,
    Refresh,
    OpenFolder,
    Copy,
    Close,
    Book,
    Pencil,
    Columns,
    Check,
    Minimize,
    Maximize,
    Collapse,
    Logo,
}

fn source(icon: Icon) -> String {
    let body = match icon {
        Icon::Files => {
            r#"<path d="M14 3H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V7z"/><path d="M14 3v4h4"/><path d="M9 21h8a2 2 0 0 0 2-2V9"/>"#
        }
        Icon::Outline => {
            r#"<path d="M4 6h.01"/><path d="M8 6h12"/><path d="M7 12h.01"/><path d="M11 12h9"/><path d="M7 18h.01"/><path d="M11 18h9"/>"#
        }
        Icon::Search => r#"<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.2-4.2"/>"#,
        Icon::Settings => {
            r#"<circle cx="12" cy="12" r="3"/><path d="M12 2.8v2.4M12 18.8v2.4M2.8 12h2.4M18.8 12h2.4M5.5 5.5l1.7 1.7M16.8 16.8l1.7 1.7M5.5 18.5l1.7-1.7M16.8 7.2l1.7-1.7"/>"#
        }
        Icon::Folder => {
            r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2.2h7.4a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#
        }
        Icon::FolderOpen => {
            r#"<path d="M3.5 17.5v-10a2 2 0 0 1 2-2h3.6l2 2.2h6.4a2 2 0 0 1 2 2v1.3"/><path d="M3.5 17.5l2.3-6a1.5 1.5 0 0 1 1.4-1h13.3l-2.6 7a1.5 1.5 0 0 1-1.4 1H4.5z"/>"#
        }
        Icon::File => {
            r#"<path d="M13.5 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9z"/><path d="M13.5 3.5V9H19"/><path d="M8.5 13.5h7M8.5 16.5h5"/>"#
        }
        Icon::ChevronRight => r#"<path d="m9.5 6 6 6-6 6"/>"#,
        Icon::ChevronDown => r#"<path d="m6 9.5 6 6 6-6"/>"#,
        Icon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
        Icon::Refresh => r#"<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 4.5v4h-4"/>"#,
        Icon::OpenFolder => {
            r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2.2h7.4a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/><path d="M12 11v5M9.5 13.5h5"/>"#
        }
        Icon::Copy => {
            r#"<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>"#
        }
        Icon::Close => r#"<path d="m7 7 10 10M17 7 7 17"/>"#,
        Icon::Book => {
            r#"<path d="M4.5 5.5a1 1 0 0 1 1-1H10a2 2 0 0 1 2 2v13a1.6 1.6 0 0 0-1.6-1.6H4.5z"/><path d="M19.5 5.5a1 1 0 0 0-1-1H14a2 2 0 0 0-2 2v13a1.6 1.6 0 0 1 1.6-1.6h5.9z"/>"#
        }
        Icon::Pencil => r#"<path d="M15.5 5.5l3 3L9 18l-4 1 1-4z"/><path d="m13.5 7.5 3 3"/>"#,
        Icon::Columns => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M12 4.5v15"/>"#
        }
        Icon::Check => r#"<path d="m5.5 12.5 4 4 9-9"/>"#,
        Icon::Minimize => r#"<path d="M6.5 12h11"/>"#,
        Icon::Maximize => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="1.5"/>"#,
        Icon::Collapse => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M8.5 12h7"/>"#
        }
        Icon::Logo => {
            r#"<path d="M6.5 3.5h7.5l4.5 4.5v11a1.5 1.5 0 0 1-1.5 1.5h-10.5a1.5 1.5 0 0 1-1.5-1.5v-14a1.5 1.5 0 0 1 1.5-1.5z"/><path d="M8.5 16.5v-6l2.5 3 2.5-3v6"/><path d="M16 13.5v3m-1.3-1.3 1.3 1.3 1.3-1.3"/>"#
        }
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    )
}

/// Manejador del icono (se crea una vez y se reutiliza: iced cachea por id).
pub fn handle(icon: Icon) -> svg::Handle {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<Icon, svg::Handle>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(icon)
        .or_insert_with(|| svg::Handle::from_memory(source(icon).into_bytes()))
        .clone()
}

/// Icono de `size` píxeles teñido con `color`.
pub fn icon<'a, M: 'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, M> {
    svg(handle(i))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_svg_son_validos() {
        for i in [
            Icon::Files,
            Icon::Outline,
            Icon::Search,
            Icon::Settings,
            Icon::Folder,
            Icon::FolderOpen,
            Icon::File,
            Icon::ChevronRight,
            Icon::ChevronDown,
            Icon::Plus,
            Icon::Refresh,
            Icon::OpenFolder,
            Icon::Copy,
            Icon::Close,
            Icon::Book,
            Icon::Pencil,
            Icon::Columns,
            Icon::Check,
            Icon::Minimize,
            Icon::Maximize,
            Icon::Collapse,
            Icon::Logo,
        ] {
            let s = source(i);
            assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
            assert_eq!(s.matches('<').count(), s.matches('>').count());
        }
    }
}
