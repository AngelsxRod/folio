# Folio

Visor y editor de Markdown **nativo** para Linux, escrito en Rust. Sin Electron, sin WebView, sin GTK/libadwaita: la interfaz está hecha con [iced](https://iced.rs) y se renderiza con la GPU.

Abre un `.md` y lo lees; pulsa `Ctrl+E` y lo editas, con vista previa en vivo si quieres. Diseño propio, minimalista y rápido, con temas claro y oscuro de primera clase.

![Folio en modo lectura, tema claro](docs/capturas/01-lectura-claro.png)

## Características

**Lectura**
- Render de Markdown (GFM): títulos, listas, tareas, tablas, citas, código con resaltado, imágenes (incluidas SVG y rutas relativas) y enlaces (a otros `.md`, anclas `#sección` y web).
- Metadatos YAML (`---`) plegados sobre el documento.
- Índice lateral con los encabezados, contadores de palabras y tiempo de lectura.
- Modo sin distracciones (`F11`).

**Edición**
- Editor con resaltado de sintaxis Markdown, en modo *Lectura*, *Edición* o *Dividida* (editor + vista previa con scroll sincronizado de forma aproximada).
- Deshacer/rehacer, buscar y reemplazar, atajos de formato (negrita, cursiva, enlace, código, encabezados, listas, tareas, citas), continuación automática de listas con `Enter`, tablas (insertar y alinear).
- Pegar imágenes del portapapeles (`Ctrl+Shift+V`; usa `wl-paste` o `xclip`): se guardan en `assets/` junto al documento.
- Paleta de comandos (`Ctrl+Shift+P`) con todas las acciones.

**Datos seguros**
- **Autoguardado** ~1 s después de dejar de teclear, con escritura atómica (temporal + renombrado).
- **Nunca pisa cambios externos**: si el archivo cambia en disco mientras tienes cambios propios, aparece un aviso con *Recargar*, *Conservar los míos* y *Ver diferencias*.
- Copia de la versión original antes de la primera escritura y copias de recuperación (documentos sin título o en conflicto) en `~/.local/state/folio/`.
- Recarga en vivo cuando otro programa modifica el archivo y no tienes cambios propios.

**Escritorio**
- Pestañas, sesión restaurada al abrir, archivos recientes y **una sola instancia**: abrir otro `.md` lo añade como pestaña de la ventana existente.
- Exportar a **HTML** autocontenido y a **PDF**.
- Temas claro y oscuro (siguen al sistema o se fijan), transiciones suaves, tipografías embebidas (Inter y JetBrains Mono).
- Interfaz en español e inglés.

## Capturas

| Claro | Oscuro |
| --- | --- |
| ![Lectura en modo claro](docs/capturas/01-lectura-claro.png) | ![Lectura en modo oscuro](docs/capturas/02-lectura-oscuro.png) |
| ![Vista dividida en modo claro](docs/capturas/04-dividida-claro.png) | ![Vista dividida en modo oscuro](docs/capturas/03-dividida-oscuro.png) |
| ![Código y tabla en modo claro](docs/capturas/08-codigo-y-tabla-claro.png) | ![Código y tabla en modo oscuro](docs/capturas/09-codigo-y-tabla-oscuro.png) |
| ![Menú de ajustes en modo claro](docs/capturas/07-ajustes-claro.png) | ![Índice lateral en modo oscuro](docs/capturas/05-indice-oscuro.png) |
|  | ![Paleta de comandos en modo oscuro](docs/capturas/06-paleta-oscuro.png) |

## Atajos

| Atajo | Acción |
| --- | --- |
| `Ctrl+O` / `Ctrl+T` / `Ctrl+W` | Abrir / nueva pestaña / cerrar pestaña |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña siguiente / anterior |
| `Ctrl+S` / `Ctrl+Shift+S` | Guardar / guardar como |
| `Ctrl+E` / `Ctrl+Shift+E` | Alternar lectura↔edición / vista dividida |
| `Ctrl+F` o `Ctrl+H` | Buscar y reemplazar |
| `Ctrl+Z` / `Ctrl+Shift+Z` (`Ctrl+Y`) | Deshacer / rehacer |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+K` / ``Ctrl+` `` | Negrita / cursiva / enlace / código |
| `Ctrl+1` … `Ctrl+3` | Encabezado 1–3 |
| `Ctrl+Shift+V` | Pegar imagen del portapapeles |
| `Ctrl+Shift+O` | Mostrar/ocultar índice |
| `Ctrl+Shift+P` | Paleta de comandos |
| `Ctrl+D` | Tema claro/oscuro |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom |
| `F11` | Modo sin distracciones |

Listas, tablas, cita, tachado, exportación y cambio de idioma están en la paleta de comandos.

## Configuración

`~/.config/folio/config.toml` (todas las claves son opcionales):

```toml
theme = "auto"          # auto | light | dark
language = "auto"       # auto | es | en
default_mode = "read"   # read | edit | split
zoom = 1.0
reading_width = 720.0
autosave_ms = 1000
restore_session = true
```

## Instalación

Descarga el `.deb`, el AppImage o el binario desde [Releases](https://github.com/AngelsxRod/folio/releases), o compila:

```sh
cargo build --release          # necesita Rust (edición 2021)
cargo deb                      # opcional: paquete .deb (cargo install cargo-deb)
packaging/build-appimage.sh    # opcional: AppImage
```

Instalación manual y asociación de `.md`:

```sh
install -Dm755 target/release/folio ~/.local/bin/folio
install -Dm644 packaging/folio.desktop ~/.local/share/applications/folio.desktop
install -Dm644 assets/folio.svg ~/.local/share/icons/hicolor/scalable/apps/folio.svg
install -Dm644 packaging/folio.thumbnailer ~/.local/share/thumbnailers/folio.thumbnailer
xdg-mime default folio.desktop text/markdown
```

El manifiesto de Flatpak está en `packaging/flatpak/` (ver las instrucciones en el propio archivo).

## Diagramas y fórmulas

- **Mermaid**: si tienes `mmdc` instalado (`npm i -g @mermaid-js/mermaid-cli`), los bloques ```` ```mermaid ```` se renderizan como SVG en la vista previa y en el HTML exportado. Sin él se muestran como código.
- **LaTeX**: no se renderiza; se ve como código.

## Limitaciones conocidas

- iced 0.14 no expone accesibilidad (AT-SPI): los lectores de pantalla no funcionan. Hay contraste, zoom y teclado completo.
- El scroll sincronizado en la vista dividida es aproximado (iced no expone el desplazamiento del editor).
- El PDF usa las fuentes estándar de PDF (solo caracteres Latin-1; el resto se sustituye por `?`) y no dibuja imágenes.
- Con documentos de ~2 MB todo es fluido, pero editar en vista dividida puede usar más de 1 GB de memoria.
- La búsqueda es de texto literal (sin expresiones regulares).

## Estructura

- `src/app.rs`: estado, mensajes, actualización y vista.
- `src/document.rs`: documento (texto, historial, guardado, conflictos, vista previa).
- `src/files.rs`: lectura, escritura atómica, copias y recuperación.
- `src/format.rs`, `src/search.rs`, `src/history.rs`, `src/markdown_text.rs`: lógica pura de edición, con tests.
- `src/highlight.rs`: resaltado Markdown del editor.
- `src/theme.rs`, `src/ui.rs`: tokens de color claro/oscuro y estilos.
- `src/palette.rs`, `src/i18n.rs`, `src/config.rs`: paleta, idiomas, ajustes y sesión.
- `src/export.rs`, `src/diagram.rs`, `src/clipboard.rs`, `src/thumbnail.rs`, `src/instance.rs`, `src/watcher.rs`: exportación, Mermaid, imágenes, miniaturas, instancia única y recarga en vivo.

Más decisiones y estado del plan en [`docs/PLAN.md`](docs/PLAN.md).

## Desarrollo

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

La CI de GitHub Actions ejecuta lo mismo y compila en modo release.

## Licencia

MIT. Las fuentes incluidas (Inter y JetBrains Mono) usan la SIL Open Font License 1.1; ver `assets/fonts/LICENSES.md`.
