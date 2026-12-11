//! Estado, mensajes y vista principal de Folio.

use crate::theme::{self, Mode};
use crate::watcher;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{center, stack, container, markdown, mouse_area, row, scrollable, text, Space};
use iced::{event, window, Element, Event, Length, Subscription, Task, Theme};
use std::path::PathBuf;

pub fn run() -> iced::Result {
    let arg = std::env::args().nth(1).map(PathBuf::from);
    iced::application(move || Folio::new(arg.clone()), Folio::update, Folio::view)
        .title(Folio::title)
        .theme(Folio::theme)
        .subscription(Folio::subscription)
        .window(window::Settings {
            size: iced::Size::new(960.0, 760.0),
            min_size: Some(iced::Size::new(420.0, 320.0)),
            decorations: false,
            ..Default::default()
        })
        .run()
}

struct Folio {
    path: Option<PathBuf>,
    content: markdown::Content,
    error: Option<String>,
    mode: Mode,
    zoom: f32,
}

#[derive(Debug, Clone)]
enum Message {
    OpenDialog,
    Opened(Option<PathBuf>),
    Reload,
    LinkClicked(markdown::Uri),
    Key(Key, Modifiers),
    Dropped(PathBuf),
    Drag,
    Resize(window::Direction),
    Close,
    Minimize,
    ToggleMaximize,
}

struct Viewer;
impl<'a> markdown::Viewer<'a, Message> for Viewer {
    fn on_link_click(url: markdown::Uri) -> Message {
        Message::LinkClicked(url)
    }
}

impl Folio {
    fn new(path: Option<PathBuf>) -> (Self, Task<Message>) {
        let mut s = Folio {
            path: None,
            content: markdown::Content::new(),
            error: None,
            mode: Mode::system(),
            zoom: 1.0,
        };
        if let Some(p) = path {
            s.load(p);
        }
        (s, Task::none())
    }

    fn load(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path) {
            Ok(src) => {
                self.content = markdown::Content::parse(&src);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("No se pudo leer {}: {e}", path.display())),
        }
        self.path = Some(path);
    }

    fn title(&self) -> String {
        match self.path.as_ref().and_then(|p| p.file_name()) {
            Some(n) => format!("{} — Folio", n.to_string_lossy()),
            None => "Folio".into(),
        }
    }

    fn theme(&self) -> Theme {
        self.mode.theme()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::OpenDialog => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Markdown", &["md", "markdown", "mdown"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::Opened,
                );
            }
            Message::Opened(Some(p)) | Message::Dropped(p) => self.load(p),
            Message::Opened(None) => {}
            Message::Reload => {
                if let Some(p) = self.path.clone() {
                    self.load(p);
                }
            }
            Message::LinkClicked(url) => {
                let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            }
            Message::Key(key, mods) if mods.control() => match key.as_ref() {
                Key::Character("o") => return self.update(Message::OpenDialog),
                Key::Character("d") => self.mode = self.mode.toggle(),
                Key::Character("+") | Key::Character("=") => {
                    self.zoom = (self.zoom + 0.1).min(3.0)
                }
                Key::Character("-") => self.zoom = (self.zoom - 0.1).max(0.5),
                Key::Character("0") => self.zoom = 1.0,
                _ => {}
            },
            Message::Key(..) => {}
            Message::Drag => return window::oldest().and_then(window::drag),
            Message::Resize(d) => return window::oldest().and_then(move |id| window::drag_resize(id, d)),
            Message::Close => return window::oldest().and_then(window::close),
            Message::Minimize => {
                return window::oldest().and_then(|id| window::minimize(id, true))
            }
            Message::ToggleMaximize => return window::oldest().and_then(window::toggle_maximize),
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|ev, _status, _id| match ev {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::Key(key, modifiers))
            }
            Event::Window(window::Event::FileDropped(p)) => Some(Message::Dropped(p)),
            _ => None,
        });
        match &self.path {
            Some(p) => Subscription::batch([
                events,
                Subscription::run_with(p.clone(), |p| watcher::watch(p)).map(|_| Message::Reload),
            ]),
            None => events,
        }
    }

    fn titlebar(&self) -> Element<'_, Message> {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Folio".into());
        let btn = |label: &'static str, m: Message| {
            iced::widget::button(text(label).size(13))
                .style(iced::widget::button::text)
                .padding([2, 10])
                .on_press(m)
        };
        let bar = row![
            mouse_area(
                container(text(name).size(13).style(text::secondary))
                    .width(Length::Fill)
                    .padding([6, 14])
            )
            .on_press(Message::Drag)
            .on_double_click(Message::ToggleMaximize),
            btn("—", Message::Minimize),
            btn("▢", Message::ToggleMaximize),
            btn("✕", Message::Close),
        ]
        .align_y(iced::Alignment::Center);
        container(bar).width(Length::Fill).into()
    }

    fn view(&self) -> Element<'_, Message> {
        let body: Element<Message> = if let Some(err) = &self.error {
            center(text(err.clone())).into()
        } else if self.path.is_none() {
            center(
                text("Abre un archivo .md con Ctrl+O o arrástralo aquí")
                    .size(16)
                    .style(text::secondary),
            )
            .into()
        } else {
            let theme = self.mode.theme();
            let settings =
                markdown::Settings::with_text_size(theme::BASE_SIZE * self.zoom, &theme);
            let doc = markdown::view_with(self.content.items(), settings, &Viewer);
            scrollable(
                container(
                    container(doc).max_width(theme::READING_WIDTH * self.zoom.max(1.0)),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([32, 24]),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };
        let main = iced::widget::column![self.titlebar(), Space::new().height(0), body];
        stack![main, resize_borders()].into()
    }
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
        zone(Length::Fixed(C), Length::Fixed(E), D::NorthWest, I::ResizingDiagonallyDown),
        zone(Length::Fill, Length::Fixed(E), D::North, I::ResizingVertically),
        zone(Length::Fixed(C), Length::Fixed(E), D::NorthEast, I::ResizingDiagonallyUp),
    ];
    let mid = row![
        zone(Length::Fixed(E), Length::Fill, D::West, I::ResizingHorizontally),
        Space::new().width(Length::Fill).height(Length::Fill),
        zone(Length::Fixed(E), Length::Fill, D::East, I::ResizingHorizontally),
    ]
    .height(Length::Fill);
    let bottom = row![
        zone(Length::Fixed(C), Length::Fixed(E), D::SouthWest, I::ResizingDiagonallyUp),
        zone(Length::Fill, Length::Fixed(E), D::South, I::ResizingVertically),
        zone(Length::Fixed(C), Length::Fixed(E), D::SouthEast, I::ResizingDiagonallyDown),
    ];
    iced::widget::column![top, mid, bottom].into()
}
