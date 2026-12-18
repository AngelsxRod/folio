//! Estado, mensajes, actualización y vista de Folio.

use crate::cli::Launch;
use crate::clipboard;
use crate::config::{Config, LangPref, ModePref, Session, SidebarPref, TabState, ThemePref};
use crate::diagram;
use crate::document::{self, Document, Refreshed, SaveOutcome, ViewMode};
use crate::explorer::Explorer;
use crate::export;
use crate::files;
use crate::format::{Block, Inline};
use crate::highlight::{self, MdHighlighter};
use crate::i18n::{Lang, S};
use crate::icons::{self, Icon};
use crate::instance::{self, Request};
use crate::palette::{self, Cmd};
use crate::search::{self, Match};
use crate::select::{self, Joiner, SelEvent, SelText, Selection};
use crate::theme::{self, Mode, Tokens};
use crate::ui;
use crate::watcher;
use iced::futures::StreamExt;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::text_editor::{self, Action, Binding};
use iced::widget::{
    button, center, column, container, markdown, mouse_area, opaque, row, rule, scrollable, stack,
    text, text_editor as editor_widget, text_input, Id, Space,
};
use iced::{
    event, mouse, time, window, Alignment, Element, Event, Length, Point, Size, Subscription, Task,
    Theme,
};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PREVIEW_ID: Id = Id::new("preview");
const EDITOR_ID: Id = Id::new("editor");
const SEARCH_ID: Id = Id::new("search");
const REPLACE_ID: Id = Id::new("replace");
const PALETTE_ID: Id = Id::new("palette");
const ANIM: Duration = Duration::from_millis(240);
/// Ancho de la barra lateral (explorador o índice).
const SIDEBAR_W: f32 = 252.0;
/// Ancho de la barra de actividad.
const ACTIVITY_W: f32 = 48.0;
/// Alto de la barra de título con los menús.
const TITLEBAR_H: f32 = 38.0;
/// Ancho de los menús desplegables y contextuales.
const MENU_W: f32 = 284.0;
const MENU_ITEM_H: f32 = 30.0;
const MENU_SEP_H: f32 = 9.0;
/// Hueco del logotipo a la izquierda de los menús.
const LOGO_W: f32 = 40.0;
/// Separación entre los títulos de la barra de menús.
const MENU_GAP: f32 = 2.0;
const REPO_URL: &str = "https://github.com/AngelsxRod/folio";

/// Arranca la interfaz. `main` ya comprobó que no hay otra instancia abierta.
pub fn run(launch: Launch, sock: PathBuf) -> iced::Result {
    if let Some(l) = instance::bind(&sock) {
        instance::install(l);
    }
    #[cfg(target_os = "macos")]
    crate::macos::install();
    let mut app = iced::application(
        move || Folio::new(launch.clone()),
        Folio::update,
        Folio::view,
    )
    .title(Folio::title)
    .theme(Folio::theme)
    .subscription(Folio::subscription)
    .default_font(theme::UI_FONT)
    .window(window_settings());
    for f in theme::FONT_BYTES {
        app = app.font(f);
    }
    app.run()
}

/// En macOS la ventana conserva los controles nativos (semáforos, redimensionado,
/// sombra y esquinas del sistema) con la barra de título transparente, y el contenido
/// ocupa toda la ventana. En Linux la decoración es propia.
fn window_settings() -> window::Settings {
    window::Settings {
        size: iced::Size::new(1040.0, 780.0),
        min_size: Some(iced::Size::new(460.0, 340.0)),
        decorations: NATIVE_CHROME,
        // El cierre pasa por `try_quit` para no perder cambios.
        exit_on_close_request: false,
        #[cfg(target_os = "macos")]
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        },
        #[cfg(not(target_os = "macos"))]
        platform_specific: window::settings::PlatformSpecific {
            application_id: application_id(std::env::var("FLATPAK_ID").ok()),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// macOS dibuja los controles de la ventana; en Linux los dibuja Folio.
const NATIVE_CHROME: bool = cfg!(target_os = "macos");

/// Hueco a la izquierda de la barra para los semáforos de macOS.
const TRAFFIC_LIGHTS: f32 = 78.0;

/// Identificador de la ventana (clase en X11, `app_id` en Wayland). Dentro de un Flatpak
/// tiene que coincidir con el id de la app para que el escritorio la asocie a su `.desktop`.
#[cfg(not(target_os = "macos"))]
fn application_id(flatpak_id: Option<String>) -> String {
    flatpak_id
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "folio".into())
}

/// Resultado de un refresco en segundo plano (envuelto para poder clonar el mensaje).
#[derive(Clone)]
struct Payload(Arc<Mutex<Option<Refreshed>>>);

impl std::fmt::Debug for Payload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Payload")
    }
}

impl Payload {
    fn new(r: Option<Refreshed>) -> Self {
        Payload(Arc::new(Mutex::new(r)))
    }
    fn take(&self) -> Option<Refreshed> {
        self.0.lock().ok()?.take()
    }
}

struct Tween {
    start: Instant,
    tok_from: Tokens,
    tok_to: Tokens,
    ed: (f32, f32),
    pv: (f32, f32),
}

struct SearchState {
    query: String,
    replace: String,
    case_sensitive: bool,
    matches: Vec<Match>,
    current: Option<usize>,
}

struct PaletteState {
    query: String,
    selected: usize,
}

/// Dónde se abrió el menú contextual.
#[derive(Debug, Clone, PartialEq)]
enum CtxTarget {
    Editor,
    Preview { link: Option<markdown::Uri> },
}

struct ContextMenu {
    pos: Point,
    target: CtxTarget,
    can_paste: bool,
}

/// Menús de la barra de títulos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuId {
    File,
    Edit,
    View,
    Format,
    Help,
}

impl MenuId {
    const ALL: [MenuId; 5] = [
        MenuId::File,
        MenuId::Edit,
        MenuId::View,
        MenuId::Format,
        MenuId::Help,
    ];

    fn label(self) -> S {
        match self {
            MenuId::File => S::MenuFile,
            MenuId::Edit => S::MenuEdit,
            MenuId::View => S::MenuView,
            MenuId::Format => S::MenuFormat,
            MenuId::Help => S::MenuHelp,
        }
    }
}

/// Operaciones del portapapeles y de selección (menús, atajos y menú contextual).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditOp {
    Cut,
    Copy,
    CopyMarkdown,
    Paste,
    SelectAll,
    FindSelection,
}

/// Una entrada de menú: deshabilitada si no lleva mensaje.
enum Entry {
    Item {
        label: String,
        keys: String,
        msg: Option<Message>,
        checked: bool,
    },
    Sep,
}

impl Entry {
    fn new(label: impl Into<String>, keys: impl Into<String>, msg: Option<Message>) -> Self {
        Entry::Item {
            label: label.into(),
            keys: keys.into(),
            msg,
            checked: false,
        }
    }

    fn checked(mut self, on: bool) -> Self {
        if let Entry::Item { checked, .. } = &mut self {
            *checked = on;
        }
        self
    }

    fn height(&self) -> f32 {
        match self {
            Entry::Item { .. } => MENU_ITEM_H,
            Entry::Sep => MENU_SEP_H,
        }
    }
}

struct Folio {
    docs: Vec<Document>,
    active: usize,
    next_id: u64,
    cfg: Config,
    lang: Lang,
    session: Session,
    store: PathBuf,
    mode: Mode,
    tokens: Tokens,
    tween: Option<Tween>,
    ed_w: f32,
    pv_w: f32,
    focus: bool,
    search: Option<SearchState>,
    palette: Option<PaletteState>,
    settings: bool,
    toast: Option<(String, Instant)>,
    confirm_close: Option<u64>,
    confirm_quit: bool,
    mmdc: bool,
    rendering: HashSet<String>,
    /// Selección en la vista de lectura.
    sel: Option<Selection>,
    /// Bloques de texto dibujados en la última vista de lectura, en orden de documento.
    blocks: RefCell<Vec<select::Block>>,
    /// Destino del clic derecho en curso (lo fija el widget pulsado).
    ctx_target: Option<CtxTarget>,
    ctx: Option<ContextMenu>,
    menu: Option<MenuId>,
    explorer: Explorer,
    about: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportKind {
    Html,
    Pdf,
}

#[derive(Debug, Clone)]
enum Message {
    // Ventana
    Drag,
    Resize(window::Direction),
    Close,
    Minimize,
    ToggleMaximize,
    // Archivos y pestañas
    OpenDialog,
    Opened(Option<PathBuf>),
    OpenPath(PathBuf),
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    CycleTab(i32),
    Save,
    SaveAs,
    SavedAs(Option<PathBuf>),
    FileChanged(u64),
    // Reloj
    Tick(Instant),
    Frame(Instant),
    // Edición
    Editor(Action),
    Enter,
    Undo,
    Redo,
    Inline(Inline),
    Link,
    Block(Block),
    InsertTable,
    AlignTable,
    // Vista
    SetMode(ViewMode),
    ToggleEdit,
    ToggleSplit,
    ToggleToc,
    ToggleFocus,
    ToggleTheme,
    ToggleSettings,
    SetThemePref(ThemePref),
    SetLangPref(LangPref),
    SystemCheck,
    ToggleLanguage,
    Zoom(f32),
    ToggleFrontmatter,
    TocClick(usize),
    // Búsqueda
    OpenSearch,
    CloseSearch,
    SearchQuery(String),
    SearchReplaceText(String),
    SearchCase,
    SearchNext,
    SearchPrev,
    ReplaceOne,
    ReplaceAll,
    // Conflicto
    ConflictReload,
    ConflictKeep,
    ConflictDiff,
    // Paleta
    OpenPalette,
    ClosePalette,
    PaletteQuery(String),
    PaletteMove(i32),
    PaletteRun,
    Run(Cmd),
    // Exportación, imágenes y diagramas
    Export(ExportKind),
    ExportPath(ExportKind, Option<PathBuf>),
    Exported(ExportKind, Result<PathBuf, String>),
    PasteImage,
    ImagePasted(u64, Result<String, String>),
    MmdcChecked(bool),
    DiagramDone(u64, String),
    Refreshed(u64, u64, Payload),
    // Otros
    LinkClicked(markdown::Uri),
    /// Tecla pulsada y si algún widget (editor, campo de texto) ya la usó.
    Key(Key, Modifiers, bool),
    Dropped(PathBuf),
    Incoming(Vec<Request>),
    // Selección, portapapeles y menús
    Sel(SelEvent),
    MouseUp,
    ClearSelection,
    CopyText(String),
    CopyLink(String),
    EditorContext,
    PreviewContext,
    ContextAt(Point, Size),
    ClipboardProbe(Option<String>),
    PasteText(Option<String>),
    EditOp(EditOp),
    CloseMenus,
    OpenMenu(MenuId),
    HoverMenu(MenuId),
    // Barra lateral
    ShowPanel(SidebarPref),
    ToggleSidebar,
    OpenFolderDialog,
    FolderPicked(Option<PathBuf>),
    CloseFolder,
    TreeToggle(PathBuf),
    TreeRefresh,
    TreeCollapse,
    ToggleAbout,
    OpenRepo,
    /// Menús nativos y archivos abiertos desde Finder.
    #[cfg(target_os = "macos")]
    Mac(crate::macos::Event),
}

type RSpan = iced::advanced::text::Span<'static, markdown::Uri>;

/// Dibuja el Markdown de la vista de lectura con texto seleccionable.
///
/// Cada bloque de texto se registra en `blocks` en el orden en que se dibuja (que es el
/// orden del documento) para poder copiar lo seleccionado.
struct Viewer<'b> {
    base: Option<PathBuf>,
    tokens: Tokens,
    blocks: &'b RefCell<Vec<select::Block>>,
    sel: Option<Selection>,
    lang: Lang,
    /// Prefijo Markdown pendiente para el siguiente bloque («- », «1. »…).
    prefix: RefCell<String>,
    /// Cómo se une el siguiente bloque con el anterior al copiar.
    joiner: Cell<Option<Joiner>>,
    list_depth: Cell<usize>,
    quote_depth: Cell<usize>,
    /// Dentro de una tabla: (columnas, celdas vistas).
    cells: Cell<Option<(usize, usize)>>,
}

impl<'b> Viewer<'b> {
    fn register(&self, spans: Arc<[RSpan]>, kind: select::Kind) -> usize {
        let joiner = match self.cells.get() {
            Some((ncols, count)) => {
                self.cells.set(Some((ncols, count + 1)));
                if count == 0 {
                    Joiner::Para
                } else if count % ncols.max(1) == 0 {
                    Joiner::Line
                } else {
                    Joiner::Tab
                }
            }
            None => self.joiner.take().unwrap_or(Joiner::Para),
        };
        let prefix = format!(
            "{}{}",
            "> ".repeat(self.quote_depth.get()),
            self.prefix.take()
        );
        let mut blocks = self.blocks.borrow_mut();
        blocks.push(select::Block {
            spans,
            kind,
            joiner,
            prefix,
        });
        blocks.len() - 1
    }

    fn sel_text(&self, spans: Arc<[RSpan]>, kind: select::Kind) -> SelText<Message> {
        let len = select::text_len(&spans);
        let idx = self.register(spans.clone(), kind);
        let range = self.sel.and_then(|s| s.range_for(idx, len));
        let dragging = self.sel.is_some_and(|s| s.dragging);
        let t = SelText::new(spans, idx, Message::LinkClicked, Message::Sel).selection(
            range,
            self.tokens.selection,
            dragging,
        );
        // Las celdas de tabla van dentro de un `scrollable` horizontal: con `Fill`
        // la tabla mediría infinito (y el renderizador por software se cae).
        if self.cells.get().is_some() {
            t.width(Length::Shrink)
        } else {
            t
        }
    }

    /// Elementos de una viñeta o un número de lista, con su prefijo para copiar.
    fn list_item<'a>(
        &self,
        settings: markdown::Settings,
        prefix: String,
        first: bool,
        items: &'a [markdown::Item],
    ) -> Element<'a, Message>
    where
        'b: 'a,
    {
        let depth = self.list_depth.get();
        *self.prefix.borrow_mut() = format!("{}{prefix}", "  ".repeat(depth));
        if !first || depth > 0 {
            self.joiner.set(Some(Joiner::Line));
        }
        self.list_depth.set(depth + 1);
        let content = markdown::view_with(
            items,
            markdown::Settings {
                spacing: settings.spacing * 0.5,
                ..settings
            },
            self,
        );
        self.list_depth.set(depth);
        content
    }
}

impl<'a, 'b: 'a> markdown::Viewer<'a, Message> for Viewer<'b> {
    fn on_link_click(url: markdown::Uri) -> Message {
        Message::LinkClicked(url)
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        content: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Message> {
        use markdown::HeadingLevel as H;
        let (size, n) = match level {
            H::H1 => (settings.h1_size, 1),
            H::H2 => (settings.h2_size, 2),
            H::H3 => (settings.h3_size, 3),
            H::H4 => (settings.h4_size, 4),
            H::H5 => (settings.h5_size, 5),
            H::H6 => (settings.h6_size, 6),
        };
        let bold = iced::Font {
            weight: iced::font::Weight::Semibold,
            ..theme::UI_FONT
        };
        let mut style = settings.style;
        style.font = bold;
        let title = self
            .sel_text(content.spans(style), select::Kind::Heading(n))
            .size(size)
            .font(bold)
            .line_height(iced::widget::text::LineHeight::Relative(1.3));
        let top = if index > 0 {
            size.0 * if n <= 2 { 0.9 } else { 0.6 }
        } else {
            0.0
        };
        container(title).padding(iced::padding::top(top)).into()
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        content: &markdown::Text,
    ) -> Element<'a, Message> {
        self.sel_text(content.spans(settings.style), select::Kind::Text)
            .size(settings.text_size)
            .line_height(iced::widget::text::LineHeight::Relative(1.65))
            .into()
    }

    fn rule(&self, _settings: markdown::Settings) -> Element<'a, Message> {
        container(rule::horizontal(1).style(ui::line(self.tokens)))
            .padding([10, 0])
            .into()
    }

    fn unordered_list(
        &self,
        settings: markdown::Settings,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, Message> {
        let tk = self.tokens;
        let size = settings.text_size;
        let lh = iced::widget::text::LineHeight::Relative(1.65).to_absolute(size);
        column(bullets.iter().enumerate().map(|(i, bullet)| {
            let (items, marker, prefix): (_, Element<'a, Message>, _) = match bullet {
                markdown::Bullet::Point { items } => (
                    items,
                    text("•").size(size).color(tk.text_dim).into(),
                    "- ".to_string(),
                ),
                markdown::Bullet::Task { items, done } => (
                    items,
                    container(icons::icon(
                        if *done { Icon::Check } else { Icon::Maximize },
                        size.0 * 1.05,
                        if *done { tk.accent } else { tk.text_dim },
                    ))
                    .center_y(lh)
                    .into(),
                    format!("- [{}] ", if *done { "x" } else { " " }),
                ),
            };
            row![
                container(marker)
                    .width(Length::Fixed(size.0 * 1.1))
                    .align_x(Alignment::Center),
                self.list_item(settings, prefix, i == 0, items),
            ]
            .spacing(size.0 * 0.45)
            .into()
        }))
        .spacing(settings.spacing * 0.35)
        .padding(iced::padding::left(size.0 * 0.2))
        .into()
    }

    fn ordered_list(
        &self,
        settings: markdown::Settings,
        start: u64,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, Message> {
        let tk = self.tokens;
        let size = settings.text_size;
        let digits = ((start + bullets.len() as u64).max(1) as f32)
            .log10()
            .ceil();
        column(bullets.iter().enumerate().map(|(i, bullet)| {
            let items = match bullet {
                markdown::Bullet::Point { items } | markdown::Bullet::Task { items, .. } => items,
            };
            let n = i as u64 + start;
            row![
                text(format!("{n}."))
                    .size(size)
                    .color(tk.text_dim)
                    .line_height(iced::widget::text::LineHeight::Relative(1.65))
                    .align_x(iced::alignment::Horizontal::Right)
                    .width(size * ((digits / 2.0).ceil() + 1.0)),
                self.list_item(settings, format!("{n}. "), i == 0, items),
            ]
            .spacing(size.0 * 0.45)
            .into()
        }))
        .spacing(settings.spacing * 0.35)
        .into()
    }

    fn quote(
        &self,
        settings: markdown::Settings,
        contents: &'a [markdown::Item],
    ) -> Element<'a, Message> {
        let depth = self.quote_depth.get();
        self.quote_depth.set(depth + 1);
        let body = column(
            contents
                .iter()
                .enumerate()
                .map(|(i, item)| markdown::item(self, settings, item, i)),
        )
        .spacing(settings.spacing.0 * 0.6);
        self.quote_depth.set(depth);
        row![rule::vertical(3).style(ui::quote_rule(self.tokens)), body]
            .height(Length::Shrink)
            .spacing(settings.spacing.0 * 0.9)
            .into()
    }

    fn table(
        &self,
        settings: markdown::Settings,
        columns: &'a [markdown::Column],
        rows: &'a [markdown::Row],
    ) -> Element<'a, Message> {
        self.cells.set(Some((columns.len(), 0)));
        let t = markdown::table(self, settings, columns, rows);
        self.cells.set(None);
        t
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let tk = self.tokens;
        let size = settings.code_size;
        // Todo el bloque es un único texto seleccionable (líneas unidas con saltos).
        let mut spans: Vec<RSpan> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                spans.push(iced::advanced::text::Span::new("\n"));
            }
            spans.extend(line.spans(settings.style).iter().cloned());
        }
        let body = self
            .sel_text(
                spans.into(),
                select::Kind::Code(language.map(str::to_string)),
            )
            .font(settings.style.code_block_font)
            .size(size)
            .line_height(iced::widget::text::LineHeight::Relative(1.55))
            .width(Length::Shrink)
            .wrapping(iced::widget::text::Wrapping::None);
        let label = language.unwrap_or("").to_string();
        let copy = button(
            row![
                icons::icon(Icon::Copy, 13.0, tk.text_dim),
                text(self.lang_copy()).size(11.5),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .style(ui::chip(tk))
        .padding([3, 7])
        .on_press(Message::CopyText(code.trim_end_matches('\n').to_string()));
        // Cabecera (lenguaje + copiar) en su propia fila, encima del código.
        let top = row![
            text(label).size(11).color(tk.text_dim),
            Space::new().width(Length::Fill),
            copy,
        ]
        .align_y(Alignment::Center);
        let code = scrollable(container(body).padding(iced::Padding {
            top: size.0 * 0.2,
            right: size.0 * 1.2,
            bottom: size.0 * 1.1,
            left: size.0 * 1.2,
        }))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default()
                .width(size / 3)
                .scroller_width(size / 3),
        ))
        .width(Length::Fill);
        container(
            column![
                container(top).padding(iced::Padding {
                    top: 6.0,
                    right: 8.0,
                    bottom: 0.0,
                    left: size.0 * 1.2,
                }),
                code,
            ]
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .style(ui::code_box(tk))
        .into()
    }

    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        _title: &'a str,
        alt: &markdown::Text,
    ) -> Element<'a, Message> {
        let path = if url.starts_with("http://") || url.starts_with("https://") {
            None
        } else {
            let p = PathBuf::from(url.trim_start_matches("file://"));
            let p = if p.is_absolute() {
                p
            } else {
                self.base.clone().unwrap_or_default().join(p)
            };
            p.exists().then_some(p)
        };
        match path {
            Some(p) if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) => {
                iced::widget::svg(iced::widget::svg::Handle::from_path(p))
                    .width(Length::Fill)
                    .into()
            }
            Some(p) => container(iced::widget::image(p)).max_width(900).into(),
            None => container(self.sel_text(alt.spans(settings.style), select::Kind::Text))
                .padding(settings.spacing.0)
                .style(ui::code_box(self.tokens))
                .into(),
        }
    }
}

impl Viewer<'_> {
    fn lang_copy(&self) -> &'static str {
        S::CmdCopy.get(self.lang)
    }
}

fn mode_targets(m: ViewMode) -> (f32, f32) {
    match m {
        ViewMode::Read => (0.0, 1.0),
        ViewMode::Edit => (1.0, 0.0),
        ViewMode::Split => (1.0, 1.0),
    }
}

fn pref_to_mode(p: ModePref) -> ViewMode {
    match p {
        ModePref::Read => ViewMode::Read,
        ModePref::Edit => ViewMode::Edit,
        ModePref::Split => ViewMode::Split,
    }
}

fn mode_to_pref(m: ViewMode) -> ModePref {
    match m {
        ViewMode::Read => ModePref::Read,
        ViewMode::Edit => ModePref::Edit,
        ViewMode::Split => ModePref::Split,
    }
}

fn slug(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            ' ' => Some('-'),
            _ => None,
        })
        .collect()
}

impl Folio {
    fn new(launch: Launch) -> (Self, Task<Message>) {
        let cfg = Config::load();
        let session = Session::load();
        let store = files::state_dir();
        let mode = match cfg.theme {
            ThemePref::Light => Mode::Light,
            ThemePref::Dark => Mode::Dark,
            ThemePref::Auto => Mode::system(),
        };
        let mut s = Folio {
            docs: Vec::new(),
            active: 0,
            next_id: 1,
            lang: Lang::resolve(cfg.language),
            cfg,
            session,
            store,
            mode,
            tokens: mode.tokens(),
            tween: None,
            ed_w: 0.0,
            pv_w: 1.0,
            focus: false,
            search: None,
            palette: None,
            settings: false,
            toast: None,
            confirm_close: None,
            confirm_quit: false,
            mmdc: false,
            rendering: HashSet::new(),
            sel: None,
            blocks: RefCell::new(Vec::new()),
            ctx_target: None,
            ctx: None,
            menu: None,
            explorer: Explorer::default(),
            about: false,
        };
        #[cfg(target_os = "macos")]
        crate::macos::set_lang(s.lang);
        let mut tasks = Vec::new();
        for r in instance::requests(&launch) {
            tasks.push(s.handle_request(r));
        }
        if s.docs.is_empty() && s.cfg.restore_session {
            let tabs = s.session.tabs.clone();
            for t in tabs.iter().filter(|t| t.path.exists()) {
                s.open_doc(t.path.clone(), pref_to_mode(t.mode));
                if let Some(d) = s.docs.last_mut() {
                    d.goto_line(t.line);
                }
            }
            s.active = s.session.active.min(s.docs.len().saturating_sub(1));
        }
        // Texto recuperado de una sesión anterior.
        let now = Instant::now();
        for r in files::list_recovery(&s.store) {
            let id = s.new_id();
            let mut d = Document::recovered(id, r.path, &r.text);
            d.maybe_save_recovery(&s.store, now);
            files::clear_recovery(&s.store, &r.key);
            s.docs.push(d);
            s.active = s.docs.len() - 1;
        }
        if s.docs.is_empty() {
            s.new_untitled(ViewMode::Read);
        }
        s.active = s.active.min(s.docs.len() - 1);
        s.snap_layout();
        s.sync_explorer();
        tasks.push(Task::perform(
            async { diagram::mmdc_available() },
            Message::MmdcChecked,
        ));
        (s, Task::batch(tasks))
    }

    /// Atiende lo que pide la línea de comandos (al arrancar o desde otro lanzamiento).
    fn handle_request(&mut self, r: Request) -> Task<Message> {
        let default = pref_to_mode(self.cfg.default_mode);
        match r {
            Request::Open { path, line, mode } => {
                self.open_doc(path, mode.map(pref_to_mode).unwrap_or(default));
                if let Some(mode) = mode {
                    let m = pref_to_mode(mode);
                    if self.doc().mode != m {
                        self.doc_mut().mode = m;
                    }
                }
                if self.doc().mode.shows_editor() {
                    self.doc_mut().ensure_editor();
                }
                if let Some(line) = line {
                    return self.goto_heading(line.saturating_sub(1));
                }
            }
            Request::Folder(p) => self.set_workspace(p),
            Request::New { mode, text } => {
                let m = mode.map(pref_to_mode).unwrap_or(ViewMode::Edit);
                self.new_untitled(m);
                if m.shows_editor() {
                    self.doc_mut().ensure_editor();
                }
                if let Some(t) = text {
                    self.doc_mut().insert_text(&t, Instant::now());
                    self.doc_mut().refresh(true);
                    self.doc_mut().goto_line(0);
                }
            }
        }
        Task::none()
    }

    /// Muestra una carpeta en el explorador.
    fn set_workspace(&mut self, p: PathBuf) {
        let p = std::fs::canonicalize(&p).unwrap_or(p);
        self.session.workspace = Some(p);
        self.session.sidebar = SidebarPref::Explorer;
        self.sync_explorer();
        self.session.save();
    }

    /// Carpeta que muestra el explorador: la abierta o, si no hay, la del documento.
    fn workspace(&self) -> Option<PathBuf> {
        self.session
            .workspace
            .clone()
            .filter(|p| p.is_dir())
            .or_else(|| {
                self.docs
                    .get(self.active)?
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
            })
    }

    /// Carga la carpeta del explorador y despliega la ruta del documento activo.
    fn sync_explorer(&mut self) {
        if self.session.sidebar != SidebarPref::Explorer {
            return;
        }
        let Some(root) = self.workspace() else {
            return;
        };
        self.explorer.ensure(&root);
        if let Some(p) = self.docs.get(self.active).and_then(|d| d.path.clone()) {
            self.explorer.reveal(&root, &p);
        }
    }

    // ------------------------------------------------------------ utilidades

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn doc(&self) -> &Document {
        &self.docs[self.active]
    }

    fn doc_mut(&mut self) -> &mut Document {
        &mut self.docs[self.active]
    }

    fn tr(&self, s: S) -> &'static str {
        s.get(self.lang)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn tab_title(&self, d: &Document) -> String {
        match d.file_name() {
            Some(n) => n,
            None if d.recovered => self.tr(S::Recovered).to_string(),
            None if d.untitled > 0 => format!("{} {}", self.tr(S::Untitled), d.untitled),
            None => self.tr(S::Untitled).to_string(),
        }
    }

    fn new_untitled(&mut self, mode: ViewMode) {
        let n = lowest_free(self.docs.iter().map(|d| d.untitled));
        let id = self.new_id();
        self.docs.push(Document::untitled(id, n, mode));
        self.active = self.docs.len() - 1;
    }

    fn open_doc(&mut self, path: PathBuf, mode: ViewMode) {
        let canon = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_ref() == Some(&canon))
        {
            self.active = i;
            return;
        }
        let id = self.new_id();
        let doc = Document::open(id, canon.clone(), mode);
        let blank = self
            .docs
            .get(self.active)
            .is_some_and(|d| d.path.is_none() && !d.dirty && d.untitled > 0 && d.editor.is_empty());
        if blank {
            self.docs[self.active] = doc;
        } else {
            self.docs.push(doc);
            self.active = self.docs.len() - 1;
        }
        self.session.add_recent(canon);
    }

    fn mode_target(&self) -> Mode {
        self.mode
    }

    fn snap_layout(&mut self) {
        let (e, p) = mode_targets(self.doc().mode);
        self.ed_w = e;
        self.pv_w = p;
        self.tween = None;
    }

    fn start_tween(&mut self, tok_to: Tokens, ed_to: f32, pv_to: f32) {
        self.tween = Some(Tween {
            start: Instant::now(),
            tok_from: self.tokens,
            tok_to,
            ed: (self.ed_w, ed_to),
            pv: (self.pv_w, pv_to),
        });
    }

    fn save_session(&mut self) {
        self.session.tabs = self
            .docs
            .iter()
            .filter_map(|d| {
                Some(TabState {
                    path: d.path.clone()?,
                    mode: mode_to_pref(d.mode),
                    line: crate::document::cursor_pos(&d.editor).0,
                })
            })
            .collect();
        self.session.active = self
            .docs
            .iter()
            .take(self.active)
            .filter(|d| d.path.is_some())
            .count();
        self.session.save();
    }

    fn at_risk(d: &Document) -> bool {
        d.conflict.is_some() || (d.dirty && (d.path.is_none() || d.save_error.is_some()))
    }

    fn recompute_search(&mut self) {
        let text = self.docs[self.active].text();
        if let Some(s) = &mut self.search {
            s.matches = search::find_all(&text, &s.query, s.case_sensitive);
            s.current = s.current.filter(|i| *i < s.matches.len());
        }
    }

    fn after_navigation(&mut self) -> Task<Message> {
        let d = self.doc();
        if d.mode.shows_preview() && d.stale {
            self.doc_mut().refresh_soon();
        }
        self.sync_preview()
    }

    fn sync_preview(&self) -> Task<Message> {
        let d = self.doc();
        if d.mode == ViewMode::Split {
            iced::widget::operation::snap_to(
                PREVIEW_ID,
                scrollable::RelativeOffset {
                    x: None,
                    y: Some(d.relative_line(d.scroll_line)),
                },
            )
        } else {
            Task::none()
        }
    }

    fn focus_editor(&self) -> Task<Message> {
        if self.doc().mode.shows_editor() {
            iced::widget::operation::focus(EDITOR_ID)
        } else {
            Task::none()
        }
    }

    fn request_diagrams(&mut self) -> Task<Message> {
        if !self.mmdc {
            return Task::none();
        }
        let d = &self.docs[self.active];
        if !d.mode.shows_preview() {
            return Task::none();
        }
        let id = d.id;
        let mut tasks = Vec::new();
        for code in diagram::pending(&d.text()) {
            if self.rendering.insert(code.clone()) {
                tasks.push(Task::perform(
                    {
                        let code = code.clone();
                        async move {
                            let _ = diagram::render(&code);
                            code
                        }
                    },
                    move |code| Message::DiagramDone(id, code),
                ));
            }
        }
        Task::batch(tasks)
    }

    fn try_quit(&mut self) -> Task<Message> {
        let store = self.store.clone();
        for d in &mut self.docs {
            if d.dirty && d.path.is_some() && d.conflict.is_none() {
                d.save(&store, false);
            }
        }
        if !self.confirm_quit && self.docs.iter().any(Self::at_risk) {
            self.confirm_quit = true;
            let msg = match self.lang {
                Lang::Es => "Hay cambios sin guardar. Repite para cerrar de todos modos.",
                Lang::En => "There are unsaved changes. Repeat to close anyway.",
            };
            self.say(msg);
            return Task::none();
        }
        self.save_session();
        iced::exit()
    }

    fn close_tab(&mut self, i: usize) -> Task<Message> {
        if i >= self.docs.len() {
            return Task::none();
        }
        let store = self.store.clone();
        let d = &mut self.docs[i];
        if d.dirty && d.path.is_some() && d.conflict.is_none() {
            d.save(&store, false);
        }
        let id = self.docs[i].id;
        if Self::at_risk(&self.docs[i]) && self.confirm_close != Some(id) {
            self.confirm_close = Some(id);
            let msg = match self.lang {
                Lang::Es => "Cambios sin guardar. Pulsa de nuevo para descartarlos.",
                Lang::En => "Unsaved changes. Press again to discard them.",
            };
            self.say(msg);
            return Task::none();
        }
        let removed = self.docs.remove(i);
        files::clear_recovery(&self.store, &removed.recovery_key());
        self.confirm_close = None;
        if self.docs.is_empty() {
            self.new_untitled(ViewMode::Read);
        }
        if self.active >= self.docs.len() {
            self.active = self.docs.len() - 1;
        } else if i < self.active {
            self.active -= 1;
        }
        self.snap_layout();
        self.save_session();
        self.after_navigation()
    }

    fn set_view_mode(&mut self, m: ViewMode) -> Task<Message> {
        self.doc_mut().mode = m;
        if m.shows_editor() {
            self.doc_mut().ensure_editor();
        }
        if m.shows_preview() {
            self.doc_mut().refresh_soon();
        }
        let (e, p) = mode_targets(m);
        let tok = self.mode.tokens();
        self.start_tween(tok, e, p);
        self.save_session();
        Task::batch([
            self.focus_editor(),
            self.sync_preview(),
            self.request_diagrams(),
        ])
    }

    fn goto_heading(&mut self, line: usize) -> Task<Message> {
        let rel = self.doc().relative_line(line);
        self.doc_mut().goto_line(line);
        if self.doc().mode.shows_preview() {
            return iced::widget::operation::snap_to(
                PREVIEW_ID,
                scrollable::RelativeOffset {
                    x: None,
                    y: Some(rel),
                },
            );
        }
        Task::none()
    }

    /// Fija la preferencia de tema (claro, oscuro o seguir al sistema) y anima el cambio.
    fn set_theme_pref(&mut self, pref: ThemePref) {
        self.cfg.theme = pref;
        self.cfg.save();
        let mode = match pref {
            ThemePref::Light => Mode::Light,
            ThemePref::Dark => Mode::Dark,
            ThemePref::Auto => Mode::system(),
        };
        self.apply_mode(mode);
    }

    fn apply_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        self.mode = mode;
        let (e, p) = (self.ed_w, self.pv_w);
        self.start_tween(mode.tokens(), e, p);
    }

    fn jump_match(&mut self, forward: bool) -> Task<Message> {
        let Some(s) = &self.search else {
            return Task::none();
        };
        let c = self.doc().editor.cursor();
        let a = (c.position.line, c.position.column);
        let b = c.selection.map(|p| (p.line, p.column)).unwrap_or(a);
        let from = if forward { a.max(b) } else { a.min(b) };
        let Some(i) = search::step(&s.matches, from, forward) else {
            return Task::none();
        };
        let m = s.matches[i];
        if let Some(s) = &mut self.search {
            s.current = Some(i);
        }
        self.doc_mut().select_match(&m);
        self.sync_preview()
    }

    // ----------------------------------------------------------- actualización

    fn title(&self) -> String {
        let d = self.doc();
        let mark = if d.dirty { "● " } else { "" };
        format!("{mark}{} — Folio", self.tab_title(d))
    }

    fn theme(&self) -> Theme {
        self.tokens.theme()
    }

    fn run_cmd(&mut self, c: Cmd) -> Task<Message> {
        let m = match c {
            Cmd::Open => Message::OpenDialog,
            Cmd::NewTab => Message::NewTab,
            Cmd::CloseTab => Message::CloseTab(self.active),
            Cmd::Save => Message::Save,
            Cmd::SaveAs => Message::SaveAs,
            Cmd::ToggleEdit => Message::ToggleEdit,
            Cmd::Split => Message::ToggleSplit,
            Cmd::Find => Message::OpenSearch,
            Cmd::Theme => Message::ToggleTheme,
            Cmd::Settings => Message::ToggleSettings,
            Cmd::Toc => Message::ToggleToc,
            Cmd::Focus => Message::ToggleFocus,
            Cmd::ExportHtml => Message::Export(ExportKind::Html),
            Cmd::ExportPdf => Message::Export(ExportKind::Pdf),
            Cmd::PasteImage => Message::PasteImage,
            Cmd::Undo => Message::Undo,
            Cmd::Redo => Message::Redo,
            Cmd::Bold => Message::Inline(Inline::Bold),
            Cmd::Italic => Message::Inline(Inline::Italic),
            Cmd::Strike => Message::Inline(Inline::Strike),
            Cmd::Code => Message::Inline(Inline::Code),
            Cmd::Link => Message::Link,
            Cmd::H1 => Message::Block(Block::Heading(1)),
            Cmd::H2 => Message::Block(Block::Heading(2)),
            Cmd::H3 => Message::Block(Block::Heading(3)),
            Cmd::Bullet => Message::Block(Block::Bullet),
            Cmd::Numbered => Message::Block(Block::Numbered),
            Cmd::Task => Message::Block(Block::Task),
            Cmd::Quote => Message::Block(Block::Quote),
            Cmd::Table => Message::InsertTable,
            Cmd::AlignTable => Message::AlignTable,
            Cmd::Language => Message::ToggleLanguage,
            Cmd::ZoomIn => Message::Zoom(0.1),
            Cmd::ZoomOut => Message::Zoom(-0.1),
            Cmd::ZoomReset => Message::Zoom(0.0),
            Cmd::OpenFolder => Message::OpenFolderDialog,
            Cmd::Quit => Message::Close,
            Cmd::Cut => Message::EditOp(EditOp::Cut),
            Cmd::Copy => Message::EditOp(EditOp::Copy),
            Cmd::CopyMarkdown => Message::EditOp(EditOp::CopyMarkdown),
            Cmd::Paste => Message::EditOp(EditOp::Paste),
            Cmd::SelectAll => Message::EditOp(EditOp::SelectAll),
            Cmd::Sidebar => Message::ToggleSidebar,
            Cmd::Explorer => Message::ShowPanel(SidebarPref::Explorer),
            Cmd::About => Message::ToggleAbout,
        };
        self.update(m)
    }

    /// Edición solo tiene sentido si el editor es visible.
    fn editing(&self) -> bool {
        self.doc().mode.shows_editor()
    }

    fn on_edit_done(&mut self) -> Task<Message> {
        self.sel = None;
        if self.search.is_some() {
            self.recompute_search();
        }
        self.sync_preview()
    }

    fn on_key(&mut self, key: Key, mods: Modifiers, captured: bool) -> Task<Message> {
        if matches!(key, Key::Named(Named::Escape)) {
            if self.ctx.is_some() || self.menu.is_some() {
                self.ctx = None;
                self.menu = None;
                return Task::none();
            }
            if self.about {
                self.about = false;
                return Task::none();
            }
            if self.settings {
                self.settings = false;
                return Task::none();
            }
            if self.palette.is_some() {
                return self.update(Message::ClosePalette);
            }
            if self.search.is_some() {
                return self.update(Message::CloseSearch);
            }
            if self.focus {
                return self.update(Message::ToggleFocus);
            }
            self.sel = None;
            return Task::none();
        }
        if self.palette.is_some() {
            match key {
                Key::Named(Named::ArrowDown) => return self.update(Message::PaletteMove(1)),
                Key::Named(Named::ArrowUp) => return self.update(Message::PaletteMove(-1)),
                _ => {}
            }
        }
        if matches!(key, Key::Named(Named::F11)) {
            return self.update(Message::ToggleFocus);
        }
        if matches!(key, Key::Named(Named::Tab)) && mods.control() {
            return self.update(Message::CycleTab(if mods.shift() { -1 } else { 1 }));
        }
        // `command()` es ⌘ en macOS y Ctrl en Linux.
        if !mods.command() {
            return Task::none();
        }
        let shift = mods.shift();
        let ch = match key.as_ref() {
            Key::Character(c) => c.to_lowercase(),
            _ => return Task::none(),
        };
        // Portapapeles: solo si el editor o un campo de texto no la han usado ya.
        if !captured {
            let op = match (ch.as_str(), shift) {
                ("c", false) => Some(EditOp::Copy),
                ("c", true) => Some(EditOp::CopyMarkdown),
                ("x", false) => Some(EditOp::Cut),
                ("v", false) => Some(EditOp::Paste),
                ("a", false) => Some(EditOp::SelectAll),
                _ => None,
            };
            if let Some(op) = op {
                return self.edit_op(op);
            }
        }
        let m = match (ch.as_str(), shift) {
            ("o", false) => Message::OpenDialog,
            ("q", false) => Message::Close,
            ("b", true) => Message::ToggleSidebar,
            ("o", true) => Message::ToggleToc,
            ("t", false) | ("n", false) => Message::NewTab,
            ("w", _) => Message::CloseTab(self.active),
            ("s", false) => Message::Save,
            ("s", true) => Message::SaveAs,
            ("e", false) => Message::ToggleEdit,
            ("e", true) => Message::ToggleSplit,
            ("f", _) | ("h", _) => Message::OpenSearch,
            ("p", _) => Message::OpenPalette,
            (",", _) => Message::ToggleSettings,
            ("d", false) => Message::ToggleTheme,
            ("z", false) => Message::Undo,
            ("z", true) | ("y", _) => Message::Redo,
            ("b", false) => Message::Inline(Inline::Bold),
            ("i", false) => Message::Inline(Inline::Italic),
            ("k", false) => Message::Link,
            ("`", _) => Message::Inline(Inline::Code),
            ("1", false) => Message::Block(Block::Heading(1)),
            ("2", false) => Message::Block(Block::Heading(2)),
            ("3", false) => Message::Block(Block::Heading(3)),
            ("v", true) => Message::PasteImage,
            ("+", _) | ("=", _) => Message::Zoom(0.1),
            ("-", _) => Message::Zoom(-0.1),
            ("0", _) => Message::Zoom(0.0),
            _ => return Task::none(),
        };
        self.update(m)
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        let now = Instant::now();
        match msg {
            // ---- ventana
            Message::Drag => return window::oldest().and_then(window::drag),
            Message::Resize(d) => {
                return window::oldest().and_then(move |id| window::drag_resize(id, d))
            }
            Message::Close => return self.try_quit(),
            Message::Minimize => return window::oldest().and_then(|id| window::minimize(id, true)),
            Message::ToggleMaximize => return window::oldest().and_then(window::toggle_maximize),

            // ---- archivos
            Message::OpenDialog => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::Opened,
                );
            }
            Message::Opened(Some(p)) | Message::Dropped(p) | Message::OpenPath(p) => {
                let m = pref_to_mode(self.cfg.default_mode);
                self.open_doc(p, m);
                self.snap_layout();
                self.save_session();
                self.confirm_close = None;
                if self.search.is_some() {
                    self.recompute_search();
                }
                return Task::batch([self.after_navigation(), self.request_diagrams()]);
            }
            Message::Opened(None) => {}
            Message::NewTab => {
                self.new_untitled(ViewMode::Edit);
                self.snap_layout();
                return self.focus_editor();
            }
            Message::CloseTab(i) => return self.close_tab(i),
            Message::SelectTab(i) => {
                if i < self.docs.len() {
                    self.active = i;
                    self.sel = None;
                    self.sync_explorer();
                    self.confirm_close = None;
                    self.snap_layout();
                    self.save_session();
                    if self.search.is_some() {
                        self.recompute_search();
                    }
                    return Task::batch([self.after_navigation(), self.request_diagrams()]);
                }
            }
            Message::CycleTab(dir) => {
                let n = self.docs.len() as i32;
                let i = (self.active as i32 + dir).rem_euclid(n) as usize;
                return self.update(Message::SelectTab(i));
            }
            Message::Save => {
                let store = self.store.clone();
                match self.doc_mut().save(&store, false) {
                    SaveOutcome::NeedPath => return self.update(Message::SaveAs),
                    SaveOutcome::Failed(e) => {
                        let m = format!("{}: {e}", self.tr(S::SaveFailed));
                        self.say(m);
                    }
                    SaveOutcome::Saved => {
                        let m = self.tr(S::Saved);
                        self.say(m);
                    }
                    SaveOutcome::Conflict | SaveOutcome::Nothing => {}
                }
            }
            Message::SaveAs => {
                let suggested = self.tab_title(self.doc());
                let suggested = if suggested.ends_with(".md") {
                    suggested
                } else {
                    format!("{suggested}.md")
                };
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_file_name(&suggested)
                            .add_filter("Markdown", &["md"])
                            .save_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::SavedAs,
                );
            }
            Message::SavedAs(Some(p)) => {
                let store = self.store.clone();
                let old_key = self.doc().recovery_key();
                match self.doc_mut().save_as(p.clone(), &store) {
                    SaveOutcome::Failed(e) => {
                        let m = format!("{}: {e}", self.tr(S::SaveFailed));
                        self.say(m);
                    }
                    _ => {
                        files::clear_recovery(&store, &old_key);
                        self.session.add_recent(p);
                        self.save_session();
                    }
                }
            }
            Message::SavedAs(None) => {}
            Message::FileChanged(id) => {
                self.sel = None;
                let store = self.store.clone();
                if let Some(i) = self.docs.iter().position(|d| d.id == id) {
                    self.docs[i].on_disk_change(&store, now);
                    if i == self.active {
                        if self.search.is_some() {
                            self.recompute_search();
                        }
                        return self.request_diagrams();
                    }
                }
            }

            // ---- reloj
            Message::Tick(now) => return self.on_tick(now),
            Message::Frame(now) => {
                if let Some(t) = &self.tween {
                    let p = theme::ease(
                        now.saturating_duration_since(t.start).as_secs_f32() / ANIM.as_secs_f32(),
                    );
                    self.tokens = Tokens::lerp(&t.tok_from, &t.tok_to, p);
                    self.ed_w = t.ed.0 + (t.ed.1 - t.ed.0) * p;
                    self.pv_w = t.pv.0 + (t.pv.1 - t.pv.0) * p;
                    if p >= 1.0 {
                        self.tween = None;
                    }
                }
            }

            // ---- edición
            Message::Editor(action) => {
                if self.editing() {
                    let before = self.doc().scroll_line;
                    let edited = self.doc_mut().perform(action, now);
                    if edited {
                        return self.on_edit_done();
                    }
                    if self.doc().scroll_line != before {
                        return self.sync_preview();
                    }
                }
            }
            Message::Enter => {
                if self.editing() {
                    self.doc_mut().enter(now);
                    return self.on_edit_done();
                }
            }
            Message::Undo => {
                if self.editing() {
                    self.doc_mut().undo(now);
                    return self.on_edit_done();
                }
            }
            Message::Redo => {
                if self.editing() {
                    self.doc_mut().redo(now);
                    return self.on_edit_done();
                }
            }
            Message::Inline(k) => {
                if self.editing() {
                    self.doc_mut().apply_inline(k, now);
                    return self.on_edit_done();
                }
            }
            Message::Link => {
                if self.editing() {
                    self.doc_mut().insert_link(now);
                    return self.on_edit_done();
                }
            }
            Message::Block(b) => {
                if self.editing() {
                    self.doc_mut().apply_block(b, now);
                    return self.on_edit_done();
                }
            }
            Message::InsertTable => {
                if self.editing() {
                    self.doc_mut().insert_table(now);
                    return self.on_edit_done();
                }
            }
            Message::AlignTable => {
                if self.editing() {
                    self.doc_mut().align_table(now);
                    return self.on_edit_done();
                }
            }

            // ---- vista
            Message::SetMode(m) => return self.set_view_mode(m),
            Message::ToggleEdit => {
                let m = if self.doc().mode == ViewMode::Read {
                    ViewMode::Edit
                } else {
                    ViewMode::Read
                };
                return self.set_view_mode(m);
            }
            Message::ToggleSplit => {
                let m = if self.doc().mode == ViewMode::Split {
                    ViewMode::Edit
                } else {
                    ViewMode::Split
                };
                return self.set_view_mode(m);
            }
            Message::ToggleToc => {
                return self.update(Message::ShowPanel(SidebarPref::Outline));
            }
            Message::ToggleFocus => {
                self.focus = !self.focus;
                return window::oldest().and_then({
                    let f = self.focus;
                    move |id| {
                        window::set_mode(
                            id,
                            if f {
                                window::Mode::Fullscreen
                            } else {
                                window::Mode::Windowed
                            },
                        )
                    }
                });
            }
            Message::ToggleTheme => {
                let pref = match self.mode_target().toggle() {
                    Mode::Light => ThemePref::Light,
                    Mode::Dark => ThemePref::Dark,
                };
                self.set_theme_pref(pref);
            }
            Message::ToggleSettings => self.settings = !self.settings,
            Message::SetThemePref(p) => self.set_theme_pref(p),
            Message::SetLangPref(p) => {
                self.cfg.language = p;
                self.lang = Lang::resolve(p);
                self.cfg.save();
                #[cfg(target_os = "macos")]
                crate::macos::set_lang(self.lang);
            }
            Message::SystemCheck => {
                if self.cfg.theme == ThemePref::Auto {
                    self.apply_mode(Mode::system());
                }
            }
            Message::ToggleLanguage => {
                self.lang = match self.lang {
                    Lang::Es => Lang::En,
                    Lang::En => Lang::Es,
                };
                self.cfg.language = match self.lang {
                    Lang::Es => LangPref::Es,
                    Lang::En => LangPref::En,
                };
                self.cfg.save();
                #[cfg(target_os = "macos")]
                crate::macos::set_lang(self.lang);
            }
            Message::Zoom(d) => {
                self.cfg.zoom = if d == 0.0 {
                    1.0
                } else {
                    (self.cfg.zoom + d).clamp(0.5, 3.0)
                };
                self.cfg.save();
            }
            Message::ToggleFrontmatter => {
                let d = self.doc_mut();
                d.frontmatter_open = !d.frontmatter_open;
            }
            Message::TocClick(line) => return self.goto_heading(line),

            // ---- búsqueda
            Message::OpenSearch => {
                if !self.doc().mode.shows_editor() {
                    let t = self.set_view_mode(ViewMode::Split);
                    self.open_search_state();
                    return Task::batch([t, iced::widget::operation::focus(SEARCH_ID)]);
                }
                self.open_search_state();
                return iced::widget::operation::focus(SEARCH_ID);
            }
            Message::CloseSearch => {
                self.search = None;
                return self.focus_editor();
            }
            Message::SearchQuery(q) => {
                if let Some(s) = &mut self.search {
                    s.query = q;
                    s.current = None;
                }
                self.recompute_search();
                return self.jump_match(true);
            }
            Message::SearchReplaceText(r) => {
                if let Some(s) = &mut self.search {
                    s.replace = r;
                }
            }
            Message::SearchCase => {
                if let Some(s) = &mut self.search {
                    s.case_sensitive = !s.case_sensitive;
                }
                self.recompute_search();
            }
            Message::SearchNext => return self.jump_match(true),
            Message::SearchPrev => return self.jump_match(false),
            Message::ReplaceOne => {
                if let Some(s) = &self.search {
                    let (q, r, c) = (s.query.clone(), s.replace.clone(), s.case_sensitive);
                    self.doc_mut().replace_current(&q, &r, c, now);
                    self.recompute_search();
                    return self.jump_match(true);
                }
            }
            Message::ReplaceAll => {
                if let Some(s) = &self.search {
                    let (q, r, c) = (s.query.clone(), s.replace.clone(), s.case_sensitive);
                    if !q.is_empty() {
                        let n = self.doc_mut().replace_all(&q, &r, c, now);
                        self.say(format!("{n} ✓"));
                    }
                    return self.on_edit_done();
                }
            }

            // ---- conflicto
            Message::ConflictReload => {
                let store = self.store.clone();
                self.doc_mut().conflict_reload(&store, now);
                return self.on_edit_done();
            }
            Message::ConflictKeep => self.doc_mut().conflict_keep_mine(now),
            Message::ConflictDiff => self.doc_mut().conflict_toggle_diff(),

            // ---- paleta
            Message::OpenPalette => {
                self.palette = Some(PaletteState {
                    query: String::new(),
                    selected: 0,
                });
                return iced::widget::operation::focus(PALETTE_ID);
            }
            Message::ClosePalette => {
                self.palette = None;
                return self.focus_editor();
            }
            Message::PaletteQuery(q) => {
                if let Some(p) = &mut self.palette {
                    p.query = q;
                    p.selected = 0;
                }
            }
            Message::PaletteMove(d) => {
                if let Some(p) = &mut self.palette {
                    let n = palette::filter(&p.query, self.lang).len().max(1) as i32;
                    p.selected = (p.selected as i32 + d).rem_euclid(n) as usize;
                }
            }
            Message::PaletteRun => {
                if let Some(p) = self.palette.take() {
                    if let Some(c) = palette::filter(&p.query, self.lang)
                        .get(p.selected)
                        .copied()
                    {
                        let t = self.run_cmd(c);
                        return Task::batch([t]);
                    }
                }
            }
            Message::Run(c) => {
                self.palette = None;
                self.menu = None;
                self.ctx = None;
                return self.run_cmd(c);
            }

            // ---- exportación, imágenes, diagramas
            Message::Export(kind) => {
                let name = self.tab_title(self.doc());
                let stem = name.trim_end_matches(".md").to_string();
                let (ext, label) = match kind {
                    ExportKind::Html => ("html", "HTML"),
                    ExportKind::Pdf => ("pdf", "PDF"),
                };
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_file_name(format!("{stem}.{ext}"))
                            .add_filter(label, &[ext])
                            .save_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    move |p| Message::ExportPath(kind, p),
                );
            }
            Message::ExportPath(kind, Some(path)) => {
                let text = self.doc().text();
                let title = self.tab_title(self.doc());
                return Task::perform(
                    async move {
                        let (_, body) = crate::markdown_text::split_frontmatter(&text);
                        let bytes = match kind {
                            ExportKind::Html => export::to_html(&title, &text).into_bytes(),
                            ExportKind::Pdf => export::to_pdf(&title, body),
                        };
                        files::write_atomic_bytes(&path, &bytes)
                            .map(|_| path)
                            .map_err(|e| e.to_string())
                    },
                    move |r| Message::Exported(kind, r),
                );
            }
            Message::ExportPath(_, None) => {}
            Message::Exported(kind, Ok(_)) => {
                let m = match kind {
                    ExportKind::Html => self.tr(S::ExportedHtml),
                    ExportKind::Pdf => self.tr(S::ExportedPdf),
                };
                self.say(m);
            }
            Message::Exported(_, Err(e)) => {
                let m = format!("{}: {e}", self.tr(S::ExportFailed));
                self.say(m);
            }
            Message::PasteImage => {
                if !self.editing() {
                    return Task::none();
                }
                let id = self.doc().id;
                let Some(dir) = self
                    .doc()
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                else {
                    let m = match self.lang {
                        Lang::Es => "Guarda el documento antes de pegar imágenes",
                        Lang::En => "Save the document before pasting images",
                    };
                    self.say(m);
                    return Task::none();
                };
                return Task::perform(async move { clipboard::paste_image(&dir) }, move |r| {
                    Message::ImagePasted(id, r)
                });
            }
            Message::ImagePasted(id, Ok(rel)) => {
                if let Some(i) = self.docs.iter().position(|d| d.id == id) {
                    self.docs[i].insert_text(&format!("![]({rel})"), now);
                    let m = self.tr(S::ImagePasted);
                    self.say(m);
                    return self.on_edit_done();
                }
            }
            Message::ImagePasted(_, Err(_)) => {
                let m = self.tr(S::ImageFailed);
                self.say(m);
            }
            Message::MmdcChecked(ok) => {
                self.mmdc = ok;
                return self.request_diagrams();
            }
            Message::Refreshed(id, seq, payload) => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
                    d.refreshing = false;
                    if let Some(r) = payload.take() {
                        d.apply(r);
                    }
                    d.stale = seq != d.edit_seq;
                }
                if self.search.is_some() {
                    self.recompute_search();
                }
                return self.request_diagrams();
            }
            Message::DiagramDone(id, code) => {
                self.rendering.remove(&code);
                if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
                    d.refresh(true);
                }
            }

            // ---- otros
            Message::Incoming(reqs) => {
                let mut tasks: Vec<Task<Message>> =
                    reqs.into_iter().map(|r| self.handle_request(r)).collect();
                self.sel = None;
                self.snap_layout();
                self.sync_explorer();
                self.save_session();
                tasks.extend([
                    self.after_navigation(),
                    self.request_diagrams(),
                    window::oldest().and_then(|id| {
                        Task::batch([window::minimize(id, false), window::gain_focus(id)])
                    }),
                ]);
                return Task::batch(tasks);
            }
            #[cfg(target_os = "macos")]
            Message::Mac(ev) => {
                use crate::macos::{Action, Event as MacEvent};
                return match ev {
                    MacEvent::Open(paths) => self.update(Message::Incoming(
                        paths
                            .into_iter()
                            .map(|path| Request::Open {
                                path,
                                line: None,
                                mode: None,
                            })
                            .collect(),
                    )),
                    MacEvent::Menu(Action::Cmd(c)) => self.run_cmd(c),
                    MacEvent::Menu(Action::Quit) => self.try_quit(),
                    MacEvent::Menu(Action::NextTab) => self.update(Message::CycleTab(1)),
                    MacEvent::Menu(Action::PrevTab) => self.update(Message::CycleTab(-1)),
                };
            }
            Message::LinkClicked(url) => return self.open_link(&url),
            Message::Key(key, mods, captured) => return self.on_key(key, mods, captured),

            // ---- selección y portapapeles
            Message::Sel(ev) => return self.on_select(ev),
            Message::MouseUp => {
                if let Some(s) = &mut self.sel {
                    s.dragging = false;
                    if s.is_empty() {
                        self.sel = None;
                    } else {
                        let t = self.preview_text(false);
                        if !t.is_empty() {
                            return iced::clipboard::write_primary(t);
                        }
                    }
                }
            }
            Message::ClearSelection => {
                self.sel = None;
                self.ctx = None;
                self.menu = None;
            }
            Message::CopyText(t) => {
                let m = self.tr(S::Copied);
                self.say(m);
                return iced::clipboard::write(t);
            }
            Message::CopyLink(url) => {
                self.ctx = None;
                return self.update(Message::CopyText(url));
            }
            Message::EditorContext => self.ctx_target = Some(CtxTarget::Editor),
            Message::PreviewContext => {
                if self.ctx_target.is_none() {
                    self.ctx_target = Some(CtxTarget::Preview { link: None });
                }
            }
            Message::ContextAt(pos, size) => {
                self.menu = None;
                let Some(target) = self.ctx_target.take() else {
                    self.ctx = None;
                    return Task::none();
                };
                let n = self.context_entries(&target, false);
                let h: f32 = n.iter().map(Entry::height).sum::<f32>() + 12.0;
                let pos = Point::new(
                    pos.x.min(size.width - MENU_W - 6.0).max(4.0),
                    pos.y.min(size.height - h - 6.0).max(4.0),
                );
                self.ctx = Some(ContextMenu {
                    pos,
                    target,
                    can_paste: false,
                });
                return iced::clipboard::read().map(Message::ClipboardProbe);
            }
            Message::ClipboardProbe(t) => {
                if let Some(c) = &mut self.ctx {
                    c.can_paste = t.is_some_and(|t| !t.is_empty());
                }
            }
            Message::PasteText(Some(t)) => {
                if !t.is_empty() {
                    if !self.editing() {
                        let task = self.set_view_mode(ViewMode::Edit);
                        self.doc_mut().insert_text(&t, now);
                        return Task::batch([task, self.on_edit_done()]);
                    }
                    self.doc_mut().insert_text(&t, now);
                    return Task::batch([self.on_edit_done(), self.focus_editor()]);
                }
            }
            Message::PasteText(None) => {}
            Message::EditOp(op) => return self.edit_op(op),
            Message::CloseMenus => {
                self.ctx = None;
                self.menu = None;
                self.ctx_target = None;
            }
            Message::OpenMenu(id) => {
                self.ctx = None;
                self.menu = if self.menu == Some(id) {
                    None
                } else {
                    Some(id)
                };
            }
            Message::HoverMenu(id) => {
                if self.menu.is_some() {
                    self.menu = Some(id);
                }
            }

            // ---- barra lateral
            Message::ShowPanel(p) => {
                self.session.sidebar = if self.session.sidebar == p {
                    SidebarPref::Hidden
                } else {
                    p
                };
                self.sync_explorer();
                self.session.save();
            }
            Message::ToggleSidebar => {
                self.session.sidebar = match self.session.sidebar {
                    SidebarPref::Hidden => SidebarPref::Explorer,
                    _ => SidebarPref::Hidden,
                };
                self.sync_explorer();
                self.session.save();
            }
            Message::OpenFolderDialog => {
                self.menu = None;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::FolderPicked,
                );
            }
            Message::FolderPicked(Some(p)) => self.set_workspace(p),
            Message::FolderPicked(None) => {}
            Message::CloseFolder => {
                self.session.workspace = None;
                self.explorer = Explorer::default();
                self.sync_explorer();
                self.session.save();
            }
            Message::TreeToggle(p) => {
                self.explorer.toggle(&p);
                if let Some(root) = self.workspace() {
                    self.explorer.ensure(&root);
                }
            }
            Message::TreeRefresh => {
                self.explorer.refresh();
                self.sync_explorer();
            }
            Message::TreeCollapse => self.explorer.collapse_all(),
            Message::ToggleAbout => {
                self.menu = None;
                self.about = !self.about;
            }
            Message::OpenRepo => {
                self.menu = None;
                open_external_url(REPO_URL);
            }
        }
        Task::none()
    }

    /// Clic o arrastre sobre el texto de la vista de lectura.
    fn on_select(&mut self, ev: SelEvent) -> Task<Message> {
        match ev {
            SelEvent::Press {
                block,
                offset,
                clicks,
                extend,
            } => {
                self.ctx = None;
                self.menu = None;
                let text = self
                    .blocks
                    .borrow()
                    .get(block)
                    .map(select::Block::text)
                    .unwrap_or_default();
                self.sel = Some(match clicks {
                    2 => {
                        let (a, b) = select::word_at(&text, offset);
                        Selection {
                            anchor: (block, a),
                            focus: (block, b),
                            dragging: false,
                        }
                    }
                    3 => Selection {
                        anchor: (block, 0),
                        focus: (block, text.len()),
                        dragging: false,
                    },
                    _ => match self.sel {
                        Some(mut s) if extend => {
                            s.focus = (block, offset);
                            s.dragging = true;
                            s
                        }
                        _ => Selection::at((block, offset)),
                    },
                });
            }
            SelEvent::Drag { block, offset } => {
                if let Some(s) = &mut self.sel {
                    if s.dragging {
                        s.focus = (block, offset);
                    }
                }
            }
            SelEvent::Context { link } => {
                self.ctx_target = Some(CtxTarget::Preview { link });
            }
        }
        Task::none()
    }

    /// Texto seleccionado en la vista de lectura (plano o como Markdown).
    fn preview_text(&self, as_markdown: bool) -> String {
        let Some(sel) = self.sel.filter(|s| !s.is_empty()) else {
            return String::new();
        };
        let blocks = self.blocks.borrow();
        if as_markdown {
            select::markdown(&blocks, &sel)
        } else {
            select::plain(&blocks, &sel)
        }
    }

    fn editor_selection(&self) -> Option<String> {
        if !self.doc().has_editor() || !self.doc().mode.shows_editor() {
            return None;
        }
        self.doc().editor.selection().filter(|s| !s.is_empty())
    }

    /// Dónde actúan copiar, pegar o seleccionar todo cuando no hay menú contextual.
    fn default_target(&self) -> CtxTarget {
        let preview_sel = self.sel.is_some_and(|s| !s.is_empty());
        if !self.doc().mode.shows_editor() || preview_sel {
            CtxTarget::Preview { link: None }
        } else {
            CtxTarget::Editor
        }
    }

    fn edit_op(&mut self, op: EditOp) -> Task<Message> {
        self.menu = None;
        let target = self
            .ctx
            .take()
            .map(|c| c.target)
            .unwrap_or_else(|| self.default_target());
        let now = Instant::now();
        let on_editor = target == CtxTarget::Editor;
        match op {
            EditOp::Copy | EditOp::CopyMarkdown => {
                let t = if on_editor {
                    self.editor_selection().unwrap_or_default()
                } else {
                    self.preview_text(op == EditOp::CopyMarkdown)
                };
                if !t.is_empty() {
                    return self.update(Message::CopyText(t));
                }
            }
            EditOp::Cut => {
                if let Some(t) = self.editor_selection() {
                    self.doc_mut()
                        .perform(Action::Edit(text_editor::Edit::Delete), now);
                    return Task::batch([
                        iced::clipboard::write(t),
                        self.on_edit_done(),
                        self.focus_editor(),
                    ]);
                }
            }
            EditOp::Paste => return iced::clipboard::read().map(Message::PasteText),
            EditOp::SelectAll => {
                if on_editor {
                    self.doc_mut().perform(Action::SelectAll, now);
                    return self.focus_editor();
                }
                let blocks = self.blocks.borrow();
                if let Some(last) = blocks.last() {
                    self.sel = Some(Selection {
                        anchor: (0, 0),
                        focus: (blocks.len() - 1, last.text().len()),
                        dragging: false,
                    });
                }
            }
            EditOp::FindSelection => {
                let t = if on_editor {
                    self.editor_selection().unwrap_or_default()
                } else {
                    self.preview_text(false)
                };
                let q: String = t
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(120)
                    .collect();
                let open = self.update(Message::OpenSearch);
                let set = self.update(Message::SearchQuery(q));
                return Task::batch([open, set]);
            }
        }
        Task::none()
    }

    fn open_search_state(&mut self) {
        if self.search.is_none() {
            let seed = self
                .doc()
                .editor
                .selection()
                .filter(|s| !s.contains('\n') && s.len() < 80)
                .unwrap_or_default();
            self.search = Some(SearchState {
                query: seed,
                replace: String::new(),
                case_sensitive: false,
                matches: Vec::new(),
                current: None,
            });
            self.recompute_search();
        }
    }

    fn open_link(&mut self, url: &str) -> Task<Message> {
        if let Some(anchor) = url.strip_prefix('#') {
            let target = self
                .doc()
                .toc
                .iter()
                .find(|h| slug(&h.title) == slug(anchor))
                .map(|h| h.line);
            if let Some(line) = target {
                return self.goto_heading(line);
            }
            return Task::none();
        }
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            open_external_url(url);
            return Task::none();
        }
        // Enlace relativo a otro documento Markdown.
        let rel = url.split('#').next().unwrap_or(url);
        if let Some(dir) = self.doc().path.as_ref().and_then(|p| p.parent()) {
            let p = dir.join(rel);
            if p.exists() {
                let is_md = p.extension().is_some_and(|e| {
                    ["md", "markdown", "mdown"]
                        .iter()
                        .any(|x| e.eq_ignore_ascii_case(x))
                });
                if is_md {
                    return self.update(Message::OpenPath(p));
                }
                open_external_path(&p);
            }
        }
        Task::none()
    }

    fn needs_tick(&self) -> bool {
        self.toast.is_some()
            || self
                .docs
                .iter()
                .any(|d| d.dirty || d.stale || d.save_error.is_some())
    }

    fn on_tick(&mut self, now: Instant) -> Task<Message> {
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, t)| now.duration_since(*t) > Duration::from_secs(3))
        {
            self.toast = None;
        }
        let delay = Duration::from_millis(self.cfg.autosave_ms);
        let store = self.store.clone();
        let active = self.active;
        let mut refreshed = false;
        let mut failure: Option<String> = None;
        let mut jobs: Vec<(u64, u64, String, bool)> = Vec::new();
        for (i, d) in self.docs.iter_mut().enumerate() {
            let with_preview = i == active && d.mode.shows_preview();
            // Cuanto más grande el documento, más se espera antes de recalcular.
            let debounce = Duration::from_millis(220 + (d.stats.chars / 4000).min(1800) as u64);
            if d.stale && !d.refreshing && now.duration_since(d.last_edit) >= debounce {
                if d.is_large() {
                    d.refreshing = true;
                    jobs.push((d.id, d.edit_seq, d.text(), with_preview));
                } else {
                    d.refresh(with_preview);
                    refreshed |= i == active;
                }
            }
            if d.wants_autosave(now, delay) {
                if let SaveOutcome::Failed(e) = d.save(&store, false) {
                    failure = Some(e);
                }
            }
            d.maybe_save_recovery(&store, now);
        }
        let mut tasks: Vec<Task<Message>> = jobs
            .into_iter()
            .map(|(id, seq, text, wp)| {
                Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(document::compute(&text, wp));
                        });
                        rx.await.ok()
                    },
                    move |r| Message::Refreshed(id, seq, Payload::new(r)),
                )
            })
            .collect();
        if let Some(e) = failure {
            let m = format!("{}: {e}", self.tr(S::SaveFailed));
            self.say(m);
        }
        if refreshed {
            if self.search.is_some() {
                self.recompute_search();
            }
            tasks.push(self.request_diagrams());
        }
        Task::batch(tasks)
    }

    // ------------------------------------------------------------ suscripciones

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|ev, status, _id| match ev {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => Some(
                Message::Key(key, modifiers, status == event::Status::Captured),
            ),
            Event::Window(window::Event::FileDropped(p)) => Some(Message::Dropped(p)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Message::MouseUp)
            }
            _ => None,
        });
        let mut subs = vec![events];
        for d in &self.docs {
            if let Some(p) = &d.path {
                subs.push(
                    Subscription::run_with((d.id, p.clone()), |(id, path)| {
                        let id = *id;
                        watcher::watch(path).map(move |_| id)
                    })
                    .map(Message::FileChanged),
                );
            }
        }
        subs.push(Subscription::run(instance::incoming).map(Message::Incoming));
        // Botón de cerrar de la ventana (o Alt+F4): pasa por `try_quit`.
        subs.push(window::close_requests().map(|_| Message::Close));
        #[cfg(target_os = "macos")]
        subs.push(Subscription::run(crate::macos::events).map(Message::Mac));
        if self.needs_tick() {
            subs.push(time::every(Duration::from_millis(150)).map(Message::Tick));
        }
        if self.cfg.theme == ThemePref::Auto {
            // Sigue los cambios de tema del sistema mientras la preferencia sea «Sistema».
            subs.push(time::every(Duration::from_secs(3)).map(|_| Message::SystemCheck));
        }
        if self.tween.is_some() {
            subs.push(window::frames().map(Message::Frame));
        }
        Subscription::batch(subs)
    }

    // -------------------------------------------------------------------- vista

    fn titlebar(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let name = format!("{}{}", if d.dirty { "● " } else { "" }, self.tab_title(d));
        let drag = |content: Element<'static, Message>| {
            mouse_area(content)
                .on_press(Message::Drag)
                .on_double_click(Message::ToggleMaximize)
        };
        let title = container(text(name).size(12.5).color(tk.text_dim))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        if NATIVE_CHROME {
            // Los semáforos los pone macOS encima y los menús van en la barra del sistema.
            return container(drag(
                container(title)
                    .padding(iced::padding::left(TRAFFIC_LIGHTS).right(TRAFFIC_LIGHTS))
                    .into(),
            ))
            .width(Length::Fill)
            .height(Length::Fixed(TITLEBAR_H))
            .style(ui::side(tk))
            .into();
        }
        let win = |i: Icon, m: Message| {
            button(
                container(icons::icon(i, 15.0, tk.text_dim))
                    .center_x(Length::Fixed(34.0))
                    .center_y(Length::Fixed(26.0)),
            )
            .style(ui::menu_title(tk, false))
            .padding(0)
            .on_press(m)
        };
        let mut menus = row![].spacing(MENU_GAP).align_y(Alignment::Center);
        for id in MenuId::ALL {
            let label = self.tr(id.label());
            menus = menus.push(
                mouse_area(
                    button(
                        text(label)
                            .size(13)
                            .width(Length::Fill)
                            .align_x(Alignment::Center),
                    )
                    .style(ui::menu_title(tk, self.menu == Some(id)))
                    .padding([4, 0])
                    .width(Length::Fixed(menu_title_w(label)))
                    .on_press(Message::OpenMenu(id)),
                )
                .on_enter(Message::HoverMenu(id)),
            );
        }
        let bar = row![
            container(icons::icon(Icon::Logo, 18.0, tk.accent))
                .center_x(Length::Fixed(LOGO_W))
                .center_y(Length::Fill),
            menus,
            drag(title.into()),
            row![
                win(Icon::Minimize, Message::Minimize),
                win(Icon::Maximize, Message::ToggleMaximize),
                win(Icon::Close, Message::Close),
            ]
            .spacing(2)
            .padding(iced::padding::right(6)),
        ]
        .align_y(Alignment::Center)
        .height(Length::Fill);
        container(bar)
            .width(Length::Fill)
            .height(Length::Fixed(TITLEBAR_H))
            .style(ui::side(tk))
            .into()
    }

    fn tabbar(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut tabs = row![].spacing(2).align_y(Alignment::End);
        for (i, d) in self.docs.iter().enumerate() {
            let active = i == self.active;
            let (mark, mark_color) = if d.conflict.is_some() {
                ("⚠", tk.warning)
            } else if d.dirty {
                ("●", tk.text_dim)
            } else {
                ("", tk.text_dim)
            };
            let fg = if active { tk.text } else { tk.text_dim };
            let label = row![
                icons::icon(
                    Icon::File,
                    14.0,
                    if active { tk.accent } else { tk.text_dim }
                ),
                text(shorten(&self.tab_title(d), 18))
                    .size(13)
                    .color(fg)
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fill),
                text(mark).size(10).color(mark_color),
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            let tab = row![
                button(label)
                    .style(ui::menu_title(tk, false))
                    .padding([5, 8])
                    .width(Length::Fixed(164.0))
                    .on_press(Message::SelectTab(i)),
                button(icons::icon(Icon::Close, 13.0, tk.text_dim))
                    .style(ui::menu_title(tk, false))
                    .padding(3)
                    .on_press(Message::CloseTab(i)),
            ]
            .spacing(2)
            .align_y(Alignment::Center);
            tabs = tabs.push(
                container(tab)
                    .padding(iced::padding::left(3).right(5).top(3).bottom(3))
                    .style(ui::tab(tk, active)),
            );
        }
        let tabs = scrollable(tabs).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ));
        container(
            row![
                tabs.width(Length::Shrink),
                button(icons::icon(Icon::Plus, 15.0, tk.text_dim))
                    .style(ui::menu_title(tk, false))
                    .padding(5)
                    .on_press(Message::NewTab),
                Space::new().width(Length::Fill),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .padding(iced::padding::left(8).right(8).top(6)),
        )
        .style(ui::side(tk))
        .width(Length::Fill)
        .into()
    }

    /// Cabecera del documento: ruta a la izquierda y modo de vista a la derecha.
    fn doc_header(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let mut crumbs = row![].spacing(6).align_y(Alignment::Center);
        let parts: Vec<String> = match &d.path {
            Some(p) => {
                let root = self.workspace();
                let shown = root
                    .as_deref()
                    .and_then(|r| p.strip_prefix(r.parent().unwrap_or(r)).ok())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| {
                        p.iter()
                            .rev()
                            .take(3)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect()
                    });
                shown
                    .iter()
                    .map(|c| c.to_string_lossy().into_owned())
                    .collect()
            }
            None => vec![self.tab_title(d)],
        };
        let last = parts.len().saturating_sub(1);
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 {
                crumbs = crumbs.push(icons::icon(Icon::ChevronRight, 12.0, tk.text_dim));
            }
            crumbs = crumbs.push(
                text(part)
                    .size(12.5)
                    .color(if i == last { tk.text } else { tk.text_dim })
                    .wrapping(text::Wrapping::None),
            );
        }
        let mode = d.mode;
        let seg = |i: Icon, label: &'static str, m: ViewMode| {
            let on = mode == m;
            button(
                row![
                    icons::icon(i, 14.0, if on { tk.text } else { tk.text_dim }),
                    text(label).size(12.5),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .style(ui::segment(tk, on))
            .padding([3, 10])
            .on_press(Message::SetMode(m))
        };
        let modes = container(
            row![
                seg(Icon::Book, self.tr(S::Read), ViewMode::Read),
                seg(Icon::Pencil, self.tr(S::Edit), ViewMode::Edit),
                seg(Icon::Columns, self.tr(S::Split), ViewMode::Split),
            ]
            .spacing(2),
        )
        .padding(2)
        .style(ui::segmented(tk));
        container(
            row![
                scrollable(crumbs)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(0).scroller_width(0),
                    ))
                    .width(Length::Fill),
                modes,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([8, 16])
        .width(Length::Fill)
        .style(ui::page(tk))
        .into()
    }

    fn conflict_banner(&self) -> Option<Element<'_, Message>> {
        let tk = self.tokens;
        let c = self.doc().conflict.as_ref()?;
        let shown = c.diff.is_some();
        let head = row![
            text(self.tr(S::ConflictTitle)).size(13).width(Length::Fill),
            button(text(self.tr(S::ConflictReload)).size(12.5))
                .style(ui::flat(tk, false))
                .on_press(Message::ConflictReload),
            button(text(self.tr(S::ConflictKeep)).size(12.5))
                .style(ui::solid(tk))
                .on_press(Message::ConflictKeep),
            button(
                text(if shown {
                    self.tr(S::ConflictHideDiff)
                } else {
                    self.tr(S::ConflictDiff)
                })
                .size(12.5)
            )
            .style(ui::flat(tk, shown))
            .on_press(Message::ConflictDiff),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let mut col = column![head].spacing(8);
        if let Some(diff) = &c.diff {
            let lines = diff
                .iter()
                .take(400)
                .fold(column![].spacing(0), |col, (tag, l)| {
                    let color = match tag {
                        '+' => tk.success,
                        '-' => tk.danger,
                        _ => tk.text_dim,
                    };
                    col.push(
                        text(format!("{tag} {l}"))
                            .size(12)
                            .font(theme::MONO_FONT)
                            .color(color),
                    )
                });
            col = col.push(
                container(scrollable(lines).height(Length::Fixed(170.0)))
                    .padding(8)
                    .width(Length::Fill)
                    .style(ui::code_box(tk)),
            );
        }
        Some(
            container(col)
                .padding([8, 14])
                .width(Length::Fill)
                .style(ui::banner(tk, tk.warning))
                .into(),
        )
    }

    fn notice_banner(&self) -> Option<Element<'_, Message>> {
        let tk = self.tokens;
        let d = self.doc();
        let msg = d
            .save_error
            .as_ref()
            .map(|e| format!("{}: {e}", self.tr(S::SaveFailed)))?;
        Some(
            container(text(msg).size(13))
                .padding([6, 14])
                .width(Length::Fill)
                .style(ui::banner(tk, tk.danger))
                .into(),
        )
    }

    fn search_bar(&self) -> Option<Element<'_, Message>> {
        let tk = self.tokens;
        let s = self.search.as_ref()?;
        let count = if s.query.is_empty() {
            String::new()
        } else if s.matches.is_empty() {
            self.tr(S::NoMatches).to_string()
        } else {
            format!(
                "{}/{}",
                s.current.map(|i| i + 1).unwrap_or(0),
                s.matches.len()
            )
        };
        let small = |label: String, m: Message, active: bool| {
            button(text(label).size(12.5))
                .style(ui::flat(tk, active))
                .padding([3, 8])
                .on_press(m)
        };
        let bar = row![
            text_input(self.tr(S::Find), &s.query)
                .id(SEARCH_ID)
                .on_input(Message::SearchQuery)
                .on_submit(Message::SearchNext)
                .size(13)
                .padding([4, 8])
                .style(ui::input(tk))
                .width(Length::FillPortion(3)),
            text_input(self.tr(S::Replace), &s.replace)
                .id(REPLACE_ID)
                .on_input(Message::SearchReplaceText)
                .on_submit(Message::ReplaceOne)
                .size(13)
                .padding([4, 8])
                .style(ui::input(tk))
                .width(Length::FillPortion(3)),
            text(count)
                .size(12.5)
                .color(tk.text_dim)
                .width(Length::Fixed(80.0)),
            small("↑".into(), Message::SearchPrev, false),
            small("↓".into(), Message::SearchNext, false),
            small(
                self.tr(S::MatchCase).into(),
                Message::SearchCase,
                s.case_sensitive
            ),
            small(self.tr(S::Replace).into(), Message::ReplaceOne, false),
            small(self.tr(S::ReplaceAll).into(), Message::ReplaceAll, false),
            small("✕".into(), Message::CloseSearch, false),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        Some(
            container(bar)
                .padding([6, 12])
                .width(Length::Fill)
                .style(ui::bar(tk))
                .into(),
        )
    }

    fn statusbar(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let (state, color) = if d.save_error.is_some() {
            (self.tr(S::SaveFailed), tk.danger)
        } else if d.conflict.is_some() {
            ("⚠", tk.warning)
        } else if d.dirty {
            (
                if d.path.is_some() {
                    self.tr(S::Saving)
                } else {
                    self.tr(S::Unsaved)
                },
                tk.warning,
            )
        } else {
            (self.tr(S::Saved), tk.success)
        };
        let mut right = format!(
            "{} {} · {} {} · {} {}",
            d.stats.words,
            self.tr(S::Words),
            d.stats.chars,
            self.tr(S::Chars),
            d.stats.minutes,
            self.tr(S::Minutes)
        );
        if d.mode.shows_editor() {
            let (l, c) = crate::document::cursor_pos(&d.editor);
            right = format!("Ln {}, Col {} · {right}", l + 1, c + 1);
        }
        container(
            row![
                text(state).size(12).color(color),
                Space::new().width(Length::Fill),
                text(right).size(12).color(tk.text_dim),
            ]
            .align_y(Alignment::Center),
        )
        .padding([4, 14])
        .width(Length::Fill)
        .style(ui::side(tk))
        .into()
    }

    fn activity_bar(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let item = |i: Icon, tip: S, on: bool, m: Message| -> Element<'_, Message> {
            let b = row![
                container(Space::new().width(2).height(20)).style(ui::accent_bar(tk, on)),
                button(
                    container(icons::icon(i, 20.0, if on { tk.text } else { tk.text_dim }))
                        .center_x(Length::Fixed(36.0))
                        .center_y(Length::Fixed(36.0)),
                )
                .style(ui::activity(tk))
                .padding(0)
                .on_press(m),
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            iced::widget::tooltip(
                b,
                container(text(self.tr(tip)).size(12))
                    .padding([4, 8])
                    .style(ui::menu(tk)),
                iced::widget::tooltip::Position::Right,
            )
            .gap(2)
            .into()
        };
        let side = self.session.sidebar;
        container(
            column![
                item(
                    Icon::Files,
                    S::Explorer,
                    side == SidebarPref::Explorer,
                    Message::ShowPanel(SidebarPref::Explorer)
                ),
                item(
                    Icon::Outline,
                    S::Contents,
                    side == SidebarPref::Outline,
                    Message::ShowPanel(SidebarPref::Outline)
                ),
                item(
                    Icon::Search,
                    S::CmdFind,
                    self.search.is_some(),
                    Message::OpenSearch
                ),
                Space::new().height(Length::Fill),
                item(
                    Icon::Settings,
                    S::Settings,
                    self.settings,
                    Message::ToggleSettings
                ),
            ]
            .spacing(4)
            .padding(iced::padding::top(8).bottom(10)),
        )
        .width(Length::Fixed(ACTIVITY_W))
        .height(Length::Fill)
        .style(ui::side(tk))
        .into()
    }

    /// Título de una sección de la barra lateral, con sus acciones a la derecha.
    fn side_header<'a>(
        &self,
        title: String,
        actions: Vec<(Icon, S, Message)>,
    ) -> Element<'a, Message> {
        let tk = self.tokens;
        let mut r = row![text(title)
            .size(11.5)
            .color(tk.text_dim)
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..theme::UI_FONT
            })
            .wrapping(text::Wrapping::None)
            .width(Length::Fill)]
        .spacing(2)
        .align_y(Alignment::Center);
        for (i, tip, m) in actions {
            r = r.push(
                self.tip(
                    button(icons::icon(i, 15.0, tk.text_dim))
                        .style(ui::menu_title(tk, false))
                        .padding(3)
                        .on_press(m),
                    tip,
                ),
            );
        }
        container(r)
            .padding(iced::padding::left(14).right(8).top(10).bottom(4))
            .into()
    }

    /// Texto de ayuda al pasar el ratón por un botón de icono.
    fn tip<'a>(&self, content: impl Into<Element<'a, Message>>, s: S) -> Element<'a, Message> {
        let tk = self.tokens;
        iced::widget::tooltip(
            content,
            container(text(self.tr(s)).size(12))
                .padding([4, 8])
                .style(ui::menu(tk)),
            iced::widget::tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    }

    fn sidebar(&self) -> Option<Element<'_, Message>> {
        let body = match self.session.sidebar {
            SidebarPref::Hidden => return None,
            SidebarPref::Explorer => self.explorer_panel(),
            SidebarPref::Outline => self.outline_panel(),
        };
        let tk = self.tokens;
        Some(
            row![
                container(body)
                    .width(Length::Fixed(SIDEBAR_W))
                    .height(Length::Fill)
                    .style(ui::side(tk)),
                rule::vertical(1).style(ui::line(tk)),
            ]
            .into(),
        )
    }

    fn explorer_panel(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut col = column![].spacing(1);
        // Editores abiertos.
        col = col.push(self.side_header(self.tr(S::OpenEditors).to_uppercase(), vec![]));
        let mut open = column![].spacing(1).padding([0, 6]);
        for (i, d) in self.docs.iter().enumerate() {
            let active = i == self.active;
            open = open.push(
                button(
                    row![
                        icons::icon(
                            Icon::File,
                            15.0,
                            if active { tk.accent } else { tk.text_dim }
                        ),
                        text(self.tab_title(d))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .width(Length::Fill),
                        text(if d.dirty { "●" } else { "" })
                            .size(9)
                            .color(tk.text_dim),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .style(ui::row_item(tk, active))
                .padding([4, 8])
                .width(Length::Fill)
                .on_press(Message::SelectTab(i)),
            );
        }
        col = col.push(open);
        // Carpeta.
        match self.workspace() {
            None => {
                col = col.push(self.side_header(self.tr(S::Explorer).to_uppercase(), vec![]));
                col = col.push(
                    column![
                        text(self.tr(S::NoFolder)).size(13).color(tk.text),
                        text(self.tr(S::NoFolderHint)).size(12.5).color(tk.text_dim),
                        button(
                            row![
                                icons::icon(Icon::OpenFolder, 15.0, iced::Color::WHITE),
                                text(self.tr(S::OpenFolder)).size(13),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .style(ui::solid(tk))
                        .padding([6, 12])
                        .on_press(Message::OpenFolderDialog),
                    ]
                    .spacing(8)
                    .padding([6, 14]),
                );
            }
            Some(root) => {
                let name = root
                    .file_name()
                    .map(|n| n.to_string_lossy().to_uppercase())
                    .unwrap_or_else(|| root.to_string_lossy().into_owned());
                let mut actions = vec![
                    (Icon::OpenFolder, S::OpenFolder, Message::OpenFolderDialog),
                    (Icon::Refresh, S::Refresh, Message::TreeRefresh),
                    (Icon::Collapse, S::CollapseAll, Message::TreeCollapse),
                ];
                if self.session.workspace.is_some() {
                    actions.push((Icon::Close, S::CloseFolder, Message::CloseFolder));
                }
                col = col.push(self.side_header(name, actions));
                let mut tree = column![].spacing(1).padding([0, 6]);
                let rows = self.explorer.rows(&root);
                if rows.is_empty() {
                    tree = tree.push(
                        container(text(self.tr(S::EmptyFolder)).size(12.5).color(tk.text_dim))
                            .padding([4, 10]),
                    );
                }
                let current = self.doc().path.as_deref();
                for r in rows {
                    let e = r.entry;
                    let active = current == Some(e.path.as_path());
                    let lead: Element<'_, Message> = if e.dir {
                        icons::icon(
                            if r.open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            13.0,
                            tk.text_dim,
                        )
                    } else {
                        Space::new().width(13).into()
                    };
                    let kind = if e.dir {
                        icons::icon(
                            if r.open {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            },
                            15.0,
                            tk.text_dim,
                        )
                    } else {
                        icons::icon(
                            Icon::File,
                            15.0,
                            if active { tk.accent } else { tk.text_dim },
                        )
                    };
                    let msg = if e.dir {
                        Message::TreeToggle(e.path.clone())
                    } else {
                        Message::OpenPath(e.path.clone())
                    };
                    tree = tree.push(
                        button(
                            row![
                                Space::new().width(r.depth as f32 * 14.0),
                                lead,
                                kind,
                                text(e.name.clone()).size(13).wrapping(text::Wrapping::None),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .style(ui::row_item(tk, active))
                        .padding([3, 6])
                        .width(Length::Fill)
                        .on_press(msg),
                    );
                }
                col = col.push(tree);
            }
        }
        scrollable(col.padding(iced::padding::bottom(12)))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Fill)
            .into()
    }

    fn outline_panel(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let mut col = column![self.side_header(self.tr(S::Contents).to_uppercase(), vec![])];
        let mut list = column![].spacing(1).padding([0, 6]);
        if d.toc.is_empty() {
            list = list.push(
                container(text(self.tr(S::NoHeadings)).size(12.5).color(tk.text_dim))
                    .padding([4, 10]),
            );
        }
        let min = d.toc.iter().map(|h| h.level).min().unwrap_or(1);
        for h in &d.toc {
            let indent = (h.level - min) as f32 * 14.0;
            list = list.push(
                button(row![
                    Space::new().width(indent),
                    text(h.title.clone())
                        .size(if h.level == min { 13.0 } else { 12.5 })
                        .wrapping(text::Wrapping::None)
                ])
                .style(ui::row_item(tk, false))
                .padding([4, 8])
                .width(Length::Fill)
                .on_press(Message::TocClick(h.line)),
            );
        }
        col = col.push(list);
        scrollable(col.padding(iced::padding::bottom(12)))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Fill)
            .into()
    }

    fn editor_view(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let (query, case) = self
            .search
            .as_ref()
            .map(|s| (s.query.clone(), s.case_sensitive))
            .unwrap_or_default();
        let ed = editor_widget(&d.editor)
            .id(EDITOR_ID)
            .on_action(Message::Editor)
            .font(theme::MONO_FONT)
            .size(theme::EDITOR_SIZE * self.cfg.zoom)
            .line_height(1.6)
            .padding([28, 44])
            .wrapping(text::Wrapping::WordOrGlyph)
            .height(Length::Fill)
            .placeholder("…")
            .highlight_with::<MdHighlighter>(
                highlight::Settings {
                    tokens: tk,
                    query,
                    case_sensitive: case,
                },
                highlight::format,
            )
            .key_binding(|kp| {
                let focused = matches!(kp.status, text_editor::Status::Focused { .. });
                if focused
                    && matches!(kp.key.as_ref(), Key::Named(Named::Enter))
                    && !kp.modifiers.command()
                    && !kp.modifiers.shift()
                {
                    return Some(Binding::Custom(Message::Enter));
                }
                Binding::from_key_press(kp)
            })
            .style(ui::editor(tk));
        mouse_area(ed).on_right_press(Message::EditorContext).into()
    }

    fn preview_view(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let style = markdown::Style {
            font: theme::UI_FONT,
            inline_code_highlight: markdown::Highlight {
                background: iced::Background::Color(tk.code_bg),
                border: iced::border::rounded(4),
            },
            inline_code_padding: iced::padding::left(3).right(3),
            inline_code_color: tk.syn_code,
            inline_code_font: theme::MONO_FONT,
            code_block_font: theme::MONO_FONT,
            link_color: tk.accent,
        };
        let zoom = self.cfg.zoom;
        let base = theme::BASE_SIZE * zoom;
        let mut settings = markdown::Settings::with_text_size(base, style);
        settings.h1_size = (base * 1.875).into();
        settings.h2_size = (base * 1.5).into();
        settings.h3_size = (base * 1.25).into();
        settings.h4_size = (base * 1.1).into();
        settings.h5_size = base.into();
        settings.h6_size = base.into();
        settings.code_size = (base * 0.86).into();
        settings.spacing = (base * 0.9).into();
        self.blocks.borrow_mut().clear();
        let viewer = Viewer {
            base: d
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(Path::to_path_buf),
            tokens: tk,
            blocks: &self.blocks,
            sel: self.sel,
            lang: self.lang,
            prefix: RefCell::new(String::new()),
            joiner: Cell::new(None),
            list_depth: Cell::new(0),
            quote_depth: Cell::new(0),
            cells: Cell::new(None),
        };
        let doc = markdown::view_with(d.preview.items(), settings, &viewer);
        let mut col = column![].spacing(14);
        if let Some(fm) = &d.frontmatter {
            let toggle = button(
                text(format!(
                    "{} {}",
                    if d.frontmatter_open { "▾" } else { "▸" },
                    self.tr(S::Metadata)
                ))
                .size(12.5),
            )
            .style(ui::flat(tk, false))
            .padding([2, 8])
            .on_press(Message::ToggleFrontmatter);
            col = col.push(toggle);
            if d.frontmatter_open {
                col = col.push(
                    container(
                        text(fm.clone())
                            .size(12.5 * zoom)
                            .font(theme::MONO_FONT)
                            .color(tk.syn_meta),
                    )
                    .padding(10)
                    .width(Length::Fill)
                    .style(ui::code_box(tk)),
                );
            }
        }
        col = col.push(doc);
        let page = scrollable(
            container(container(col).max_width(self.cfg.reading_width * zoom.max(1.0)))
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(iced::padding::top(36).bottom(96).left(48).right(48)),
        )
        .id(PREVIEW_ID)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(6).scroller_width(6),
        ))
        .width(Length::Fill)
        .height(Length::Fill);
        mouse_area(page)
            .on_press(Message::ClearSelection)
            .on_right_press(Message::PreviewContext)
            .into()
    }

    fn welcome(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let action = |i: Icon, label: &'static str, keys: String, m: Message| {
            button(
                row![
                    icons::icon(i, 17.0, tk.accent),
                    text(label).size(14).color(tk.text).width(Length::Fill),
                    text(keys).size(12).color(tk.text_dim),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .style(ui::row_item(tk, false))
            .padding([7, 10])
            .width(Length::Fill)
            .on_press(m)
        };
        let mut col = column![
            row![
                icons::icon(Icon::Logo, 34.0, tk.accent),
                text("Folio").size(30).color(tk.text).font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..theme::UI_FONT
                }),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text(self.tr(S::Welcome)).size(14).color(tk.text_dim),
            Space::new().height(18),
            action(
                Icon::Plus,
                self.tr(S::NewDocument),
                Cmd::NewTab.shortcut(),
                Message::NewTab
            ),
            action(
                Icon::File,
                self.tr(S::CmdOpen),
                Cmd::Open.shortcut(),
                Message::OpenDialog
            ),
            action(
                Icon::OpenFolder,
                self.tr(S::CmdOpenFolder),
                String::new(),
                Message::OpenFolderDialog
            ),
            Space::new().height(18),
            text(self.tr(S::Recent).to_uppercase())
                .size(11.5)
                .color(tk.text_dim)
                .font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..theme::UI_FONT
                }),
        ]
        .spacing(4)
        .width(Length::Fixed(440.0));
        let recents: Vec<&PathBuf> = self
            .session
            .recents
            .iter()
            .filter(|p| p.exists())
            .take(8)
            .collect();
        if recents.is_empty() {
            col = col.push(
                container(text(self.tr(S::NoRecent)).size(13).color(tk.text_dim)).padding([6, 10]),
            );
        }
        for p in recents {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // La carpeta distingue archivos con el mismo nombre.
            let dir = p.parent().map(|d| shorten_path(d, 40)).unwrap_or_default();
            col = col.push(
                button(
                    row![
                        icons::icon(Icon::File, 15.0, tk.text_dim),
                        text(name)
                            .size(13.5)
                            .color(tk.text)
                            .wrapping(text::Wrapping::None),
                        text(dir)
                            .size(12)
                            .color(tk.text_dim)
                            .wrapping(text::Wrapping::None)
                            .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .style(ui::row_item(tk, false))
                .padding([6, 10])
                .width(Length::Fill)
                .on_press(Message::OpenPath(p.clone())),
            );
        }
        scrollable(center(col).padding(40))
            .height(Length::Fill)
            .into()
    }

    fn content(&self) -> Element<'_, Message> {
        let d = self.doc();
        if let Some(err) = &d.error {
            return center(text(err.clone()).color(self.tokens.danger)).into();
        }
        if d.path.is_none() && d.untitled > 0 && d.mode == ViewMode::Read && d.editor.is_empty() {
            return self.welcome();
        }
        let tk = self.tokens;
        let portion = |w: f32| Length::FillPortion((w * 1000.0).round().max(1.0) as u16);
        let mut r = row![];
        if self.ed_w > 0.01 && d.mode.shows_editor() || self.ed_w > 0.01 {
            let ed = container(self.editor_view())
                .width(portion(self.ed_w))
                .height(Length::Fill);
            r = r.push(ed);
        }
        if self.ed_w > 0.01 && self.pv_w > 0.01 {
            r = r.push(rule::vertical(1).style(ui::line(tk)));
        }
        if self.pv_w > 0.01 {
            r = r.push(
                container(self.preview_view())
                    .width(portion(self.pv_w))
                    .height(Length::Fill),
            );
        }
        r.height(Length::Fill).into()
    }

    fn settings_view(&self) -> Option<Element<'_, Message>> {
        if !self.settings {
            return None;
        }
        let tk = self.tokens;
        let choice = |label: &'static str, pref: ThemePref| {
            button(
                text(label)
                    .size(13.5)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .style(ui::flat(tk, self.cfg.theme == pref))
            .padding([6, 10])
            .width(Length::Fill)
            .on_press(Message::SetThemePref(pref))
        };
        let lang = |label: &'static str, pref: LangPref| {
            button(
                text(label)
                    .size(13.5)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .style(ui::flat(tk, self.cfg.language == pref))
            .padding([6, 10])
            .width(Length::Fill)
            .on_press(Message::SetLangPref(pref))
        };
        let panel = container(
            column![
                row![
                    text(self.tr(S::Settings)).size(15).width(Length::Fill),
                    button(text("✕").size(13))
                        .style(ui::flat(tk, false))
                        .padding([2, 8])
                        .on_press(Message::ToggleSettings),
                ]
                .align_y(Alignment::Center),
                text(self.tr(S::Appearance)).size(12.5).color(tk.text_dim),
                row![
                    choice(self.tr(S::ThemeLight), ThemePref::Light),
                    choice(self.tr(S::ThemeDark), ThemePref::Dark),
                    choice(self.tr(S::ThemeSystem), ThemePref::Auto),
                ]
                .spacing(4),
                text(self.tr(S::LanguageLabel))
                    .size(12.5)
                    .color(tk.text_dim),
                row![
                    lang(self.tr(S::LangAuto), LangPref::Auto),
                    lang("Español", LangPref::Es),
                    lang("English", LangPref::En),
                ]
                .spacing(4),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fixed(380.0))
        .style(ui::sheet(tk));
        Some(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .padding(iced::Padding::ZERO.top(90))
                .into(),
        )
    }

    fn palette_view(&self) -> Option<Element<'_, Message>> {
        let tk = self.tokens;
        let p = self.palette.as_ref()?;
        let cmds = palette::filter(&p.query, self.lang);
        let mut list = column![].spacing(1);
        if cmds.is_empty() {
            list = list.push(text(self.tr(S::NoResults)).size(13).color(tk.text_dim));
        }
        for (i, c) in cmds.iter().take(10).enumerate() {
            list = list.push(
                button(
                    row![
                        text(c.label(self.lang)).size(13.5).width(Length::Fill),
                        text(c.shortcut()).size(11.5).color(tk.text_dim),
                    ]
                    .align_y(Alignment::Center),
                )
                .style(ui::flat(tk, i == p.selected))
                .padding([5, 10])
                .width(Length::Fill)
                .on_press(Message::Run(*c)),
            );
        }
        let panel = container(
            column![
                text_input(self.tr(S::PaletteHint), &p.query)
                    .id(PALETTE_ID)
                    .on_input(Message::PaletteQuery)
                    .on_submit(Message::PaletteRun)
                    .size(14)
                    .padding(8)
                    .style(ui::input(tk)),
                list,
            ]
            .spacing(8),
        )
        .padding(10)
        .width(Length::Fixed(520.0))
        .style(ui::sheet(tk));
        Some(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .padding(iced::Padding::ZERO.top(70))
                .into(),
        )
    }

    // ------------------------------------------------------------------ menús

    fn cmd_entry(&self, c: Cmd, enabled: bool) -> Entry {
        Entry::new(
            c.label(self.lang),
            c.shortcut(),
            enabled.then_some(Message::Run(c)),
        )
    }

    fn has_selection(&self) -> bool {
        self.sel.is_some_and(|s| !s.is_empty()) || self.editor_selection().is_some()
    }

    fn menu_entries(&self, id: MenuId) -> Vec<Entry> {
        let editing = self.editing();
        let c = |cmd: Cmd| self.cmd_entry(cmd, true);
        let e = |cmd: Cmd| self.cmd_entry(cmd, editing);
        match id {
            MenuId::File => vec![
                Entry::new(
                    self.tr(S::NewDocument),
                    Cmd::NewTab.shortcut(),
                    Some(Message::NewTab),
                ),
                c(Cmd::Open),
                c(Cmd::OpenFolder),
                Entry::Sep,
                c(Cmd::Save),
                c(Cmd::SaveAs),
                Entry::Sep,
                c(Cmd::ExportHtml),
                c(Cmd::ExportPdf),
                Entry::Sep,
                c(Cmd::CloseTab),
                Entry::new(
                    self.tr(S::CloseFolder),
                    "",
                    self.session
                        .workspace
                        .is_some()
                        .then_some(Message::CloseFolder),
                ),
                Entry::Sep,
                c(Cmd::Quit),
            ],
            MenuId::Edit => vec![
                e(Cmd::Undo),
                e(Cmd::Redo),
                Entry::Sep,
                self.cmd_entry(Cmd::Cut, self.editor_selection().is_some()),
                self.cmd_entry(Cmd::Copy, self.has_selection()),
                self.cmd_entry(Cmd::CopyMarkdown, self.sel.is_some_and(|s| !s.is_empty())),
                c(Cmd::Paste),
                c(Cmd::SelectAll),
                Entry::Sep,
                c(Cmd::Find),
                Entry::new(
                    self.tr(S::Palette),
                    keys("Ctrl+P"),
                    Some(Message::OpenPalette),
                ),
                c(Cmd::Settings),
            ],
            MenuId::View => {
                let mode = self.doc().mode;
                let side = self.session.sidebar;
                vec![
                    Entry::new(self.tr(S::Read), "", Some(Message::SetMode(ViewMode::Read)))
                        .checked(mode == ViewMode::Read),
                    Entry::new(self.tr(S::Edit), "", Some(Message::SetMode(ViewMode::Edit)))
                        .checked(mode == ViewMode::Edit),
                    Entry::new(
                        self.tr(S::Split),
                        Cmd::Split.shortcut(),
                        Some(Message::SetMode(ViewMode::Split)),
                    )
                    .checked(mode == ViewMode::Split),
                    Entry::Sep,
                    Entry::new(
                        self.tr(S::Explorer),
                        "",
                        Some(Message::ShowPanel(SidebarPref::Explorer)),
                    )
                    .checked(side == SidebarPref::Explorer),
                    Entry::new(
                        self.tr(S::Contents),
                        Cmd::Toc.shortcut(),
                        Some(Message::ShowPanel(SidebarPref::Outline)),
                    )
                    .checked(side == SidebarPref::Outline),
                    c(Cmd::Sidebar),
                    Entry::Sep,
                    c(Cmd::Theme),
                    c(Cmd::Language),
                    c(Cmd::Focus),
                    Entry::Sep,
                    c(Cmd::ZoomIn),
                    c(Cmd::ZoomOut),
                    c(Cmd::ZoomReset),
                ]
            }
            MenuId::Format => vec![
                e(Cmd::Bold),
                e(Cmd::Italic),
                e(Cmd::Strike),
                e(Cmd::Code),
                e(Cmd::Link),
                Entry::Sep,
                e(Cmd::H1),
                e(Cmd::H2),
                e(Cmd::H3),
                Entry::Sep,
                e(Cmd::Bullet),
                e(Cmd::Numbered),
                e(Cmd::Task),
                e(Cmd::Quote),
                e(Cmd::Table),
                e(Cmd::AlignTable),
                Entry::Sep,
                e(Cmd::PasteImage),
            ],
            MenuId::Help => vec![
                Entry::new(
                    self.tr(S::Palette),
                    keys("Ctrl+P"),
                    Some(Message::OpenPalette),
                ),
                Entry::new(self.tr(S::Repository), "", Some(Message::OpenRepo)),
                Entry::Sep,
                c(Cmd::About),
            ],
        }
    }

    fn context_entries(&self, target: &CtxTarget, can_paste: bool) -> Vec<Entry> {
        let op = |op: EditOp, on: bool| on.then_some(Message::EditOp(op));
        let mut out = Vec::new();
        match target {
            CtxTarget::Preview { link } => {
                if let Some(url) = link {
                    out.push(Entry::new(
                        self.tr(S::OpenLink),
                        "",
                        Some(Message::LinkClicked(url.clone())),
                    ));
                    out.push(Entry::new(
                        self.tr(S::CopyLink),
                        "",
                        Some(Message::CopyLink(url.clone())),
                    ));
                    out.push(Entry::Sep);
                }
                let has = self.sel.is_some_and(|s| !s.is_empty());
                out.extend([
                    Entry::new(self.tr(S::CmdCut), Cmd::Cut.shortcut(), None),
                    Entry::new(
                        self.tr(S::CmdCopy),
                        Cmd::Copy.shortcut(),
                        op(EditOp::Copy, has),
                    ),
                    Entry::new(
                        self.tr(S::CmdCopyMarkdown),
                        Cmd::CopyMarkdown.shortcut(),
                        op(EditOp::CopyMarkdown, has),
                    ),
                    Entry::new(
                        self.tr(S::CmdPaste),
                        Cmd::Paste.shortcut(),
                        op(EditOp::Paste, can_paste),
                    ),
                    Entry::Sep,
                    Entry::new(
                        self.tr(S::CmdSelectAll),
                        Cmd::SelectAll.shortcut(),
                        op(EditOp::SelectAll, true),
                    ),
                    Entry::new(
                        self.tr(S::FindSelection),
                        "",
                        op(EditOp::FindSelection, has),
                    ),
                ]);
            }
            CtxTarget::Editor => {
                let has = self.editor_selection().is_some();
                out.extend([
                    Entry::new(
                        self.tr(S::CmdCut),
                        Cmd::Cut.shortcut(),
                        op(EditOp::Cut, has),
                    ),
                    Entry::new(
                        self.tr(S::CmdCopy),
                        Cmd::Copy.shortcut(),
                        op(EditOp::Copy, has),
                    ),
                    Entry::new(
                        self.tr(S::CmdPaste),
                        Cmd::Paste.shortcut(),
                        op(EditOp::Paste, can_paste),
                    ),
                    Entry::Sep,
                    Entry::new(
                        self.tr(S::CmdSelectAll),
                        Cmd::SelectAll.shortcut(),
                        op(EditOp::SelectAll, true),
                    ),
                    Entry::new(
                        self.tr(S::FindSelection),
                        "",
                        op(EditOp::FindSelection, has),
                    ),
                ]);
            }
        }
        out
    }

    fn menu_panel(&self, entries: Vec<Entry>) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut col = column![];
        for e in entries {
            match e {
                Entry::Item {
                    label,
                    keys,
                    msg,
                    checked,
                } => {
                    let enabled = msg.is_some();
                    let check: Element<'_, Message> = if checked {
                        icons::icon(Icon::Check, 14.0, tk.accent)
                    } else {
                        Space::new().width(14).into()
                    };
                    let keys_color = if enabled {
                        tk.text_dim
                    } else {
                        iced::Color {
                            a: 0.45,
                            ..tk.text_dim
                        }
                    };
                    col = col.push(
                        button(
                            container(
                                row![
                                    check,
                                    text(label)
                                        .size(13)
                                        .width(Length::Fill)
                                        .wrapping(iced::widget::text::Wrapping::None),
                                    text(keys).size(12).color(keys_color),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .center_y(Length::Fill),
                        )
                        .style(ui::menu_item(tk))
                        .padding([0, 8])
                        .height(Length::Fixed(MENU_ITEM_H))
                        .width(Length::Fill)
                        .on_press_maybe(msg),
                    );
                }
                Entry::Sep => {
                    col = col.push(
                        container(rule::horizontal(1).style(ui::line(tk)))
                            .padding([0, 6])
                            .center_y(Length::Fixed(MENU_SEP_H)),
                    );
                }
            }
        }
        opaque(
            container(col)
                .padding(6)
                .width(Length::Fixed(MENU_W))
                .style(ui::menu(tk)),
        )
    }

    /// Menú desplegable o contextual, con la capa que lo cierra al pulsar fuera.
    fn menu_layers(&self) -> Vec<Element<'_, Message>> {
        let closer = |top: f32| -> Element<'_, Message> {
            column![
                Space::new().height(top),
                mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::CloseMenus)
                    .on_right_press(Message::CloseMenus),
            ]
            .into()
        };
        if let Some(c) = &self.ctx {
            let panel = self.menu_panel(self.context_entries(&c.target, c.can_paste));
            return vec![closer(0.0), place_any(panel, c.pos.x, c.pos.y)];
        }
        if let Some(id) = self.menu {
            let mut x = LOGO_W;
            for m in MenuId::ALL {
                if m == id {
                    break;
                }
                x += menu_title_w(self.tr(m.label())) + MENU_GAP;
            }
            let panel = self.menu_panel(self.menu_entries(id));
            return vec![closer(TITLEBAR_H), place_any(panel, x, TITLEBAR_H - 3.0)];
        }
        Vec::new()
    }

    fn about_view(&self) -> Option<Element<'_, Message>> {
        if !self.about {
            return None;
        }
        let tk = self.tokens;
        let panel = container(
            column![
                icons::icon(Icon::Logo, 44.0, tk.accent),
                text("Folio").size(24).font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..theme::UI_FONT
                }),
                text(format!("{} {}", self.tr(S::Version), crate::cli::VERSION))
                    .size(13)
                    .color(tk.text_dim),
                text(self.tr(S::AboutText))
                    .size(13.5)
                    .align_x(Alignment::Center),
                Space::new().height(6),
                row![
                    button(text(self.tr(S::Repository)).size(13))
                        .style(ui::flat(tk, false))
                        .padding([6, 12])
                        .on_press(Message::OpenRepo),
                    button(text(self.tr(S::Close)).size(13))
                        .style(ui::solid(tk))
                        .padding([6, 14])
                        .on_press(Message::ToggleAbout),
                ]
                .spacing(8),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .padding(24)
        .width(Length::Fixed(360.0))
        .style(ui::sheet(tk));
        Some(
            container(opaque(panel))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .padding(iced::Padding::ZERO.top(110))
                .into(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut main = column![];
        if !self.focus {
            main = main.push(self.tabbar());
            main = main.push(self.doc_header());
            if let Some(b) = self.conflict_banner() {
                main = main.push(b);
            }
            if let Some(b) = self.notice_banner() {
                main = main.push(b);
            }
            if let Some(s) = self.search_bar() {
                main = main.push(s);
                main = main.push(rule::horizontal(1).style(ui::line(tk)));
            }
        }
        main = main.push(self.content());
        let mut body = row![];
        if !self.focus {
            body = body.push(self.activity_bar());
            body = body.push(rule::vertical(1).style(ui::line(tk)));
            if let Some(s) = self.sidebar() {
                body = body.push(s);
            }
        }
        body = body.push(main.width(Length::Fill).height(Length::Fill));
        let mut page = column![];
        if !self.focus {
            page = page.push(self.titlebar());
            page = page.push(rule::horizontal(1).style(ui::line(tk)));
        }
        page = page.push(body.height(Length::Fill));
        if !self.focus {
            page = page.push(rule::horizontal(1).style(ui::line(tk)));
            page = page.push(self.statusbar());
        }
        let mut layers: Vec<Element<Message>> = vec![container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(ui::page(tk))
            .into()];
        if let Some(p) = self.settings_view() {
            layers.push(p);
        }
        if let Some(p) = self.palette_view() {
            layers.push(p);
        }
        if let Some(p) = self.about_view() {
            layers.push(p);
        }
        if let Some((msg, _)) = &self.toast {
            layers.push(
                container(
                    container(text(msg.clone()).size(13))
                        .padding([8, 14])
                        .style(ui::menu(tk)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(iced::padding::right(18).bottom(40))
                .into(),
            );
        }
        if !self.focus && !NATIVE_CHROME {
            layers.push(resize_borders());
        }
        layers.extend(self.menu_layers());
        select::tracker(stack(layers), Message::ContextAt).into()
    }
}

/// Abre una URL con el navegador o cliente de correo del sistema.
fn open_external_url(url: &str) {
    #[cfg(target_os = "macos")]
    crate::macos::open_url(url);
    #[cfg(not(target_os = "macos"))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Abre un archivo con la aplicación predeterminada del sistema.
fn open_external_path(p: &Path) {
    #[cfg(target_os = "macos")]
    crate::macos::open_path(p);
    #[cfg(not(target_os = "macos"))]
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
}

/// Recorta un nombre largo para que quepa en la pestaña (añade «…»).
fn shorten(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let keep: String = name.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", keep.trim_end())
}

/// Atajo escrito como en Linux, en la notación de la plataforma.
fn keys(s: &str) -> String {
    if cfg!(target_os = "macos") {
        palette::to_mac(s)
    } else {
        s.to_string()
    }
}

/// Coloca un panel flotante en `(x, y)` sin tapar el resto de la ventana.
fn place_any<'a>(p: Element<'a, Message>, x: f32, y: f32) -> Element<'a, Message> {
    container(p)
        .padding(iced::padding::left(x).top(y))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Ruta abreviada para mostrar: `~` en vez de la carpeta personal y «…» si es larga.
fn shorten_path(p: &Path, max: usize) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let s = match home.as_deref().and_then(|h| p.strip_prefix(h).ok()) {
        Some(rel) if rel.as_os_str().is_empty() => "~".to_string(),
        Some(rel) => format!("~/{}", rel.display()),
        None => p.display().to_string(),
    };
    let n = s.chars().count();
    if n <= max {
        return s;
    }
    let tail: String = s.chars().skip(n - max.saturating_sub(1)).collect();
    format!("…{tail}")
}

/// El número más bajo (desde 1) que no usa ningún «Sin título» abierto.
fn lowest_free(used: impl Iterator<Item = u32>) -> u32 {
    let used: HashSet<u32> = used.collect();
    (1..).find(|n| !used.contains(n)).unwrap_or(1)
}

/// Ancho fijo de cada título de la barra de menús (así se sabe dónde abrir su menú).
fn menu_title_w(label: &str) -> f32 {
    label.chars().count() as f32 * 7.4 + 22.0
}

/// Bordes invisibles para redimensionar la ventana sin decoraciones.
fn resize_borders<'a>() -> Element<'a, Message> {
    use iced::mouse::Interaction as I;
    use window::Direction as D;
    const E: f32 = 5.0;
    const C: f32 = 12.0;
    let zone = |w: Length, h: Length, d: D, i: I| -> Element<'a, Message> {
        mouse_area(Space::new().width(w).height(h))
            .on_press(Message::Resize(d))
            .interaction(i)
            .into()
    };
    let top = row![
        zone(
            Length::Fixed(C),
            Length::Fixed(E),
            D::NorthWest,
            I::ResizingDiagonallyDown
        ),
        zone(
            Length::Fill,
            Length::Fixed(E),
            D::North,
            I::ResizingVertically
        ),
        zone(
            Length::Fixed(C),
            Length::Fixed(E),
            D::NorthEast,
            I::ResizingDiagonallyUp
        ),
    ];
    let mid = row![
        zone(
            Length::Fixed(E),
            Length::Fill,
            D::West,
            I::ResizingHorizontally
        ),
        Space::new().width(Length::Fill).height(Length::Fill),
        zone(
            Length::Fixed(E),
            Length::Fill,
            D::East,
            I::ResizingHorizontally
        ),
    ]
    .height(Length::Fill);
    let bottom = row![
        zone(
            Length::Fixed(C),
            Length::Fixed(E),
            D::SouthWest,
            I::ResizingDiagonallyUp
        ),
        zone(
            Length::Fill,
            Length::Fixed(E),
            D::South,
            I::ResizingVertically
        ),
        zone(
            Length::Fixed(C),
            Length::Fixed(E),
            D::SouthEast,
            I::ResizingDiagonallyDown
        ),
    ];
    column![top, mid, bottom].into()
}

#[cfg(test)]
mod numbering {
    use super::lowest_free;

    #[test]
    fn sin_titulo_reutiliza_el_numero_libre_mas_bajo() {
        // Sin otros «Sin título» abiertos vuelve a ser 1 (los archivos llevan 0).
        assert_eq!(lowest_free([].into_iter()), 1);
        assert_eq!(lowest_free([0, 0].into_iter()), 1);
        assert_eq!(lowest_free([1, 2].into_iter()), 3);
        assert_eq!(lowest_free([2, 3].into_iter()), 1);
        assert_eq!(lowest_free([1, 3].into_iter()), 2);
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::application_id;

    #[test]
    fn application_id_usa_el_id_de_flatpak() {
        assert_eq!(application_id(None), "folio");
        assert_eq!(application_id(Some(String::new())), "folio");
        assert_eq!(
            application_id(Some("io.github.AngelsxRod.Folio".into())),
            "io.github.AngelsxRod.Folio"
        );
    }
}
