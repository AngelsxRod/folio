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

/// Barra lateral y barra de actividad: superficie cálida, sin bordes propios.
pub fn side(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.surface),
        text_color: Some(tk.text),
        ..Default::default()
    }
}

/// Menús desplegables y contextuales: flotan con sombra suave.
pub fn menu(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.popup()),
        text_color: Some(tk.text),
        border: Border {
            color: tk.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.16),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    }
}

/// Paneles flotantes (ajustes, paleta, «Acerca de»): como un menú, algo más amplios.
pub fn sheet(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |t| container::Style {
        border: Border {
            color: tk.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        background: bg(tk.bg),
        ..menu(tk)(t)
    }
}

/// Elemento de menú: resalta al pasar el ratón; atenuado si está deshabilitado.
pub fn menu_item(tk: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (background, text_color) = match status {
            button::Status::Hovered | button::Status::Pressed => (bg(tk.surface_hover), tk.text),
            button::Status::Disabled => (
                None,
                Color {
                    a: 0.45,
                    ..tk.text_dim
                },
            ),
            button::Status::Active => (None, tk.text),
        };
        button::Style {
            background,
            text_color,
            border: border::rounded(5),
            ..button::Style::default()
        }
    }
}

/// Título de la barra de menús («Archivo», «Editar»…).
pub fn menu_title(tk: Tokens, open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (hover || open).then_some(Background::Color(tk.surface_hover)),
            text_color: if hover || open { tk.text } else { tk.text_dim },
            border: border::rounded(5),
            ..button::Style::default()
        }
    }
}

/// Fila del explorador o del índice: discreta, con la activa marcada.
pub fn row_item(tk: Tokens, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                bg(tk.surface_hover)
            } else if hover {
                bg(Color {
                    a: 0.6,
                    ..tk.surface_hover
                })
            } else {
                None
            },
            text_color: if active || hover {
                tk.text
            } else {
                tk.text_dim
            },
            border: border::rounded(5),
            ..button::Style::default()
        }
    }
}

/// Icono de la barra de actividad.
pub fn activity(tk: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hover.then_some(Background::Color(tk.surface_hover)),
            border: border::rounded(7),
            ..button::Style::default()
        }
    }
}

/// Indicador de la vista activa en la barra de actividad.
pub fn accent_bar(tk: Tokens, on: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: on.then_some(Background::Color(tk.accent)),
        border: border::rounded(2),
        ..Default::default()
    }
}

/// Pestaña: la activa se funde con el papel; las demás quedan en segundo plano.
pub fn tab(tk: Tokens, active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: active.then_some(Background::Color(tk.bg)),
        text_color: Some(if active { tk.text } else { tk.text_dim }),
        border: Border {
            color: if active {
                tk.border
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: border::top(7),
        },
        ..Default::default()
    }
}

/// Control segmentado (Lectura · Edición · Dividida).
pub fn segmented(tk: Tokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: bg(tk.surface),
        border: Border {
            color: tk.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn segment(tk: Tokens, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                bg(tk.bg)
            } else if hover {
                bg(tk.surface_hover)
            } else {
                None
            },
            text_color: if active || hover {
                tk.text
            } else {
                tk.text_dim
            },
            border: Border {
                color: if active {
                    tk.border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            shadow: if active {
                iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.06),
                    offset: iced::Vector::new(0.0, 1.0),
                    blur_radius: 2.0,
                }
            } else {
                iced::Shadow::default()
            },
            ..button::Style::default()
        }
    }
}

/// Botón pequeño sobre un bloque de código (copiar).
pub fn chip(tk: Tokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: bg(if hover { tk.surface_hover } else { tk.code_bg }),
            text_color: if hover { tk.text } else { tk.text_dim },
            border: Border {
                color: tk.border,
                width: 1.0,
                radius: 5.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Barra vertical de una cita.
pub fn quote_rule(tk: Tokens) -> impl Fn(&Theme) -> rule::Style {
    move |_| rule::Style {
        color: Color { a: 0.75, ..tk.text },
        radius: 1.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}
