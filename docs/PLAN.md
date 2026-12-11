# Plan: visor de Markdown nativo para Linux (Rust)

## Context
El usuario quiere un visor de archivos `.md` nativo de verdad en Linux (sin Electron, Flutter ni WebView), con diseño propio, minimalista e intuitivo, sin la estética GNOME/libadwaita. Esta sesión solo define lo simple: tecnologías, nombre y un prompt. El desarrollo se hará después en una sesión dentro del proyecto.

## Decisiones
- **Nombre:** `Folio`
- **Lenguaje:** Rust
- **UI:** `iced` (Rust puro, renderizado con GPU, temas totalmente personalizables, widget `markdown` incluido). Alternativa si no convence: `Slint`.
- **Parser Markdown:** `pulldown-cmark` (lo usa el widget de iced; GFM: tablas, listas de tareas, tachado)
- **Resaltado de código:** `syntect` (o el highlighter de iced)
- **Archivos:** `rfd` (diálogo nativo de abrir) + `notify` (recarga en vivo al guardar)
- **Config:** `directories` + `serde`/`toml` (tema, tamaño de fuente)
- **Distribución:** AppImage o Flatpak, más `.desktop` para asociar `.md`

## Alcance del MVP
1. Abrir `.md` por argumento CLI, arrastrar y soltar o diálogo.
2. Render limpio: títulos, listas, código, tablas, citas, imágenes, enlaces.
3. Recarga automática al cambiar el archivo.
4. Tema claro/oscuro propio (sigue el sistema), tipografía cuidada, ancho de lectura cómodo y centrado.
5. Sin barra de herramientas pesada: una sola vista limpia y atajos (`Ctrl+O`, `Ctrl+±`, `Ctrl+D` para cambiar el tema).

Fuera del MVP: editor, pestañas, búsqueda, índice lateral, exportar a PDF.

## Prompt para la sesión del proyecto
```
Crea "Folio", un visor de Markdown nativo para Linux en Rust.

Requisitos:
- UI con `iced` (sin WebView, sin Electron, sin GTK/libadwaita). Diseño propio, minimalista y moderno: nada que se parezca a una app estándar de GNOME.
- Render con `pulldown-cmark` (GFM): títulos, listas, tareas, tablas, citas, código con resaltado (`syntect`), imágenes y enlaces.
- Abrir archivos por argumento CLI, arrastrar y soltar y diálogo nativo (`rfd`). Recarga en vivo con `notify`.
- Tema claro y oscuro propios, siguiendo el sistema. Tipografía cuidada, columna de lectura centrada de ~720px, buen espaciado.
- Interfaz mínima, atajos de teclado: Ctrl+O abrir, Ctrl+/- zoom, Ctrl+D cambiar tema.
- Decoraciones de ventana propias (barra de título integrada y discreta).
- Estructura: `src/main.rs`, `src/app.rs`, `src/theme.rs`, `src/watcher.rs`.
- Incluye `.desktop` y asociación MIME para `text/markdown`.

Empieza con un MVP que compile y muestre un `.md` de ejemplo; luego itera en el diseño.
```

## Verificación (en la sesión del proyecto)
- `cargo run -- ejemplo.md` abre y renderiza el archivo.
- Editar y guardar el `.md` actualiza la vista.
- Comprobar tema claro/oscuro, zoom y arrastrar y soltar.
- `cargo clippy` y `cargo build --release` sin errores.
