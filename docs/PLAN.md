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

---

# Evolución a visor + editor (v0.2.0)

Estado: **implementadas las fases 0–7**. Decisiones tomadas con el usuario: archivos sueltos con pestañas (sin vault), editor de texto Markdown con vista previa (no WYSIWYG), abre en lectura y `Ctrl+E` edita, diseño neutro tipo IDE con claro/oscuro, autoguardado siempre (~1 s) con protección ante conflictos, teclado primero + paleta de comandos, es/en.

| Fase | Contenido | Estado |
| --- | --- | --- |
| 0 | `Vec<Document>`, CI en GitHub Actions | hecha |
| 1 | Modos lectura/edición/dividida, historial, guardar, autoguardado atómico, resaltado Markdown | hecha |
| 2 | Cambios externos (hash), banner con 3 opciones y diff, recuperación, copia `.bak`, confirmación al cerrar | hecha |
| 3 | Pestañas, buscar/reemplazar, atajos de formato, continuación de listas, paleta | hecha |
| 4 | Tokens claro/oscuro, fuentes embebidas, transiciones suaves, ajustes TOML | hecha |
| 5 | Índice, modo sin distracciones, contadores, frontmatter, pegar imágenes, tablas, sesión y recientes | hecha |
| 6 | Exportar HTML y PDF, Mermaid opcional (`mmdc`) | hecha (ver desviaciones) |
| 7 | i18n es/en, icono, `.desktop`, `.deb`, AppImage, Flatpak, miniaturas, instancia única, release | hecha (ver desviaciones) |

## Desviaciones respecto al plan aprobado

- **Resaltado**: no se usó `syntect`/`two-face`; hay un resaltador Markdown propio (`src/highlight.rs`). Es más ligero y no añade dependencias.
- **Módulos**: `session.rs` vive en `config.rs`; `editor.rs`, `conflict.rs`, `tabs.rs`, `toc.rs` y `anim.rs` se integraron en `app.rs`, `document.rs`, `markdown_text.rs` y `theme.rs`. Se añadieron `ui.rs`, `diagram.rs`, `clipboard.rs`, `thumbnail.rs` e `instance.rs`.
- **PDF**: `printpdf` sin la función HTML, con fuentes estándar de PDF (Latin-1) y maquetación propia; no incluye imágenes.
- **Mermaid/LaTeX**: Mermaid solo con `mmdc` instalado; LaTeX no se renderiza.
- **Búsqueda**: texto literal, sin regex.
- **Miniaturas**: dibujan la estructura del documento, no el texto (no hay rasterizador de texto fuera de iced).
- **Rendimiento con documentos grandes**: el editor se crea solo al editar y la vista previa se recalcula en un hilo aparte a partir de 300 KB (2 MB: primer fotograma ~100 ms).

## Verificado

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (más de 85 tests) y `cargo build --release` limpios; binario ~24 MB.
- En ventana real (X11 virtual con `tiny-skia`): lectura, edición, dividida, tema claro y oscuro, escritura con autoguardado, deshacer/rehacer, negrita, paleta, búsqueda, índice, conflicto con cambio externo (no sobrescribe), pestañas, confirmación al cerrar, recuperación y sesión, instancia única, `.deb`, estructura del AppDir y miniatura.

## Verificado después (diciembre de 2026)

- **AppImage**: `packaging/build-appimage.sh` genera `Folio-0.2.0-x86_64.AppImage` (~11 MB), que arranca por FUSE (sin `libfuse2`) y abre documentos. Una AppImage compilada en local exige el glibc del equipo; la del release se compila en Ubuntu 22.04 para que funcione en más distribuciones.
- **Flatpak**: el manifiesto se construye con el runtime 25.08 y `cargo-sources.json` (generado con `flatpak-cargo-generator.py`), se instala y abre documentos. Con el `flatpak-builder` de Flathub hace falta `--disable-rofiles-fuse`. Dentro del Flatpak la ventana usa `FLATPAK_ID` como identificador para asociarse a su `.desktop`.
- **CI** en GitHub Actions: pasa en `main`.

## Sin verificar

- **Wayland nativo, HiDPI fraccional e IME**: no se probaron.
- **Workflow de release** (se lanza al publicar una etiqueta `v*`): sin ejecutar.
- **Flatpak**: el portal de archivos y Wayland dentro del sandbox. Mermaid (`mmdc`) y pegar imágenes (`wl-paste`/`xclip`) no funcionan dentro del Flatpak porque esos programas no van incluidos.
- **Mermaid** con `mmdc` real y **pegar imágenes** con un portapapeles real.
