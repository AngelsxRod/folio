//! Paleta de comandos: registro de acciones buscables.

use crate::i18n::{Lang, S};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Open,
    NewTab,
    CloseTab,
    Save,
    SaveAs,
    ToggleEdit,
    Split,
    Find,
    Theme,
    Settings,
    Toc,
    Focus,
    ExportHtml,
    ExportPdf,
    PasteImage,
    Undo,
    Redo,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    H1,
    H2,
    H3,
    Bullet,
    Numbered,
    Task,
    Quote,
    Table,
    AlignTable,
    Language,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    OpenFolder,
    Quit,
    Cut,
    Copy,
    CopyMarkdown,
    Paste,
    SelectAll,
    Sidebar,
    Explorer,
    About,
}

pub const ALL: [Cmd; 45] = [
    Cmd::Open,
    Cmd::OpenFolder,
    Cmd::NewTab,
    Cmd::CloseTab,
    Cmd::Save,
    Cmd::SaveAs,
    Cmd::ToggleEdit,
    Cmd::Split,
    Cmd::Find,
    Cmd::Theme,
    Cmd::Settings,
    Cmd::Toc,
    Cmd::Focus,
    Cmd::ExportHtml,
    Cmd::ExportPdf,
    Cmd::PasteImage,
    Cmd::Undo,
    Cmd::Redo,
    Cmd::Bold,
    Cmd::Italic,
    Cmd::Strike,
    Cmd::Code,
    Cmd::Link,
    Cmd::H1,
    Cmd::H2,
    Cmd::H3,
    Cmd::Bullet,
    Cmd::Numbered,
    Cmd::Task,
    Cmd::Quote,
    Cmd::Table,
    Cmd::AlignTable,
    Cmd::Language,
    Cmd::ZoomIn,
    Cmd::ZoomOut,
    Cmd::ZoomReset,
    Cmd::Cut,
    Cmd::Copy,
    Cmd::CopyMarkdown,
    Cmd::Paste,
    Cmd::SelectAll,
    Cmd::Sidebar,
    Cmd::Explorer,
    Cmd::About,
    Cmd::Quit,
];

impl Cmd {
    pub fn label(self, l: Lang) -> &'static str {
        match self {
            Cmd::Open => S::CmdOpen,
            Cmd::NewTab => S::CmdNewTab,
            Cmd::CloseTab => S::CmdCloseTab,
            Cmd::Save => S::CmdSave,
            Cmd::SaveAs => S::CmdSaveAs,
            Cmd::ToggleEdit => S::CmdToggleEdit,
            Cmd::Split => S::CmdSplit,
            Cmd::Find => S::CmdFind,
            Cmd::Theme => S::CmdTheme,
            Cmd::Settings => S::CmdSettings,
            Cmd::Toc => S::CmdToc,
            Cmd::Focus => S::CmdFocus,
            Cmd::ExportHtml => S::CmdExportHtml,
            Cmd::ExportPdf => S::CmdExportPdf,
            Cmd::PasteImage => S::CmdPasteImage,
            Cmd::Undo => S::CmdUndo,
            Cmd::Redo => S::CmdRedo,
            Cmd::Bold => S::CmdBold,
            Cmd::Italic => S::CmdItalic,
            Cmd::Strike => S::CmdStrike,
            Cmd::Code => S::CmdCode,
            Cmd::Link => S::CmdLink,
            Cmd::H1 => S::CmdH1,
            Cmd::H2 => S::CmdH2,
            Cmd::H3 => S::CmdH3,
            Cmd::Bullet => S::CmdBullet,
            Cmd::Numbered => S::CmdNumbered,
            Cmd::Task => S::CmdTask,
            Cmd::Quote => S::CmdQuote,
            Cmd::Table => S::CmdTable,
            Cmd::AlignTable => S::CmdAlignTable,
            Cmd::Language => S::CmdLanguage,
            Cmd::ZoomIn => S::CmdZoomIn,
            Cmd::ZoomOut => S::CmdZoomOut,
            Cmd::ZoomReset => S::CmdZoomReset,
            Cmd::OpenFolder => S::CmdOpenFolder,
            Cmd::Quit => S::CmdQuit,
            Cmd::Cut => S::CmdCut,
            Cmd::Copy => S::CmdCopy,
            Cmd::CopyMarkdown => S::CmdCopyMarkdown,
            Cmd::Paste => S::CmdPaste,
            Cmd::SelectAll => S::CmdSelectAll,
            Cmd::Sidebar => S::CmdSidebar,
            Cmd::Explorer => S::CmdExplorer,
            Cmd::About => S::CmdAbout,
        }
        .get(l)
    }

    /// Atajo tal como se muestra en la plataforma actual («Ctrl+S» o «⌘S»).
    pub fn shortcut(self) -> String {
        let s = self.shortcut_linux();
        if cfg!(target_os = "macos") {
            to_mac(s)
        } else {
            s.to_string()
        }
    }

    fn shortcut_linux(self) -> &'static str {
        match self {
            Cmd::Open => "Ctrl+O",
            Cmd::NewTab => "Ctrl+T",
            Cmd::CloseTab => "Ctrl+W",
            Cmd::Save => "Ctrl+S",
            Cmd::SaveAs => "Ctrl+Shift+S",
            Cmd::ToggleEdit => "Ctrl+E",
            Cmd::Split => "Ctrl+Shift+E",
            Cmd::Find => "Ctrl+F",
            Cmd::Theme => "Ctrl+D",
            Cmd::Settings => "Ctrl+,",
            Cmd::Toc => "Ctrl+Shift+O",
            Cmd::Focus => "F11",
            Cmd::PasteImage => "Ctrl+Shift+V",
            Cmd::Undo => "Ctrl+Z",
            Cmd::Redo => "Ctrl+Shift+Z",
            Cmd::Bold => "Ctrl+B",
            Cmd::Italic => "Ctrl+I",
            Cmd::Code => "Ctrl+`",
            Cmd::Link => "Ctrl+K",
            Cmd::H1 => "Ctrl+1",
            Cmd::H2 => "Ctrl+2",
            Cmd::H3 => "Ctrl+3",
            Cmd::ZoomIn => "Ctrl++",
            Cmd::ZoomOut => "Ctrl+-",
            Cmd::ZoomReset => "Ctrl+0",
            Cmd::Quit => "Ctrl+Q",
            Cmd::Cut => "Ctrl+X",
            Cmd::Copy => "Ctrl+C",
            Cmd::CopyMarkdown => "Ctrl+Shift+C",
            Cmd::Paste => "Ctrl+V",
            Cmd::SelectAll => "Ctrl+A",
            Cmd::Sidebar => "Ctrl+Shift+B",
            _ => "",
        }
    }
}

/// Traduce un atajo de Linux a la notación de macOS: Ctrl pasa a ⌘ (la app usa la
/// tecla «command» de cada sistema) y los modificadores van como símbolos, en el orden
/// de Apple. El modo sin distracciones usa ⌃⌘F, el atajo de pantalla completa de macOS.
pub fn to_mac(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    if s == "F11" {
        return "⌃⌘F".into();
    }
    let (mut ctrl, mut shift, mut rest) = (false, false, s);
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            shift = true;
            rest = r;
        } else {
            break;
        }
    }
    let mut out = String::new();
    if shift {
        out.push('⇧');
    }
    if ctrl {
        out.push('⌘');
    }
    out.push_str(&rest.to_uppercase());
    out
}

/// Coincidencia difusa: las letras de `q` aparecen en orden dentro de `label`.
pub fn fuzzy(q: &str, label: &str) -> bool {
    let label = label.to_lowercase();
    let mut it = label.chars();
    q.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| it.any(|x| x == c))
}

pub fn filter(q: &str, l: Lang) -> Vec<Cmd> {
    ALL.iter()
        .copied()
        .filter(|c| fuzzy(q, c.label(l)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consulta_vacia_lista_todo() {
        assert_eq!(filter("", Lang::Es).len(), ALL.len());
    }

    #[test]
    fn busqueda_difusa() {
        assert!(filter("neg", Lang::Es).contains(&Cmd::Bold));
        assert!(filter("bld", Lang::En).contains(&Cmd::Bold));
        assert!(filter("export pdf", Lang::En).contains(&Cmd::ExportPdf));
        assert!(!filter("export pdf", Lang::En).contains(&Cmd::ExportHtml));
        assert!(filter("zzzz", Lang::Es).is_empty());
    }

    #[test]
    fn atajos_en_notacion_de_macos() {
        assert_eq!(to_mac("Ctrl+S"), "⌘S");
        assert_eq!(to_mac("Ctrl+Shift+S"), "⇧⌘S");
        assert_eq!(to_mac("Ctrl++"), "⌘+");
        assert_eq!(to_mac("Ctrl+,"), "⌘,");
        assert_eq!(to_mac("F11"), "⌃⌘F");
        assert_eq!(to_mac(""), "");
    }

    #[test]
    fn todos_tienen_etiqueta_en_ambos_idiomas() {
        for c in ALL {
            assert!(!c.label(Lang::Es).is_empty());
            assert!(!c.label(Lang::En).is_empty());
        }
    }
}
