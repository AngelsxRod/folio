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

# Soporte nativo para macOS (diciembre de 2026)

Folio compila y corre en macOS con el mismo código; lo específico de la plataforma vive en `src/macos.rs` (bajo `cfg(target_os = "macos")`) y en `packaging/macos/`.

- **Ventana**: decoraciones del sistema con barra de título transparente y contenido a pantalla completa (`fullsize_content_view`). La barra propia deja hueco a los semáforos y centra el título; sin bordes de redimensionado propios. En Linux sigue la decoración propia.
- **Cierre**: `exit_on_close_request: false` y `window::close_requests()` → `try_quit` en ambas plataformas (antes Alt+F4 en Linux cerraba sin pasar por la confirmación).
- **Menús**: barra de menús nativa construida con `objc2-app-kit`, que sustituye la de winit al terminar el arranque. Sus acciones son los mismos `Cmd` de la paleta y llegan a iced por un canal (`macos::events`). Cortar/copiar/pegar/seleccionar todo reenvían la pulsación ⌘ a la vista de winit para que las resuelva el widget enfocado. Se reconstruye al cambiar de idioma.
- **Atajos**: `Modifiers::command()` (⌘ en Mac, Ctrl en Linux). La paleta muestra la notación de Mac (`palette::to_mac`).
- **Finder**: winit no deja sustituir su delegado de `NSApplication`, así que se instala un manejador de Apple Events (`odoc` y `quit`) en `NSApplicationWillFinishLaunchingNotification`, como recomienda Apple. `Info.plist` declara `net.daringfireball.markdown` (rango *Default*) y texto plano (*Alternate*).
- **Sistema**: tema por `NSApp.effectiveAppearance`, idioma por `AppleLanguages` cuando no hay variables de locale, imágenes del portapapeles con `NSPasteboard` (PNG, o TIFF convertido) y enlaces con `NSWorkspace`.
- **Empaquetado**: `packaging/macos/build-app.sh` arma `Folio.app` y `.dmg` (opcionalmente universal) con firma ad hoc o Developer ID. CI y release tienen un job en `macos-latest`.

## Verificado en macOS (Apple Silicon, macOS 27)

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (también con `--target x86_64-unknown-linux-gnu`), `cargo test` y `build-app.sh` (normal y `--universal`) limpios.
- `open -a Folio.app archivo.md` abre el documento (Apple Event `odoc`); con la app abierta, un segundo archivo llega como pestaña; `osascript … to quit` pasa por `try_quit` y guarda la sesión.

## Sin verificar en macOS

- Aspecto en pantalla (semáforos, título, menús), atajos y copiar/pegar del menú: no se pudo capturar la ventana porque faltaba el permiso de grabación de pantalla.
- Intel (el binario universal se compila pero no se ejecutó en una Mac Intel), macOS 11–14, notarización.

# CLI, selección en lectura, rediseño y explorador (diciembre de 2026)

Peticiones: poder cerrar la terminal tras `folio archivo.md`; que `folio --version` y similares sean opciones y no archivos; seleccionar y copiar texto en modo lectura con un menú contextual; arreglar el contador de «Sin título»; una interfaz más cuidada «parecida a Notion, sin copiarla»; y una «toolbar como la de VS Code».

- **CLI** (`src/cli.rs`): parser propio sin dependencias. Todo lo que empieza por `-` es una opción; una desconocida da error con la pista de usar `--`. Opciones: `--help`, `--version`, `--foreground`, `--new`, `--read`, `--edit`, `--split`, `--export html|pdf [-o]`, `--completions bash|zsh|fish`, `-` (stdin) y `archivo:LÍNEA` (solo si el archivo con ese sufijo no existe). Ayuda en español o inglés según el locale.
- **Soltar la terminal**: si stdin, stdout o stderr es una terminal y no hay `--foreground` ni `FOLIO_FOREGROUND`, Folio se relanza con `setsid` en un proceso nuevo (su salida va a `folio.log` en el directorio de estado; en una AppImage se relanza la AppImage) y el original termina. Así no lo cierra el `SIGHUP` de la terminal y no ensucia su salida. Si ya hay una instancia, los archivos se reenvían por el socket sin lanzar nada.
- **Instancia única** (`src/instance.rs`): el protocolo pasa de rutas sueltas a peticiones (`Open` con modo y línea, `Folder`, `New` con texto), para que las opciones lleguen también a la ventana ya abierta.
- **Selección en lectura** (`src/select.rs`): widget de texto propio (iced 0.14 no permite seleccionar texto en `rich_text`). Cada bloque del documento se registra en orden con su texto plano, su prefijo Markdown y cómo se une con el siguiente; la selección es un par (bloque, desplazamiento) que puede cruzar bloques. Arrastre, doble clic (palabra), triple clic (bloque), `Shift`+clic, `Ctrl+A`. En Linux también se escribe en la selección primaria.
- **Menú contextual y menús**: dibujados con iced en capas de un `stack`. Pegar se habilita leyendo el portapapeles al abrir el menú. **Desviación**: «Copiar» copia texto plano (lo esperable al pegar en cualquier sitio) y se añade «Copiar como Markdown» (`Ctrl+Shift+C`) para quien quiera el formato. Cortar queda deshabilitado en lectura. Extras: «Buscar selección», «Abrir/Copiar enlace» sobre enlaces y botón de copiar en los bloques de código.
- **«Sin título N»**: el número ya no es un contador que solo crece; se usa el menor número libre entre las pestañas abiertas (`lowest_free`, con test).
- **«Toolbar como VS Code»**: se interpretó como el conjunto de VS Code: barra de menús (Archivo, Editar, Ver, Formato, Ayuda) en la barra de título, barra de actividad a la izquierda (Explorador, Índice, Buscar, Ajustes) y una barra lateral con «Editores abiertos» y el árbol de la carpeta (`folio .`, Archivo → Abrir carpeta). La carpeta y el panel visible se guardan en la sesión. En macOS se mantiene la barra de menús nativa, con las entradas nuevas.
- **Rediseño** (`src/theme.rs`, `src/ui.rs`, `src/icons.rs`): paleta cálida y neutra (blanco y gris piedra en claro; gris carbón en oscuro), acento azul, sin líneas bajo los títulos, más aire entre bloques, interlineado 1,65, columna de lectura más ancha, iconos SVG propios de trazo fino, pestañas con icono, ruta del documento, selector Lectura/Edición/Dividida segmentado, menús y paneles con sombra suave, tooltips en los iconos y pantalla de bienvenida con acciones y recientes con su carpeta.
- **Empaquetado**: `packaging/folio.1` (página de manual) y `packaging/completions/`; el `.deb` los instala.

## Verificado (Linux, Xvfb con tiny-skia)

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (también con `--target aarch64-apple-darwin`), `cargo test` (106) y `cargo build --release`.
- Selección por arrastre entre varios bloques, doble y triple clic, menú contextual (Pegar y Cortar deshabilitados cuando toca), copiar en texto plano y como Markdown, pegar en otra pestaña, menú sobre un enlace.
- Cerrar y abrir «Sin título» varias veces (con la `x` y con `Ctrl+W`) deja siempre «Sin título 1».
- Menús de la barra de título (abrir con clic y cambiar de menú pasando el ratón), explorador, índice, tema oscuro, Acerca de.
- CLI: `--version`, `--help`, opción desconocida (sale con código 2), `--export html`, `-` y `archivo:línea --edit` reenviados a la ventana abierta, y que el proceso se suelta de la terminal (vuelve en ~25 ms y la ventana sigue en su propia sesión).
- Se corrigió un cierre del renderizador por software al desplazar sobre tablas (las celdas medían infinito dentro del `scrollable` horizontal).

## Sin verificar

- macOS en pantalla: compila y pasa clippy para `aarch64-apple-darwin`, pero no se ha ejecutado en una Mac; falta comprobar el menú contextual, la selección y los menús nativos nuevos (Abrir carpeta, Copiar como Markdown, Barra lateral, Explorador).
- Wayland real y GPU (las pruebas fueron en X11 con tiny-skia).
- Soltar la terminal en macOS (usa el mismo `setsid`; no se ha probado).
