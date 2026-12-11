# Folio

Visor de Markdown nativo para Linux en Rust.

- UI: `iced` (diseño propio, NO estilo GNOME/libadwaita). Sin WebView ni Electron.
- Alcance y decisiones: ver `docs/PLAN.md`.
- Responde siempre en español.
- Dependencias previstas: iced, pulldown-cmark, syntect, rfd, notify, directories, serde, toml.
- Rust 1.100 instalado con rustup (`~/.cargo/bin`). Dependencias ya añadidas en Cargo.toml (iced 0.14 con markdown+highlighter, pulldown-cmark, syntect, rfd, notify, directories, serde, toml) y ya compiladas en `target/`.
- Estado: solo stubs en `src/`. Falta todo el desarrollo (ver `docs/PLAN.md`).
