//! Texto seleccionable para la vista de lectura.
//!
//! El widget Markdown de iced dibuja el texto con `rich_text`, que no deja seleccionar.
//! Aquí cada bloque (párrafo, título, celda, bloque de código) es un [`SelText`]: dibuja
//! igual que `rich_text` y además informa de dónde se pulsa y se arrastra. La selección
//! vive en la aplicación como un par de posiciones `(bloque, byte)`; cada vista registra
//! sus bloques en orden de documento para poder copiar el texto que abarca.

use iced::advanced::graphics::text::{cosmic_text, Paragraph as GParagraph};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self as atext, Paragraph as _, Span};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::markdown::Uri;
use iced::widget::text::{LineHeight, Wrapping};
use iced::{
    alignment, keyboard, mouse, Color, Element, Event, Font, Length, Pixels, Point, Rectangle,
    Size, Theme, Vector,
};
use std::sync::Arc;

/// Posición en la vista de lectura: (índice de bloque, byte dentro de su texto).
pub type Pos = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
    pub dragging: bool,
}

impl Selection {
    pub fn at(p: Pos) -> Self {
        Selection {
            anchor: p,
            focus: p,
            dragging: true,
        }
    }

    pub fn ordered(&self) -> (Pos, Pos) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// Parte seleccionada del bloque `block`, cuyo texto mide `len` bytes.
    pub fn range_for(&self, block: usize, len: usize) -> Option<(usize, usize)> {
        let (a, b) = self.ordered();
        if block < a.0 || block > b.0 || self.is_empty() {
            return None;
        }
        let from = if block == a.0 { a.1.min(len) } else { 0 };
        let to = if block == b.0 { b.1.min(len) } else { len };
        (from < to || (from == to && block != a.0 && block != b.0)).then_some((from, to))
    }
}

/// Cómo se une un bloque con el anterior al copiar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joiner {
    /// Párrafo nuevo (línea en blanco).
    Para,
    /// Línea nueva (elementos de lista, filas de tabla).
    Line,
    /// Tabulador (celdas de la misma fila).
    Tab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Text,
    Heading(u8),
    Code(Option<String>),
}

/// Un bloque de texto de la vista de lectura, tal como se dibujó.
#[derive(Debug, Clone)]
pub struct Block {
    pub spans: Arc<[Span<'static, Uri>]>,
    pub kind: Kind,
    pub joiner: Joiner,
    /// Prefijo Markdown de la primera línea («- », «> », «1. »…).
    pub prefix: String,
}

impl Block {
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_ref()).collect()
    }
}

pub fn text_len(spans: &[Span<'static, Uri>]) -> usize {
    spans.iter().map(|s| s.text.len()).sum()
}

fn joiner_str(j: Joiner) -> &'static str {
    match j {
        Joiner::Para => "\n\n",
        Joiner::Line => "\n",
        Joiner::Tab => "\t",
    }
}

fn floor_char(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Recorre los trozos seleccionados: (bloque, desde, hasta).
fn pieces<'b>(
    blocks: &'b [Block],
    sel: &Selection,
) -> impl Iterator<Item = (&'b Block, String, usize, usize)> + 'b {
    let (a, b) = sel.ordered();
    let sel = *sel;
    let end = b.0.min(blocks.len().saturating_sub(1));
    blocks
        .iter()
        .enumerate()
        .skip(a.0)
        .take((end + 1).saturating_sub(a.0))
        .filter_map(move |(i, bl)| {
            let text = bl.text();
            let (f, t) = sel.range_for(i, text.len())?;
            let (f, t) = (floor_char(&text, f), floor_char(&text, t));
            Some((bl, text, f, t))
        })
}

/// Texto plano de la selección.
pub fn plain(blocks: &[Block], sel: &Selection) -> String {
    let mut out = String::new();
    for (n, (bl, text, f, t)) in pieces(blocks, sel).enumerate() {
        if n > 0 {
            out.push_str(joiner_str(bl.joiner));
        }
        out.push_str(&text[f..t]);
    }
    out
}

/// La selección como Markdown: conserva títulos, listas, negritas, enlaces y código.
pub fn markdown(blocks: &[Block], sel: &Selection) -> String {
    let mut out = String::new();
    for (n, (bl, text, f, t)) in pieces(blocks, sel).enumerate() {
        if n > 0 {
            out.push_str(joiner_str(bl.joiner));
        }
        match &bl.kind {
            Kind::Code(lang) => {
                out.push_str("```");
                out.push_str(lang.as_deref().unwrap_or(""));
                out.push('\n');
                out.push_str(&text[f..t]);
                out.push_str("\n```");
            }
            Kind::Heading(level) => {
                if f == 0 {
                    out.push_str(&"#".repeat(*level as usize));
                    out.push(' ');
                }
                out.push_str(&inline_md(&bl.spans, f, t, false));
            }
            Kind::Text => {
                if f == 0 {
                    out.push_str(&bl.prefix);
                }
                out.push_str(&inline_md(&bl.spans, f, t, true));
            }
        }
    }
    out
}

/// Reconstruye las marcas Markdown de los trozos de `spans` entre `from` y `to`.
fn inline_md(spans: &[Span<'static, Uri>], from: usize, to: usize, bold: bool) -> String {
    let mut out = String::new();
    let mut pos = 0;
    for s in spans {
        let len = s.text.len();
        let (a, b) = (from.max(pos), to.min(pos + len));
        pos += len;
        if a >= b {
            continue;
        }
        let piece =
            &s.text[floor_char(&s.text, a - (pos - len))..floor_char(&s.text, b - (pos - len))];
        if piece.trim().is_empty() {
            out.push_str(piece);
            continue;
        }
        let font = s.font.unwrap_or_default();
        let is_code = s.highlight.is_some();
        let mut wrapped = if is_code {
            format!("`{piece}`")
        } else {
            let mut m = String::new();
            if bold && font.weight == iced::font::Weight::Bold {
                m.push_str("**");
            }
            if font.style == iced::font::Style::Italic {
                m.push('*');
            }
            if s.strikethrough {
                m.push_str("~~");
            }
            let close: String = m.chars().rev().collect();
            format!("{m}{piece}{close}")
        };
        if let Some(url) = &s.link {
            wrapped = format!("[{wrapped}]({url})");
        }
        out.push_str(&wrapped);
    }
    out
}

/// Límites de la palabra que contiene `off`.
pub fn word_at(text: &str, off: usize) -> (usize, usize) {
    let off = floor_char(text, off);
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '-' || c == '\'';
    let start = text[..off]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map(|(i, _)| i)
        .unwrap_or(off);
    let end = text[off..]
        .char_indices()
        .find(|(_, c)| !is_word(*c))
        .map(|(i, _)| off + i)
        .unwrap_or(text.len());
    if start == end {
        // Sobre un espacio o un signo: se selecciona ese carácter.
        let next = text[off..].chars().next().map(char::len_utf8).unwrap_or(0);
        return (off, off + next);
    }
    (start, end)
}

/// Lo que el widget comunica a la aplicación.
#[derive(Debug, Clone)]
pub enum SelEvent {
    Press {
        block: usize,
        offset: usize,
        clicks: u8,
        extend: bool,
    },
    Drag {
        block: usize,
        offset: usize,
    },
    Context {
        link: Option<Uri>,
    },
}

/// Texto enriquecido que se puede seleccionar.
pub struct SelText<Message> {
    spans: Arc<[Span<'static, Uri>]>,
    size: Pixels,
    line_height: LineHeight,
    font: Font,
    width: Length,
    wrapping: Wrapping,
    color: Option<Color>,
    block: usize,
    selection: Option<(usize, usize)>,
    sel_color: Color,
    dragging: bool,
    on_link: fn(Uri) -> Message,
    on_event: fn(SelEvent) -> Message,
}

impl<Message> SelText<Message> {
    pub fn new(
        spans: Arc<[Span<'static, Uri>]>,
        block: usize,
        on_link: fn(Uri) -> Message,
        on_event: fn(SelEvent) -> Message,
    ) -> Self {
        SelText {
            spans,
            size: Pixels(16.0),
            line_height: LineHeight::default(),
            font: Font::default(),
            width: Length::Fill,
            wrapping: Wrapping::default(),
            color: None,
            block,
            selection: None,
            sel_color: Color::from_rgba(0.2, 0.5, 1.0, 0.25),
            dragging: false,
            on_link,
            on_event,
        }
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }

    pub fn line_height(mut self, lh: impl Into<LineHeight>) -> Self {
        self.line_height = lh.into();
        self
    }

    pub fn font(mut self, font: Font) -> Self {
        self.font = font;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn wrapping(mut self, w: Wrapping) -> Self {
        self.wrapping = w;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    pub fn selection(
        mut self,
        range: Option<(usize, usize)>,
        color: Color,
        dragging: bool,
    ) -> Self {
        self.selection = range;
        self.sel_color = color;
        self.dragging = dragging;
        self
    }
}

struct State {
    spans: Vec<Span<'static, Uri>>,
    paragraph: GParagraph,
    line_starts: Vec<usize>,
    len: usize,
    hovered_link: Option<usize>,
    pressed_link: Option<usize>,
    press: Option<Point>,
    moved: bool,
    last_click: Option<iced::advanced::mouse::Click>,
    mods: keyboard::Modifiers,
    last_drag: Option<usize>,
}

impl State {
    fn reindex(&mut self) {
        self.line_starts = vec![0];
        let mut off = 0;
        for s in &self.spans {
            for (i, c) in s.text.char_indices() {
                if c == '\n' {
                    self.line_starts.push(off + i + 1);
                }
            }
            off += s.text.len();
        }
        self.len = off;
    }

    fn to_cursor(&self, off: usize) -> cosmic_text::Cursor {
        let off = off.min(self.len);
        let line = self.line_starts.partition_point(|s| *s <= off).max(1) - 1;
        cosmic_text::Cursor::new(line, off - self.line_starts[line])
    }

    fn offset_of(&self, c: cosmic_text::Cursor) -> usize {
        let start = self.line_starts.get(c.line).copied().unwrap_or(self.len);
        (start + c.index).min(self.len)
    }

    /// Byte del texto bajo `p` (relativo al widget), acotando el punto a sus límites.
    fn hit(&self, p: Point, size: Size) -> usize {
        let x = p.x.clamp(0.0, size.width.max(0.0));
        let y = p.y.clamp(0.0, (size.height - 0.5).max(0.0));
        if p.y >= size.height {
            return self.len;
        }
        match self.paragraph.buffer().hit(x, y) {
            Some(c) => self.offset_of(c),
            None => {
                if p.y <= 0.0 {
                    0
                } else {
                    self.len
                }
            }
        }
    }
}

impl<Message: Clone> Widget<Message, Theme, iced::Renderer> for SelText<Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            spans: Vec::new(),
            paragraph: GParagraph::default(),
            line_starts: vec![0],
            len: 0,
            hovered_link: None,
            pressed_link: None,
            press: None,
            moved: false,
            last_click: None,
            mods: keyboard::Modifiers::default(),
            last_drag: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: Length::Shrink,
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let spans: &[Span<'static, Uri>] = &self.spans;
        let (size, line_height, font, wrapping) =
            (self.size, self.line_height, self.font, self.wrapping);
        layout::sized(limits, self.width, Length::Shrink, |limits| {
            let bounds = limits.max();
            let text = || atext::Text {
                content: spans,
                bounds,
                size,
                line_height,
                font,
                align_x: atext::Alignment::Default,
                align_y: alignment::Vertical::Top,
                shaping: atext::Shaping::Advanced,
                wrapping,
            };
            if state.spans.as_slice() != spans {
                state.paragraph = GParagraph::with_spans(text());
                state.spans = spans.to_vec();
                state.reindex();
            } else {
                match state.paragraph.compare(atext::Text {
                    content: (),
                    bounds,
                    size,
                    line_height,
                    font,
                    align_x: atext::Alignment::Default,
                    align_y: alignment::Vertical::Top,
                    shaping: atext::Shaping::Advanced,
                    wrapping,
                }) {
                    atext::Difference::None => {}
                    atext::Difference::Bounds => state.paragraph.resize(bounds),
                    atext::Difference::Shape => {
                        state.paragraph = GParagraph::with_spans(text());
                    }
                }
            }
            state.paragraph.min_bounds()
        })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let translation = layout.position() - Point::ORIGIN;

        // Fondos de código en línea y subrayados (como `rich_text`).
        for (index, span) in self.spans.iter().enumerate() {
            let hovered = state.hovered_link == Some(index);
            if span.highlight.is_none() && !span.underline && !span.strikethrough && !hovered {
                continue;
            }
            let regions = state.paragraph.span_bounds(index);
            if let Some(h) = span.highlight {
                for b in &regions {
                    let b = Rectangle::new(
                        b.position() - Vector::new(span.padding.left, span.padding.top),
                        b.size() + Size::new(span.padding.x(), span.padding.y()),
                    );
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: b + translation,
                            border: h.border,
                            ..Default::default()
                        },
                        h.background,
                    );
                }
            }
            if span.underline || span.strikethrough || hovered {
                let size = span.size.unwrap_or(self.size);
                let lh = span
                    .line_height
                    .unwrap_or(self.line_height)
                    .to_absolute(size);
                let color = span.color.or(self.color).unwrap_or(defaults.text_color);
                let baseline = translation + Vector::new(0.0, size.0 + (lh.0 - size.0) / 2.0);
                for b in &regions {
                    if span.underline || hovered {
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle::new(
                                    b.position() + baseline - Vector::new(0.0, size.0 * 0.08),
                                    Size::new(b.width, 1.0),
                                ),
                                ..Default::default()
                            },
                            color,
                        );
                    }
                    if span.strikethrough {
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle::new(
                                    b.position() + baseline - Vector::new(0.0, size.0 / 2.0),
                                    Size::new(b.width, 1.0),
                                ),
                                ..Default::default()
                            },
                            color,
                        );
                    }
                }
            }
        }

        // Selección.
        if let Some((a, b)) = self.selection.filter(|(a, b)| a < b || state.len == 0) {
            let (ca, cb) = (state.to_cursor(a), state.to_cursor(b));
            for run in state.paragraph.buffer().layout_runs() {
                let line_sel = run.line_i >= ca.line && run.line_i <= cb.line;
                let hl = run.highlight(ca, cb);
                let (x, w) = match hl {
                    Some((x, w)) if w > 0.0 => (x, w),
                    // Línea vacía dentro de la selección: se marca un poco.
                    _ if line_sel && run.glyphs.is_empty() => (0.0, 5.0),
                    _ => continue,
                };
                // Si la selección sigue en la línea siguiente, se marca el salto.
                let extra = if cb.line > run.line_i && x + w >= run.line_w - 0.5 {
                    4.0
                } else {
                    0.0
                };
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(
                            Point::new(bounds.x + x, bounds.y + run.line_top),
                            Size::new(w + extra, run.line_height),
                        ),
                        ..Default::default()
                    },
                    self.sel_color,
                );
            }
        }

        iced::advanced::widget::text::draw(
            renderer,
            defaults,
            bounds,
            &state.paragraph,
            iced::widget::text::Style { color: self.color },
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let inside = cursor.position_in(bounds);

        let was = state.hovered_link;
        state.hovered_link = inside.and_then(|p| {
            let i = state.paragraph.hit_span(p)?;
            self.spans.get(i)?.link.as_ref().map(|_| i)
        });
        if was != state.hovered_link {
            shell.request_redraw();
        }

        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.mods = *m,
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(start) = state.press {
                    if start.distance(*position) > 4.0 {
                        state.moved = true;
                    }
                }
                if self.dragging {
                    if let Some(p) = inside {
                        let off = state.hit(p, bounds.size());
                        if state.last_drag != Some(off) {
                            state.last_drag = Some(off);
                            shell.publish((self.on_event)(SelEvent::Drag {
                                block: self.block,
                                offset: off,
                            }));
                        }
                    }
                } else {
                    state.last_drag = None;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = inside else {
                    return;
                };
                let abs = cursor.position().unwrap_or_default();
                let click =
                    iced::advanced::mouse::Click::new(abs, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                let clicks = match click.kind() {
                    iced::advanced::mouse::click::Kind::Single => 1,
                    iced::advanced::mouse::click::Kind::Double => 2,
                    iced::advanced::mouse::click::Kind::Triple => 3,
                };
                let offset = state.hit(p, bounds.size());
                state.pressed_link = state.hovered_link;
                state.press = Some(abs);
                state.moved = false;
                state.last_drag = Some(offset);
                shell.publish((self.on_event)(SelEvent::Press {
                    block: self.block,
                    offset,
                    clicks,
                    extend: state.mods.shift(),
                }));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(span) = state.pressed_link.take() {
                    if !state.moved && state.hovered_link == Some(span) {
                        if let Some(link) = self.spans.get(span).and_then(|s| s.link.clone()) {
                            shell.publish((self.on_link)(link));
                        }
                    }
                }
                state.press = None;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if inside.is_none() {
                    return;
                }
                let link = state
                    .hovered_link
                    .and_then(|i| self.spans.get(i))
                    .and_then(|s| s.link.clone());
                shell.publish((self.on_event)(SelEvent::Context { link }));
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.hovered_link.is_some() {
            mouse::Interaction::Pointer
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: Clone + 'a> From<SelText<Message>> for Element<'a, Message> {
    fn from(w: SelText<Message>) -> Self {
        Element::new(w)
    }
}

/// Envuelve la ventana entera para saber dónde se pulsa con el botón derecho (en
/// coordenadas de ventana) y abrir ahí el menú contextual. No captura el evento: deja
/// que el contenido lo procese primero y después publica la posición.
pub struct Tracker<'a, Message> {
    content: Element<'a, Message>,
    on_right: fn(Point, Size) -> Message,
}

pub fn tracker<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    on_right: fn(Point, Size) -> Message,
) -> Tracker<'a, Message> {
    Tracker {
        content: content.into(),
        on_right,
    }
}

impl<Message: Clone> Widget<Message, Theme, iced::Renderer> for Tracker<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) = event {
            if let Some(p) = cursor.position() {
                shell.publish((self.on_right)(p, layout.bounds().size()));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Tracker<'a, Message>> for Element<'a, Message> {
    fn from(w: Tracker<'a, Message>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(parts: &[(&str, bool)], kind: Kind, joiner: Joiner, prefix: &str) -> Block {
        let spans: Vec<Span<'static, Uri>> = parts
            .iter()
            .map(|(t, bold)| {
                let mut s = Span::new(t.to_string());
                if *bold {
                    s = s.font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::default()
                    });
                }
                s
            })
            .collect();
        Block {
            spans: spans.into(),
            kind,
            joiner,
            prefix: prefix.into(),
        }
    }

    fn sample() -> Vec<Block> {
        vec![
            block(&[("Título", true)], Kind::Heading(1), Joiner::Para, ""),
            block(
                &[("Hola ", false), ("mundo", true), (" feliz", false)],
                Kind::Text,
                Joiner::Para,
                "",
            ),
            block(&[("uno", false)], Kind::Text, Joiner::Para, "- "),
            block(&[("dos", false)], Kind::Text, Joiner::Line, "- "),
            block(
                &[("let x = 1;\nlet y = 2;", false)],
                Kind::Code(Some("rust".into())),
                Joiner::Para,
                "",
            ),
        ]
    }

    #[test]
    fn rango_por_bloque() {
        let s = Selection {
            anchor: (3, 1),
            focus: (1, 2),
            dragging: false,
        };
        assert_eq!(s.range_for(0, 6), None);
        assert_eq!(s.range_for(1, 10), Some((2, 10)));
        assert_eq!(s.range_for(2, 3), Some((0, 3)));
        assert_eq!(s.range_for(3, 3), Some((0, 1)));
        assert_eq!(s.range_for(4, 3), None);
        assert_eq!(Selection::at((1, 1)).range_for(1, 5), None);
    }

    #[test]
    fn copia_texto_plano_entre_bloques() {
        let b = sample();
        let s = Selection {
            anchor: (1, 5),
            focus: (3, 3),
            dragging: false,
        };
        assert_eq!(plain(&b, &s), "mundo feliz\n\nuno\ndos");
    }

    #[test]
    fn copia_como_markdown() {
        let b = sample();
        let all = Selection {
            anchor: (0, 0),
            focus: (4, usize::MAX),
            dragging: false,
        };
        assert_eq!(
            markdown(&b, &all),
            "# Título\n\nHola **mundo** feliz\n\n- uno\n- dos\n\n```rust\nlet x = 1;\nlet y = 2;\n```"
        );
    }

    #[test]
    fn palabra_bajo_el_cursor() {
        let t = "Hola, señor-mundo feliz";
        assert_eq!(&t[word_at(t, 1).0..word_at(t, 1).1], "Hola");
        let (a, b) = word_at(t, 8);
        assert_eq!(&t[a..b], "señor-mundo");
        // Justo detrás de una palabra se toma esa palabra (como al hacer doble clic).
        let (a, b) = word_at(t, 4);
        assert_eq!(&t[a..b], "Hola");
        let (a, b) = word_at(t, 5);
        assert_eq!(&t[a..b], " ");
    }
}
