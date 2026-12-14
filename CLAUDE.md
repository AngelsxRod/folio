# Folio

Visor y editor de Markdown nativo para Linux y macOS en Rust.

- UI: `iced` 0.14 (diseño propio, NO estilo GNOME/libadwaita). Sin WebView ni Electron.
- Alcance y decisiones: ver `docs/PLAN.md` (incluye el estado de las fases y las desviaciones).
- Responde siempre en español.
- Rust 1.100 con rustup (`~/.cargo/bin`).
- Estado: v0.2.0 con visor + editor, pestañas, autoguardado con protección de conflictos, exportación, empaquetado. Ver `README.md`.
- Comprobación habitual: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` y `cargo build --release`.
- macOS: lo específico va en `src/macos.rs` (objc2/AppKit, bajo `cfg(target_os = "macos")`) y `packaging/macos/` (`build-app.sh` arma `Folio.app` y `.dmg`). Comprobar Linux desde Mac con `cargo clippy --target x86_64-unknown-linux-gnu --all-targets -- -D warnings`.
- Pruebas en ventana sin tocar el escritorio (Linux): Xvfb + `ICED_BACKEND=tiny-skia` (wgpu no presenta sin DRI3) y `WINIT_UNIX_BACKEND=x11`; el foco de teclado hay que fijarlo a mano porque no hay gestor de ventanas.
- iced 0.14: `text_editor` no trae deshacer, ni scroll externo, ni accesibilidad; `markdown::Content::parse` reparsea todo (por eso hay refresco asíncrono para documentos grandes).
