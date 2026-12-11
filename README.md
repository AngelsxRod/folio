# Folio

Visor de Markdown nativo para Linux, escrito en Rust con `iced`.
Sin Electron, sin WebView, sin GTK/libadwaita.

## Estado
Solo la base del proyecto. El desarrollo empieza en la siguiente sesión.

## Estructura
- `src/main.rs` punto de entrada
- `src/app.rs` estado, mensajes y vista
- `src/theme.rs` temas claro/oscuro
- `src/watcher.rs` recarga en vivo
- `assets/ejemplo.md` archivo de prueba
- `packaging/folio.desktop` asociación de `.md`
- `docs/PLAN.md` decisiones y alcance
