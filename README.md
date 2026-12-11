# Folio

Visor de Markdown **nativo** para Linux, escrito en Rust. Sin Electron, sin WebView, sin GTK/libadwaita: la interfaz está hecha con [iced](https://iced.rs) y se renderiza con la GPU.

Una sola vista limpia: abres un `.md` y lo lees, con una columna centrada de ~720 px, tipografía cuidada y un tema claro/oscuro propio.

![Folio en modo claro](docs/captura-claro.png)

## Características

- Render de Markdown (GFM): títulos, listas, tareas, tablas, citas, código con resaltado, imágenes y enlaces.
- **Recarga en vivo**: guarda el archivo en tu editor y Folio se actualiza al instante.
- Tema claro y oscuro propios; arranca con el del sistema.
- Abrir por argumento, con diálogo nativo o arrastrando el archivo a la ventana.
- Barra de título integrada y discreta; la ventana se redimensiona desde los bordes.
- Los enlaces se abren en el navegador (`xdg-open`).

## Atajos

| Atajo                | Acción                    |
| -------------------- | ------------------------- |
| `Ctrl+O`             | Abrir archivo             |
| `Ctrl++` / `Ctrl+-`  | Aumentar / reducir zoom   |
| `Ctrl+0`             | Restablecer zoom          |
| `Ctrl+D`             | Cambiar tema claro/oscuro |

## Compilar y ejecutar

Necesitas [Rust](https://rustup.rs) (edición 2021).

```sh
cargo run --release -- assets/ejemplo.md
```

El binario queda en `target/release/folio`.

### Asociar `.md` con Folio

```sh
install -Dm755 target/release/folio ~/.local/bin/folio
install -Dm644 packaging/folio.desktop ~/.local/share/applications/folio.desktop
xdg-mime default folio.desktop text/markdown
```

## Estructura

- `src/main.rs`: punto de entrada.
- `src/app.rs`: estado, mensajes, vista y atajos.
- `src/theme.rs`: temas claro/oscuro y detección del sistema.
- `src/watcher.rs`: recarga en vivo con `notify`.

## Estado

MVP funcional. Fuera de alcance por ahora: edición, pestañas, búsqueda, índice lateral y exportar a PDF. Más decisiones en [`docs/PLAN.md`](docs/PLAN.md).

## Licencia

MIT
