//! Cadenas de la interfaz en español e inglés.

use crate::config::LangPref;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub fn resolve(pref: LangPref) -> Lang {
        match pref {
            LangPref::Es => Lang::Es,
            LangPref::En => Lang::En,
            LangPref::Auto => {
                let v = ["LC_ALL", "LC_MESSAGES", "LANG"]
                    .iter()
                    .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()));
                // Abierta desde Finder no hay variables de locale: se usa el idioma
                // preferido en Ajustes del Sistema.
                #[cfg(target_os = "macos")]
                let v = v.or_else(crate::macos::preferred_language);
                let v = v.unwrap_or_default().to_lowercase();
                if v.starts_with("es") {
                    Lang::Es
                } else {
                    Lang::En
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum S {
    Welcome,
    Untitled,
    Recovered,
    Read,
    Edit,
    Split,
    Words,
    Chars,
    Minutes,
    Saved,
    Saving,
    Unsaved,
    Find,
    Replace,
    ReplaceAll,
    MatchCase,
    NoMatches,
    ConflictTitle,
    ConflictReload,
    ConflictKeep,
    ConflictDiff,
    ConflictHideDiff,
    Metadata,
    Contents,
    Recent,
    NoRecent,
    PaletteHint,
    NoResults,
    SaveFailed,
    ExportedHtml,
    ExportedPdf,
    ExportFailed,
    ImagePasted,
    ImageFailed,
    // Comandos
    CmdOpen,
    CmdNewTab,
    CmdCloseTab,
    CmdSave,
    CmdSaveAs,
    CmdToggleEdit,
    CmdSplit,
    CmdFind,
    CmdTheme,
    CmdSettings,
    Settings,
    Appearance,
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    LanguageLabel,
    LangAuto,
    CmdToc,
    CmdFocus,
    CmdExportHtml,
    CmdExportPdf,
    CmdPasteImage,
    CmdUndo,
    CmdRedo,
    CmdBold,
    CmdItalic,
    CmdStrike,
    CmdCode,
    CmdLink,
    CmdH1,
    CmdH2,
    CmdH3,
    CmdBullet,
    CmdNumbered,
    CmdTask,
    CmdQuote,
    CmdTable,
    CmdAlignTable,
    CmdLanguage,
    CmdZoomIn,
    CmdZoomOut,
    CmdZoomReset,
    // Comandos nuevos
    CmdOpenFolder,
    CmdQuit,
    CmdCut,
    CmdCopy,
    CmdCopyMarkdown,
    CmdPaste,
    CmdSelectAll,
    CmdSidebar,
    CmdExplorer,
    CmdAbout,
    // Barra de menús
    MenuFile,
    MenuEdit,
    MenuView,
    MenuFormat,
    MenuHelp,
    Palette,
    Repository,
    // Barra lateral
    Explorer,
    OpenEditors,
    NoFolder,
    NoFolderHint,
    OpenFolder,
    CloseFolder,
    Refresh,
    CollapseAll,
    EmptyFolder,
    NoHeadings,
    // Menú contextual y copia
    FindSelection,
    CopyLink,
    OpenLink,
    Copied,
    // Bienvenida y «Acerca de»
    NewDocument,
    AboutText,
    Version,
    Close,
}

impl S {
    pub fn get(self, l: Lang) -> &'static str {
        use Lang::*;
        use S::*;
        macro_rules! t {
            ($es:expr, $en:expr) => {
                match l {
                    Es => $es,
                    En => $en,
                }
            };
        }
        match self {
            #[cfg(target_os = "macos")]
            Welcome => t!(
                "Abre un archivo .md con ⌘O o arrástralo aquí",
                "Open a .md file with ⌘O or drop it here"
            ),
            #[cfg(not(target_os = "macos"))]
            Welcome => t!(
                "Abre un archivo .md con Ctrl+O o arrástralo aquí",
                "Open a .md file with Ctrl+O or drop it here"
            ),
            Untitled => t!("Sin título", "Untitled"),
            Recovered => t!("Recuperado", "Recovered"),
            Read => t!("Lectura", "Read"),
            Edit => t!("Edición", "Edit"),
            Split => t!("Dividida", "Split"),
            Words => t!("palabras", "words"),
            Chars => t!("caracteres", "characters"),
            Minutes => t!("min de lectura", "min read"),
            Saved => t!("Guardado", "Saved"),
            Saving => t!("Guardando…", "Saving…"),
            Unsaved => t!("Sin guardar", "Unsaved"),
            Find => t!("Buscar", "Find"),
            Replace => t!("Reemplazar", "Replace"),
            ReplaceAll => t!("Todo", "All"),
            MatchCase => t!("Aa", "Aa"),
            NoMatches => t!("Sin resultados", "No matches"),
            ConflictTitle => t!(
                "El archivo cambió en disco mientras lo editabas.",
                "The file changed on disk while you were editing."
            ),
            ConflictReload => t!("Recargar (descarta los míos)", "Reload (discard mine)"),
            ConflictKeep => t!("Conservar los míos", "Keep mine"),
            ConflictDiff => t!("Ver diferencias", "Show differences"),
            ConflictHideDiff => t!("Ocultar diferencias", "Hide differences"),
            Metadata => t!("Metadatos", "Metadata"),
            Contents => t!("Índice", "Contents"),
            Recent => t!("Recientes", "Recent"),
            NoRecent => t!("Sin archivos recientes", "No recent files"),
            PaletteHint => t!("Escribe un comando…", "Type a command…"),
            NoResults => t!("Sin resultados", "No results"),
            SaveFailed => t!("No se pudo guardar", "Could not save"),
            ExportedHtml => t!("HTML exportado", "HTML exported"),
            ExportedPdf => t!("PDF exportado", "PDF exported"),
            ExportFailed => t!("Error al exportar", "Export failed"),
            ImagePasted => t!("Imagen pegada", "Image pasted"),
            ImageFailed => t!(
                "No hay imagen en el portapapeles (necesita wl-paste o xclip)",
                "No image in clipboard (needs wl-paste or xclip)"
            ),
            CmdOpen => t!("Abrir archivo…", "Open file…"),
            CmdNewTab => t!("Nueva pestaña", "New tab"),
            CmdCloseTab => t!("Cerrar pestaña", "Close tab"),
            CmdSave => t!("Guardar", "Save"),
            CmdSaveAs => t!("Guardar como…", "Save as…"),
            CmdToggleEdit => t!("Alternar lectura/edición", "Toggle read/edit"),
            CmdSplit => t!("Vista dividida", "Split view"),
            CmdFind => t!("Buscar y reemplazar", "Find and replace"),
            CmdTheme => t!("Cambiar tema claro/oscuro", "Toggle light/dark theme"),
            CmdSettings => t!("Ajustes…", "Settings…"),
            Settings => t!("Ajustes", "Settings"),
            Appearance => t!("Apariencia", "Appearance"),
            ThemeLight => t!("Claro", "Light"),
            ThemeDark => t!("Oscuro", "Dark"),
            ThemeSystem => t!("Sistema", "System"),
            LanguageLabel => t!("Idioma", "Language"),
            LangAuto => t!("Automático", "Automatic"),
            CmdToc => t!("Mostrar índice del documento", "Show document outline"),
            CmdFocus => t!("Modo sin distracciones", "Distraction-free mode"),
            CmdExportHtml => t!("Exportar a HTML…", "Export to HTML…"),
            CmdExportPdf => t!("Exportar a PDF…", "Export to PDF…"),
            CmdPasteImage => t!(
                "Pegar imagen del portapapeles",
                "Paste image from clipboard"
            ),
            CmdUndo => t!("Deshacer", "Undo"),
            CmdRedo => t!("Rehacer", "Redo"),
            CmdBold => t!("Negrita", "Bold"),
            CmdItalic => t!("Cursiva", "Italic"),
            CmdStrike => t!("Tachado", "Strikethrough"),
            CmdCode => t!("Código en línea", "Inline code"),
            CmdLink => t!("Enlace", "Link"),
            CmdH1 => t!("Encabezado 1", "Heading 1"),
            CmdH2 => t!("Encabezado 2", "Heading 2"),
            CmdH3 => t!("Encabezado 3", "Heading 3"),
            CmdBullet => t!("Lista de viñetas", "Bullet list"),
            CmdNumbered => t!("Lista numerada", "Numbered list"),
            CmdTask => t!("Lista de tareas", "Task list"),
            CmdQuote => t!("Cita", "Quote"),
            CmdTable => t!("Insertar tabla", "Insert table"),
            CmdAlignTable => t!("Alinear tabla", "Align table"),
            CmdLanguage => t!("Cambiar idioma (es/en)", "Switch language (es/en)"),
            CmdZoomIn => t!("Acercar", "Zoom in"),
            CmdZoomOut => t!("Alejar", "Zoom out"),
            CmdZoomReset => t!("Zoom 100%", "Reset zoom"),
            CmdOpenFolder => t!("Abrir carpeta…", "Open folder…"),
            CmdQuit => t!("Salir", "Quit"),
            CmdCut => t!("Cortar", "Cut"),
            CmdCopy => t!("Copiar", "Copy"),
            CmdCopyMarkdown => t!("Copiar como Markdown", "Copy as Markdown"),
            CmdPaste => t!("Pegar", "Paste"),
            CmdSelectAll => t!("Seleccionar todo", "Select all"),
            CmdSidebar => t!("Mostrar/ocultar barra lateral", "Toggle sidebar"),
            CmdExplorer => t!("Mostrar explorador", "Show explorer"),
            CmdAbout => t!("Acerca de Folio", "About Folio"),
            MenuFile => t!("Archivo", "File"),
            MenuEdit => t!("Editar", "Edit"),
            MenuView => t!("Ver", "View"),
            MenuFormat => t!("Formato", "Format"),
            MenuHelp => t!("Ayuda", "Help"),
            Palette => t!("Paleta de comandos…", "Command palette…"),
            Repository => t!("Repositorio en GitHub", "GitHub repository"),
            Explorer => t!("Explorador", "Explorer"),
            OpenEditors => t!("Editores abiertos", "Open editors"),
            NoFolder => t!("No hay ninguna carpeta abierta", "No folder is open"),
            NoFolderHint => t!(
                "Abre una carpeta para ver sus documentos aquí.",
                "Open a folder to see its documents here."
            ),
            OpenFolder => t!("Abrir carpeta", "Open folder"),
            CloseFolder => t!("Cerrar carpeta", "Close folder"),
            Refresh => t!("Actualizar", "Refresh"),
            CollapseAll => t!("Contraer todo", "Collapse all"),
            EmptyFolder => t!("Carpeta vacía", "Empty folder"),
            NoHeadings => t!(
                "Este documento no tiene títulos.",
                "This document has no headings."
            ),
            FindSelection => t!("Buscar selección", "Find selection"),
            CopyLink => t!("Copiar enlace", "Copy link"),
            OpenLink => t!("Abrir enlace", "Open link"),
            Copied => t!("Copiado", "Copied"),
            NewDocument => t!("Documento nuevo", "New document"),
            AboutText => t!(
                "Visor y editor de Markdown nativo para Linux y macOS.",
                "Native Markdown viewer and editor for Linux and macOS."
            ),
            Version => t!("Versión", "Version"),
            Close => t!("Cerrar", "Close"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todas_las_cadenas_existen_en_ambos_idiomas() {
        for s in [S::Welcome, S::CmdZoomReset, S::ConflictKeep] {
            assert!(!s.get(Lang::Es).is_empty());
            assert!(!s.get(Lang::En).is_empty());
            assert_ne!(s.get(Lang::Es), s.get(Lang::En));
        }
    }

    #[test]
    fn preferencia_explicita() {
        assert_eq!(Lang::resolve(LangPref::Es), Lang::Es);
        assert_eq!(Lang::resolve(LangPref::En), Lang::En);
    }
}
