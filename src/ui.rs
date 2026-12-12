//! Estilos de widgets a partir de los tokens del tema.

use crate::theme::Tokens;
use iced::widget::{button, container, rule, text_editor, text_input};
use iced::{border, Background, Border, Color, Theme};

fn bg(c: Color) -> Option<Background> {
    Some(Background::Color(c))
}

pub fn page(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.bg),
        text_color: Some(tk.text),
        ..Default::default()
    }
}

pub fn bar(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.surface),
        text_color: Some(tk.text),
        ..Default::default()
    }
}

pub fn tab_box(tk: Tokens, active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(if active { tk.bg } else { tk.surface }),
        text_color: Some(if active { tk.text } else { tk.text_dim }),
        border: border::rounded(border::top(6)),
        ..Default::default()
    }
}

pub fn panel(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.surface),
        text_color: Some(tk.text),
        border: Border {
            color: tk.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn banner(tk: Tokens, tone: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(Color { a: 0.14, ..tone }),
        text_color: Some(tk.text),
        border: Border {
            color: Color { a: 0.5, ..tone },
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn code_box(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.code_bg),
        text_color: Some(tk.text),
        border: border::rounded(6),
        ..Default::default()
    }
}

pub fn line(tk: Tokens) -> impl Fn(&Theme) -> rule::Style {
    move |_| rule::Style {
        color: tk.border,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

pub fn flat(tk: Tokens, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if hover {
                bg(tk.surface_hover)
            } else if active {
                bg(Color {
                    a: 0.14,
                    ..tk.accent
                })
            } else {
                None
            },
            text_color: if active {
                tk.accent
            } else if hover {
                tk.text
            } else {
                tk.text_dim
            },
            border: border::rounded(5),
            ..button::Style::default()
        }
    }
}

pub fn solid(tk: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: bg(if hover {
                Color {
                    a: 0.85,
                    ..tk.accent
                }
            } else {
                tk.accent
            }),
            text_color: Color::WHITE,
            border: border::rounded(5),
            ..button::Style::default()
        }
    }
}

pub fn input(tk: Tokens) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(tk.bg),
            border: Border {
                color: if focused { tk.accent } else { tk.border },
                width: 1.0,
                radius: 5.0.into(),
            },
            icon: tk.text_dim,
            placeholder: tk.text_dim,
            value: tk.text,
            selection: tk.selection,
        }
    }
}

pub fn editor(tk: Tokens) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, _| text_editor::Style {
        background: Background::Color(tk.bg),
        border: Border::default(),
        placeholder: tk.text_dim,
        value: tk.text,
        selection: tk.selection,
    }
}
