//! Sistema de temas: tokens de color para claro y oscuro (papel limpio y superficies cálidas),
//! tipografías embebidas e interpolación para las transiciones.

use iced::theme::Palette;
use iced::{color, Color, Font, Theme};

pub const UI_FONT: Font = Font::with_name("Inter");
pub const MONO_FONT: Font = Font::with_name("JetBrains Mono");

pub const FONT_BYTES: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/Inter-Regular.otf"),
    include_bytes!("../assets/fonts/Inter-Bold.otf"),
    include_bytes!("../assets/fonts/Inter-Italic.otf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

/// Todos los colores de la interfaz, editor, vista previa y código.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub bg: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub text: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub selection: Color,
    pub code_bg: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub syn_heading: Color,
    pub syn_marker: Color,
    pub syn_code: Color,
    pub syn_link: Color,
    pub syn_quote: Color,
    pub syn_meta: Color,
    pub match_bg: Color,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

impl Tokens {
    /// Claro: papel blanco con superficies cálidas y bordes casi invisibles.
    pub const LIGHT: Tokens = Tokens {
        bg: color!(0xFFFFFF),
        surface: color!(0xF7F6F3),
        surface_hover: color!(0xEDEBE7),
        border: color!(0xE9E7E2),
        text: color!(0x2D2C29),
        text_dim: color!(0x87857F),
        accent: color!(0x2E7CD6),
        selection: Color {
            a: 0.20,
            ..color!(0x2E8FE0)
        },
        code_bg: color!(0xF6F5F2),
        success: color!(0x3D8A5A),
        warning: color!(0xB26F12),
        danger: color!(0xD0433A),
        syn_heading: color!(0x1F4E8C),
        syn_marker: color!(0xA3A19B),
        syn_code: color!(0xC2513C),
        syn_link: color!(0x2E7CD6),
        syn_quote: color!(0x6F6D67),
        syn_meta: color!(0x8A5CC6),
        match_bg: Color {
            a: 0.40,
            ..color!(0xFFD54A)
        },
    };

    /// Oscuro: gris carbón neutro, sin azulados.
    pub const DARK: Tokens = Tokens {
        bg: color!(0x191919),
        surface: color!(0x202020),
        surface_hover: color!(0x2D2D2C),
        border: color!(0x2F2F2E),
        text: color!(0xE4E3E0),
        text_dim: color!(0x8E8D89),
        accent: color!(0x529CE8),
        selection: Color {
            a: 0.32,
            ..color!(0x3D8BDB)
        },
        code_bg: color!(0x242423),
        success: color!(0x5DAF77),
        warning: color!(0xDBA650),
        danger: color!(0xEE6A5F),
        syn_heading: color!(0x9DBFF0),
        syn_marker: color!(0x6B6A66),
        syn_code: color!(0xE8907A),
        syn_link: color!(0x6FAEF0),
        syn_quote: color!(0xA3A19C),
        syn_meta: color!(0xB996E6),
        match_bg: Color {
            a: 0.40,
            ..color!(0xD9A441)
        },
    };

    /// Fondo de menús y paneles flotantes (algo más claro que el papel en oscuro).
    pub fn popup(&self) -> Color {
        if self.bg.r > 0.5 {
            self.bg
        } else {
            mix(self.bg, self.surface_hover, 0.55)
        }
    }

    pub fn lerp(a: &Tokens, b: &Tokens, t: f32) -> Tokens {
        let m = |x: Color, y: Color| mix(x, y, t);
        Tokens {
            bg: m(a.bg, b.bg),
            surface: m(a.surface, b.surface),
            surface_hover: m(a.surface_hover, b.surface_hover),
            border: m(a.border, b.border),
            text: m(a.text, b.text),
            text_dim: m(a.text_dim, b.text_dim),
            accent: m(a.accent, b.accent),
            selection: m(a.selection, b.selection),
            code_bg: m(a.code_bg, b.code_bg),
            success: m(a.success, b.success),
            warning: m(a.warning, b.warning),
            danger: m(a.danger, b.danger),
            syn_heading: m(a.syn_heading, b.syn_heading),
            syn_marker: m(a.syn_marker, b.syn_marker),
            syn_code: m(a.syn_code, b.syn_code),
            syn_link: m(a.syn_link, b.syn_link),
            syn_quote: m(a.syn_quote, b.syn_quote),
            syn_meta: m(a.syn_meta, b.syn_meta),
            match_bg: m(a.match_bg, b.match_bg),
        }
    }

    pub fn theme(&self) -> Theme {
        Theme::custom(
            "Folio",
            Palette {
                background: self.bg,
                text: self.text,
                primary: self.accent,
                success: self.success,
                warning: self.warning,
                danger: self.danger,
            },
        )
    }
}

impl Mode {
    pub fn toggle(self) -> Self {
        match self {
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Light,
        }
    }

    pub fn tokens(self) -> Tokens {
        match self {
            Mode::Light => Tokens::LIGHT,
            Mode::Dark => Tokens::DARK,
        }
    }

    /// Detecta el modo del sistema (apariencia de macOS).
    #[cfg(target_os = "macos")]
    pub fn system() -> Self {
        if crate::macos::dark_mode() {
            Mode::Dark
        } else {
            Mode::Light
        }
    }

    /// Detecta el modo del sistema (GTK/freedesktop vía variables de entorno).
    #[cfg(not(target_os = "macos"))]
    pub fn system() -> Self {
        let hint = std::env::var("GTK_THEME")
            .unwrap_or_default()
            .to_lowercase();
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

/// Suavizado de las transiciones (ease-in-out cúbico).
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub const BASE_SIZE: f32 = 16.0;
pub const EDITOR_SIZE: f32 = 14.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolacion_en_los_extremos() {
        let (a, b) = (Tokens::LIGHT, Tokens::DARK);
        assert_eq!(Tokens::lerp(&a, &b, 0.0), a);
        assert_eq!(Tokens::lerp(&a, &b, 1.0), b);
        let mid = Tokens::lerp(&a, &b, 0.5);
        assert!(mid.bg.r < a.bg.r && mid.bg.r > b.bg.r);
    }

    #[test]
    fn suavizado_acotado_y_monotono() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.25) < ease(0.5) && ease(0.5) < ease(0.75));
        assert_eq!(ease(2.0), 1.0);
    }
}
