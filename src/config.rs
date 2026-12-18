//! Ajustes del usuario (TOML en ~/.config/folio/config.toml) y sesión/recientes.

use crate::files;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LangPref {
    #[default]
    Auto,
    Es,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModePref {
    #[default]
    Read,
    Edit,
    Split,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemePref,
    pub language: LangPref,
    pub default_mode: ModePref,
    pub zoom: f32,
    pub reading_width: f32,
    pub autosave_ms: u64,
    pub restore_session: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: ThemePref::Auto,
            language: LangPref::Auto,
            default_mode: ModePref::Read,
            zoom: 1.0,
            reading_width: 720.0,
            autosave_ms: 1000,
            restore_session: true,
        }
    }
}

impl Config {
    /// Acota valores fuera de rango para que un TOML mal escrito no rompa la UI.
    pub fn sanitized(mut self) -> Self {
        self.zoom = self.zoom.clamp(0.5, 3.0);
        self.reading_width = self.reading_width.clamp(480.0, 1400.0);
        self.autosave_ms = self.autosave_ms.clamp(300, 60_000);
        self
    }

    pub fn parse(src: &str) -> Config {
        toml::from_str::<Config>(src)
            .map(Config::sanitized)
            .unwrap_or_default()
    }

    pub fn load() -> Config {
        std::fs::read_to_string(files::config_dir().join("config.toml"))
            .map(|s| Config::parse(&s))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = files::config_dir();
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(s) = toml::to_string_pretty(self) {
                let _ = files::write_atomic(&dir.join("config.toml"), &s);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabState {
    pub path: PathBuf,
    pub mode: ModePref,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub recents: Vec<PathBuf>,
    /// Carpeta abierta en el explorador (con «Abrir carpeta» o `folio carpeta/`).
    pub workspace: Option<PathBuf>,
    pub sidebar: SidebarPref,
}

/// Qué muestra la barra lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SidebarPref {
    #[default]
    Explorer,
    Outline,
    Hidden,
}

pub const MAX_RECENTS: usize = 15;

impl Session {
    pub fn parse(src: &str) -> Session {
        toml::from_str(src).unwrap_or_default()
    }

    pub fn load() -> Session {
        std::fs::read_to_string(files::state_dir().join("session.toml"))
            .map(|s| Session::parse(&s))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = files::state_dir();
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(s) = toml::to_string_pretty(self) {
                let _ = files::write_atomic(&dir.join("session.toml"), &s);
            }
        }
    }

    pub fn add_recent(&mut self, path: PathBuf) {
        self.recents.retain(|p| p != &path);
        self.recents.insert(0, path);
        self.recents.truncate(MAX_RECENTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_vacia_usa_valores_por_defecto() {
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn config_parcial_y_saneada() {
        let c = Config::parse("theme = \"dark\"\nzoom = 9.0\ndefault_mode = \"split\"");
        assert_eq!(c.theme, ThemePref::Dark);
        assert_eq!(c.default_mode, ModePref::Split);
        assert_eq!(c.zoom, 3.0);
        assert_eq!(c.reading_width, 720.0);
    }

    #[test]
    fn config_invalida_no_rompe() {
        assert_eq!(Config::parse("esto no es toml ==="), Config::default());
        assert_eq!(Config::parse("theme = \"rosa\""), Config::default());
    }

    #[test]
    fn config_ida_y_vuelta() {
        let c = Config {
            theme: ThemePref::Light,
            language: LangPref::En,
            ..Config::default()
        };
        let s = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::parse(&s), c);
    }

    #[test]
    fn recientes_sin_duplicados_y_acotados() {
        let mut s = Session::default();
        for i in 0..20 {
            s.add_recent(PathBuf::from(format!("/a/{i}.md")));
        }
        s.add_recent(PathBuf::from("/a/5.md"));
        assert_eq!(s.recents.len(), MAX_RECENTS);
        assert_eq!(s.recents[0], PathBuf::from("/a/5.md"));
        assert_eq!(s.recents.iter().filter(|p| p.ends_with("5.md")).count(), 1);
    }

    #[test]
    fn sesion_ida_y_vuelta() {
        let s = Session {
            tabs: vec![TabState {
                path: "/x.md".into(),
                mode: ModePref::Edit,
                line: 7,
            }],
            active: 0,
            recents: vec!["/x.md".into()],
            workspace: Some("/proyectos".into()),
            sidebar: SidebarPref::Outline,
        };
        let t = toml::to_string_pretty(&s).unwrap();
        assert_eq!(Session::parse(&t), s);
    }
}
