# Folio

Visor y editor de Markdown **nativo** para Linux y macOS, escrito en Rust. Sin Electron, sin WebView, sin GTK/libadwaita: la interfaz está hecha con [iced](https://iced.rs) y se renderiza con la GPU (Vulkan/OpenGL en Linux, Metal en macOS).

Abre un `.md` y lo lees; pulsa `Ctrl+E` (`⌘E` en Mac) y lo editas, con vista previa en vivo si quieres. Diseño propio, tranquilo y espacioso, con temas claro y oscuro de primera clase, explorador de carpetas y barra de menús.

![Folio en modo lectura, tema claro](docs/capturas/01-lectura-claro.png)

## Características

**Lectura**
- Render de Markdown (GFM): títulos, listas, tareas, tablas, citas, código con resaltado, imágenes (incluidas SVG y rutas relativas) y enlaces (a otros `.md`, anclas `#sección` y web).
- Metadatos YAML (`---`) plegados sobre el documento.
- Índice lateral con los encabezados, contadores de palabras y tiempo de lectura.
- **Texto seleccionable** en modo lectura: arrastrar, doble clic (palabra), triple clic (bloque) y `Shift`+clic para ampliar. En Linux la selección también va a la selección primaria (pegar con el botón central).
- **Menú contextual** con Cortar, Copiar, Copiar como Markdown, Pegar, Seleccionar todo y Buscar selección; sobre un enlace, también Abrir y Copiar enlace. Las acciones que no aplican aparecen deshabilitadas (Pegar sin nada en el portapapeles, Cortar en modo lectura).
- Botón para copiar cada bloque de código.
- Modo sin distracciones (`F11`).

**Edición**
- Editor con resaltado de sintaxis Markdown, en modo *Lectura*, *Edición* o *Dividida* (editor + vista previa con scroll sincronizado de forma aproximada).
- Deshacer/rehacer, buscar y reemplazar, atajos de formato (negrita, cursiva, enlace, código, encabezados, listas, tareas, citas), continuación automática de listas con `Enter`, tablas (insertar y alinear).
- Pegar imágenes del portapapeles (`Ctrl+Shift+V`; en Linux usa `wl-paste` o `xclip`, en macOS el portapapeles del sistema): se guardan en `assets/` junto al documento.
- Paleta de comandos (`Ctrl+Shift+P`) con todas las acciones.

**Datos seguros**
- **Autoguardado** ~1 s después de dejar de teclear, con escritura atómica (temporal + renombrado).
- **Nunca pisa cambios externos**: si el archivo cambia en disco mientras tienes cambios propios, aparece un aviso con *Recargar*, *Conservar los míos* y *Ver diferencias*.
- Copia de la versión original antes de la primera escritura y copias de recuperación (documentos sin título o en conflicto) en `~/.local/state/folio/` (macOS: `~/Library/Application Support/folio/`).
- Recarga en vivo cuando otro programa modifica el archivo y no tienes cambios propios.

**Escritorio**
- Barra de menús (Archivo, Editar, Ver, Formato, Ayuda), barra de actividad y **explorador de carpetas** con los editores abiertos y el árbol de la carpeta (`Ctrl+Shift+B` muestra u oculta la barra lateral).
- Pestañas, sesión restaurada al abrir, archivos recientes y **una sola instancia**: abrir otro `.md` lo añade como pestaña de la ventana existente.
- Exportar a **HTML** autocontenido y a **PDF**.
- Temas claro y oscuro (siguen al sistema o se fijan), transiciones suaves, tipografías embebidas (Inter y JetBrains Mono).
- Interfaz en español e inglés.

**Línea de comandos**
- `folio archivo.md` abre el documento y **suelta la terminal**: puedes cerrarla y la ventana sigue abierta (`--foreground` para quedarte enganchado).
- Opciones reales en vez de archivos: `--version`, `--help`, `--new`, `--read`, `--edit`, `--split`, `archivo.md:42` (abrir en una línea), `folio .` (carpeta en el explorador), `-` (leer de la entrada estándar), `--export html|pdf` sin abrir ventana y `--` para archivos cuyo nombre empieza por guion.
- Autocompletado para bash, zsh y fish (`folio --completions bash`) y página de manual (`man folio`).

**macOS**
- Ventana con los controles del sistema (semáforos, pantalla completa, redimensionado y sombra nativos) y barra de título integrada.
- Barra de menús nativa (Folio, Archivo, Edición, Formato, Visualización, Ventana) en el idioma de la app, con Servicios, Ocultar y la lista de ventanas. Sustituye a la barra de menús propia de Linux.
- Atajos con `⌘`; la paleta muestra la notación de Mac (`⇧⌘S`).
- Doble clic en un `.md` desde Finder, «Abrir con» y arrastrar al icono del Dock abren el documento como pestaña. «Salir» desde el Dock o al cerrar sesión guarda la sesión como `⌘Q`.
- Sigue el modo claro/oscuro y el idioma preferido del sistema; enlaces y archivos se abren con la app predeterminada.
- `Folio.app` con icono propio y `.dmg` universal (Apple Silicon + Intel), macOS 11 o posterior.

## Capturas

| Claro | Oscuro |
| --- | --- |
| ![Lectura en modo claro](docs/capturas/01-lectura-claro.png) | ![Lectura en modo oscuro](docs/capturas/02-lectura-oscuro.png) |
| ![Vista dividida en modo claro](docs/capturas/04-dividida-claro.png) | ![Vista dividida en modo oscuro](docs/capturas/03-dividida-oscuro.png) |
| ![Código y tabla en modo claro](docs/capturas/08-codigo-y-tabla-claro.png) | ![Código y tabla en modo oscuro](docs/capturas/09-codigo-y-tabla-oscuro.png) |
| ![Menú de ajustes en modo claro](docs/capturas/07-ajustes-claro.png) | ![Índice lateral en modo oscuro](docs/capturas/05-indice-oscuro.png) |
| ![Menú contextual sobre una selección en modo claro](docs/capturas/10-menu-contextual-claro.png) | ![Paleta de comandos en modo oscuro](docs/capturas/06-paleta-oscuro.png) |

## Atajos

| Atajo | Acción |
| --- | --- |
| `Ctrl+O` / `Ctrl+T` / `Ctrl+W` | Abrir / nueva pestaña / cerrar pestaña |
| `Ctrl+C` / `Ctrl+Shift+C` | Copiar / copiar como Markdown (también en modo lectura) |
| `Ctrl+X` / `Ctrl+V` / `Ctrl+A` | Cortar / pegar / seleccionar todo |
| `Ctrl+Shift+B` | Mostrar u ocultar la barra lateral |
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
| `Ctrl+Q` | Salir |

En macOS los mismos atajos usan `⌘` en lugar de `Ctrl` (`⌘O`, `⇧⌘S`…), el modo sin distracciones es `⌃⌘F` y las pestañas también cambian con `⇧⌘[` / `⇧⌘]`. Todo está además en la barra de menús.

Listas, tablas, cita, tachado, exportación y cambio de idioma están en la paleta de comandos.

## Configuración

`~/.config/folio/config.toml` en Linux o `~/Library/Application Support/folio/config.toml` en macOS (todas las claves son opcionales):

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
install -Dm644 packaging/folio.1 ~/.local/share/man/man1/folio.1
folio --completions bash > ~/.local/share/bash-completion/completions/folio
```

El `.deb` ya instala la página de manual y el autocompletado de bash, zsh y fish.

El manifiesto de Flatpak está en `packaging/flatpak/` (ver las instrucciones en el propio archivo).

### macOS

Descarga `Folio-<versión>-macos-universal.dmg` desde Releases y arrastra Folio a Aplicaciones. Va firmado ad hoc, no con un Developer ID de Apple: la primera vez ábrelo con clic derecho → **Abrir** (o desde *Ajustes del Sistema → Privacidad y seguridad*).

Para compilarlo (necesita Rust y las Command Line Tools de Xcode):

```sh
packaging/macos/build-app.sh               # dist/Folio.app y .dmg para esta Mac
packaging/macos/build-app.sh --universal   # Apple Silicon + Intel
cp -R dist/Folio.app /Applications/
```

Con `SIGN_IDENTITY="Developer ID Application: …"` el script firma con hardened runtime para notarizar después con `xcrun notarytool`. El icono se regenera desde `packaging/macos/folio-macos.svg` con `packaging/macos/make-icns.sh`.

## Diagramas y fórmulas

- **Mermaid**: si tienes `mmdc` instalado (`npm i -g @mermaid-js/mermaid-cli`), los bloques ```` ```mermaid ```` se renderizan como SVG en la vista previa y en el HTML exportado. Sin él se muestran como código.
- **LaTeX**: no se renderiza; se ve como código.

## Limitaciones conocidas

- iced 0.14 no expone accesibilidad (AT-SPI ni la de AppKit): los lectores de pantalla, incluido VoiceOver, no funcionan. Hay contraste, zoom y teclado completo.
- macOS: no hay miniaturas de Quick Look (las miniaturas son solo para Linux) y el `.dmg` no está notarizado.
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
- `src/cli.rs`: argumentos de la línea de comandos, ayuda, autocompletado y separación de la terminal.
- `src/select.rs`: texto seleccionable de la vista de lectura (selección entre bloques y su texto plano o Markdown).
- `src/explorer.rs`, `src/icons.rs`: árbol de la carpeta abierta e iconos propios en SVG.
- `src/export.rs`, `src/diagram.rs`, `src/clipboard.rs`, `src/thumbnail.rs`, `src/instance.rs`, `src/watcher.rs`: exportación, Mermaid, imágenes, miniaturas, instancia única y recarga en vivo.
- `src/macos.rs`: integración con AppKit (menús, Apple Events de Finder, tema, idioma, portapapeles y apertura de enlaces). Solo se compila en macOS.
- `packaging/macos/`: `Info.plist`, icono y scripts del `.app`/`.dmg`.
- `packaging/completions/`, `packaging/folio.1`: autocompletado y página de manual.

Más decisiones y estado del plan en [`docs/PLAN.md`](docs/PLAN.md).

## Desarrollo

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

La CI de GitHub Actions ejecuta lo mismo en Linux y en macOS, compila en modo release y arma `Folio.app`.

## Licencia

MIT. Las fuentes incluidas (Inter y JetBrains Mono) usan la SIL Open Font License 1.1; ver `assets/fonts/LICENSES.md`.
