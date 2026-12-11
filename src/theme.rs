//! Temas claro/oscuro propios, tipografía y espaciado.

use iced::theme::Palette;
use iced::{color, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn toggle(self) -> Self {
        match self {
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Light,
        }
    }

    pub fn theme(self) -> Theme {
        match self {
            Mode::Light => Theme::custom(
                "Folio Claro",
                Palette {
                    background: color!(0xFAF8F4),
                    text: color!(0x2B2A27),
                    primary: color!(0xB4532A),
                    success: color!(0x4F7A4A),
                    warning: color!(0xC08A2B),
                    danger: color!(0xB23A3A),
                },
            ),
            Mode::Dark => Theme::custom(
                "Folio Oscuro",
                Palette {
                    background: color!(0x16161A),
                    text: color!(0xDDD9D0),
                    primary: color!(0xE8946A),
                    success: color!(0x8DB886),
                    warning: color!(0xD9B15A),
                    danger: color!(0xE07070),
                },
            ),
        }
    }

    /// Detecta el modo del sistema (GTK/freedesktop vía variables de entorno).
    pub fn system() -> Self {
        let hint = std::env::var("GTK_THEME").unwrap_or_default().to_lowercase();
        if hint.contains("dark") {
            return Mode::Dark;
        }
        let out = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output();
        match out {
            Ok(o) if String::from_utf8_lossy(&o.stdout).contains("dark") => Mode::Dark,
            _ => Mode::Light,
        }
    }
}

pub const READING_WIDTH: f32 = 720.0;
pub const BASE_SIZE: f32 = 17.0;
