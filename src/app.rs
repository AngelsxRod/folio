//! Estado, mensajes, actualización y vista de Folio.

use crate::clipboard;
use crate::config::{Config, LangPref, ModePref, Session, TabState, ThemePref};
use crate::diagram;
use crate::document::{self, Document, Refreshed, SaveOutcome, ViewMode};
use crate::export;
use crate::files;
use crate::format::{Block, Inline};
use crate::highlight::{self, MdHighlighter};
use crate::i18n::{Lang, S};
use crate::instance;
use crate::palette::{self, Cmd};
use crate::search::{self, Match};
use crate::theme::{self, Mode, Tokens};
use crate::ui;
use crate::watcher;
use iced::futures::StreamExt;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::text_editor::{self, Action, Binding};
use iced::widget::{
    button, center, column, container, markdown, mouse_area, row, rule, scrollable, stack, text,
    text_editor as editor_widget, text_input, Id, Space,
};
use iced::{event, time, window, Alignment, Element, Event, Length, Subscription, Task, Theme};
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
const TOC_WIDTH: f32 = 230.0;

pub fn run() -> iced::Result {
    let args: Vec<PathBuf> = std::env::args()
        .skip(1)
        // macOS antiguos pasan `-psn_…` al abrir desde Finder.
        .filter(|a| !a.starts_with("-psn_"))
        .map(PathBuf::from)
        .collect();
    // Instancia única: si ya hay una abierta, le pasamos los archivos y salimos.
    let sock = instance::socket_path();
    if instance::forward(&sock, &args) {
        return Ok(());
    }
    if let Some(l) = instance::bind(&sock) {
        instance::install(l);
    }
    #[cfg(target_os = "macos")]
    crate::macos::install();
    let mut app = iced::application(move || Folio::new(args.clone()), Folio::update, Folio::view)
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

struct Folio {
    docs: Vec<Document>,
    active: usize,
    next_id: u64,
    untitled_n: u32,
    cfg: Config,
    lang: Lang,
    session: Session,
    store: PathBuf,
    mode: Mode,
    tokens: Tokens,
    tween: Option<Tween>,
    ed_w: f32,
    pv_w: f32,
    show_toc: bool,
    focus: bool,
    search: Option<SearchState>,
    palette: Option<PaletteState>,
    settings: bool,
    toast: Option<(String, Instant)>,
    confirm_close: Option<u64>,
    confirm_quit: bool,
    mmdc: bool,
    rendering: HashSet<String>,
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
    Key(Key, Modifiers),
    Dropped(PathBuf),
    Incoming(Vec<PathBuf>),
    /// Menús nativos y archivos abiertos desde Finder.
    #[cfg(target_os = "macos")]
    Mac(crate::macos::Event),
}

struct Viewer {
    base: Option<PathBuf>,
    tokens: Tokens,
}

impl<'a> markdown::Viewer<'a, Message> for Viewer {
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
        let tk = self.tokens;
        let size = match level {
            H::H1 => settings.h1_size,
            H::H2 => settings.h2_size,
            H::H3 => settings.h3_size,
            H::H4 => settings.h4_size,
            H::H5 => settings.h5_size,
            H::H6 => settings.h6_size,
        };
        let bold = iced::Font {
            weight: iced::font::Weight::Bold,
            ..theme::UI_FONT
        };
        let mut style = settings.style;
        style.font = bold;
        let title = iced::widget::rich_text(content.spans(style))
            .on_link_click(<Self as markdown::Viewer<'a, Message>>::on_link_click)
            .size(size)
            .font(bold)
            .line_height(iced::widget::text::LineHeight::Relative(1.25));
        let mut col = column![title].spacing(size.0 * 0.35);
        if matches!(level, H::H1 | H::H2) {
            col = col.push(rule::horizontal(1).style(ui::line(tk)));
        }
        let top = if index > 0 { size.0 * 0.8 } else { 0.0 };
        container(col).padding(iced::padding::top(top)).into()
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        content: &markdown::Text,
    ) -> Element<'a, Message> {
        iced::widget::rich_text(content.spans(settings.style))
            .size(settings.text_size)
            .line_height(iced::widget::text::LineHeight::Relative(1.6))
            .on_link_click(<Self as markdown::Viewer<'a, Message>>::on_link_click)
            .into()
    }

    fn rule(&self, _settings: markdown::Settings) -> Element<'a, Message> {
        container(rule::horizontal(1).style(ui::line(self.tokens)))
            .padding([6, 0])
            .into()
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        _language: Option<&'a str>,
        _code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let size = settings.code_size;
        container(
            scrollable(
                container(column(lines.iter().map(|line| {
                    iced::widget::rich_text(line.spans(settings.style))
                        .on_link_click(<Self as markdown::Viewer<'a, Message>>::on_link_click)
                        .font(settings.style.code_block_font)
                        .size(size)
                        .into()
                })))
                .padding(size),
            )
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::default()
                    .width(size / 2)
                    .scroller_width(size / 2),
            )),
        )
        .width(Length::Fill)
        .padding(size / 4)
        .style(ui::code_box(self.tokens))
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
            None => container(
                iced::widget::rich_text(alt.spans(settings.style))
                    .on_link_click(<Self as markdown::Viewer<'a, Message>>::on_link_click),
            )
            .padding(settings.spacing.0)
            .style(ui::code_box(self.tokens))
            .into(),
        }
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
    fn new(args: Vec<PathBuf>) -> (Self, Task<Message>) {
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
            untitled_n: 0,
            lang: Lang::resolve(cfg.language),
            cfg,
            session,
            store,
            mode,
            tokens: mode.tokens(),
            tween: None,
            ed_w: 0.0,
            pv_w: 1.0,
            show_toc: false,
            focus: false,
            search: None,
            palette: None,
            settings: false,
            toast: None,
            confirm_close: None,
            confirm_quit: false,
            mmdc: false,
            rendering: HashSet::new(),
        };
        #[cfg(target_os = "macos")]
        crate::macos::set_lang(s.lang);
        let default_mode = pref_to_mode(s.cfg.default_mode);
        for p in args {
            s.open_doc(p, default_mode);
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
        (
            s,
            Task::perform(async { diagram::mmdc_available() }, Message::MmdcChecked),
        )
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
        self.untitled_n += 1;
        let id = self.new_id();
        self.docs
            .push(Document::untitled(id, self.untitled_n, mode));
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
        };
        self.update(m)
    }

    /// Edición solo tiene sentido si el editor es visible.
    fn editing(&self) -> bool {
        self.doc().mode.shows_editor()
    }

    fn on_edit_done(&mut self) -> Task<Message> {
        if self.search.is_some() {
            self.recompute_search();
        }
        self.sync_preview()
    }

    fn on_key(&mut self, key: Key, mods: Modifiers) -> Task<Message> {
        if matches!(key, Key::Named(Named::Escape)) {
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
        let m = match (ch.as_str(), shift) {
            ("o", false) => Message::OpenDialog,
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
            Message::ToggleToc => self.show_toc = !self.show_toc,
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
            Message::Incoming(paths) => {
                let m = pref_to_mode(self.cfg.default_mode);
                for p in paths {
                    self.open_doc(p, m);
                }
                self.snap_layout();
                self.save_session();
                return Task::batch([
                    self.after_navigation(),
                    self.request_diagrams(),
                    window::oldest().and_then(|id| {
                        Task::batch([window::minimize(id, false), window::gain_focus(id)])
                    }),
                ]);
            }
            #[cfg(target_os = "macos")]
            Message::Mac(ev) => {
                use crate::macos::{Action, Event as MacEvent};
                return match ev {
                    MacEvent::Open(paths) => self.update(Message::Incoming(paths)),
                    MacEvent::Menu(Action::Cmd(c)) => self.run_cmd(c),
                    MacEvent::Menu(Action::Quit) => self.try_quit(),
                    MacEvent::Menu(Action::NextTab) => self.update(Message::CycleTab(1)),
                    MacEvent::Menu(Action::PrevTab) => self.update(Message::CycleTab(-1)),
                };
            }
            Message::LinkClicked(url) => return self.open_link(&url),
            Message::Key(key, mods) => return self.on_key(key, mods),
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
        let events = event::listen_with(|ev, _status, _id| match ev {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::Key(key, modifiers))
            }
            Event::Window(window::Event::FileDropped(p)) => Some(Message::Dropped(p)),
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
        if NATIVE_CHROME {
            // Los semáforos los pone macOS encima; el título va centrado, como en el sistema.
            let title = container(text(name).size(12.5).color(tk.text_dim))
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .padding(
                    iced::Padding::new(7.0)
                        .left(TRAFFIC_LIGHTS)
                        .right(TRAFFIC_LIGHTS),
                );
            return container(drag(title.into()))
                .width(Length::Fill)
                .style(ui::bar(tk))
                .into();
        }
        let btn = |label: &'static str, m: Message| {
            button(text(label).size(13))
                .style(ui::flat(tk, false))
                .padding([3, 12])
                .on_press(m)
        };
        let bar = row![
            drag(
                container(text(name).size(12.5).color(tk.text_dim))
                    .width(Length::Fill)
                    .padding([7, 14])
                    .into()
            ),
            btn("—", Message::Minimize),
            btn("▢", Message::ToggleMaximize),
            btn("✕", Message::Close),
        ]
        .align_y(Alignment::Center);
        container(bar).width(Length::Fill).style(ui::bar(tk)).into()
    }

    fn tabbar(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut tabs = row![].spacing(2).align_y(Alignment::End);
        for (i, d) in self.docs.iter().enumerate() {
            let active = i == self.active;
            let mark = if d.conflict.is_some() {
                "⚠ "
            } else if d.dirty {
                "● "
            } else {
                ""
            };
            let label = format!("{mark}{}", shorten(&self.tab_title(d), 17));
            let tab = row![
                button(text(label).size(13).wrapping(text::Wrapping::None))
                    .style(ui::flat(tk, false))
                    .padding([5, 10])
                    .width(Length::Fixed(150.0))
                    .on_press(Message::SelectTab(i)),
                button(text("×").size(14))
                    .style(ui::flat(tk, false))
                    .padding([2, 6])
                    .on_press(Message::CloseTab(i)),
            ]
            .align_y(Alignment::Center);
            tabs = tabs.push(
                container(tab)
                    .padding([2, 4])
                    .style(ui::tab_box(tk, active)),
            );
        }
        let tabs = scrollable(tabs).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ));
        let mode = self.doc().mode;
        let seg = |label: &'static str, m: ViewMode| {
            button(text(label).size(12.5))
                .style(ui::flat(tk, mode == m))
                .padding([3, 10])
                .on_press(Message::SetMode(m))
        };
        let right = row![
            seg(self.tr(S::Read), ViewMode::Read),
            seg(self.tr(S::Edit), ViewMode::Edit),
            seg(self.tr(S::Split), ViewMode::Split),
            Space::new().width(6),
            button(text("⚙").size(14))
                .style(ui::flat(tk, self.settings))
                .padding([2, 8])
                .on_press(Message::ToggleSettings),
            button(text("☰").size(14))
                .style(ui::flat(tk, self.show_toc))
                .padding([2, 8])
                .on_press(Message::ToggleToc),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        container(
            row![
                tabs.width(Length::Fill),
                button(text("+").size(16))
                    .style(ui::flat(tk, false))
                    .padding([1, 9])
                    .on_press(Message::NewTab),
                right,
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .padding([4, 8]),
        )
        .style(ui::bar(tk))
        .width(Length::Fill)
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
        .style(ui::bar(tk))
        .into()
    }

    fn toc_panel(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let d = self.doc();
        let mut col = column![text(self.tr(S::Contents)).size(12).color(tk.text_dim)]
            .spacing(2)
            .padding([10, 8]);
        let min = d.toc.iter().map(|h| h.level).min().unwrap_or(1);
        for h in &d.toc {
            let indent = (h.level - min) as f32 * 12.0;
            col = col.push(
                button(row![
                    Space::new().width(indent),
                    text(h.title.clone())
                        .size(13)
                        .wrapping(text::Wrapping::None)
                ])
                .style(ui::flat(tk, false))
                .padding([3, 8])
                .width(Length::Fill)
                .on_press(Message::TocClick(h.line)),
            );
        }
        row![
            container(scrollable(col))
                .width(Length::Fixed(TOC_WIDTH))
                .height(Length::Fill)
                .style(ui::bar(tk)),
            rule::vertical(1).style(ui::line(tk)),
        ]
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
            .padding([18, 22])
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
        ed.into()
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
        settings.h1_size = (base * 2.0).into();
        settings.h2_size = (base * 1.55).into();
        settings.h3_size = (base * 1.28).into();
        settings.h4_size = (base * 1.1).into();
        settings.h5_size = base.into();
        settings.h6_size = base.into();
        settings.code_size = (base * 0.84).into();
        settings.spacing = (base * 1.0).into();
        let viewer = Viewer {
            base: d
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(Path::to_path_buf),
            tokens: tk,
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
        scrollable(
            container(container(col).max_width(self.cfg.reading_width * zoom.max(1.0)))
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([28, 28]),
        )
        .id(PREVIEW_ID)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn welcome(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut col = column![
            text("Folio").size(34).color(tk.text),
            text(self.tr(S::Welcome)).size(15).color(tk.text_dim),
        ]
        .spacing(10)
        .align_x(Alignment::Center);
        col = col.push(Space::new().height(14));
        col = col.push(text(self.tr(S::Recent)).size(12).color(tk.text_dim));
        if self.session.recents.is_empty() {
            col = col.push(text(self.tr(S::NoRecent)).size(13).color(tk.text_dim));
        }
        for p in self.session.recents.iter().filter(|p| p.exists()).take(8) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            col = col.push(
                button(text(name).size(13.5))
                    .style(ui::flat(tk, false))
                    .padding([3, 12])
                    .on_press(Message::OpenPath(p.clone())),
            );
        }
        center(col).into()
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
        .style(ui::panel(tk));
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
        .style(ui::panel(tk));
        Some(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .padding(iced::Padding::ZERO.top(70))
                .into(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let tk = self.tokens;
        let mut page = column![];
        if !self.focus {
            page = page.push(self.titlebar());
            page = page.push(self.tabbar());
            page = page.push(rule::horizontal(1).style(ui::line(tk)));
            if let Some(b) = self.conflict_banner() {
                page = page.push(b);
            }
            if let Some(b) = self.notice_banner() {
                page = page.push(b);
            }
            if let Some(s) = self.search_bar() {
                page = page.push(s);
                page = page.push(rule::horizontal(1).style(ui::line(tk)));
            }
        }
        let mut body = row![];
        if self.show_toc && !self.focus {
            body = body.push(self.toc_panel());
        }
        body = body.push(self.content());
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
        if let Some((msg, _)) = &self.toast {
            layers.push(
                container(
                    container(text(msg.clone()).size(13))
                        .padding([8, 14])
                        .style(ui::panel(tk)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(18)
                .into(),
            );
        }
        if !self.focus && !NATIVE_CHROME {
            layers.push(resize_borders());
        }
        stack(layers).into()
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
