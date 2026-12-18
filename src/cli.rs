//! Línea de comandos: separa las opciones (todo lo que empieza por `-`) de los
//! archivos, separa el proceso de la terminal y exporta sin abrir ventana.

use crate::config::ModePref;
use crate::i18n::Lang;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Qué abrir en la ventana.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Un archivo, opcionalmente en una línea (contada desde 1).
    File { path: PathBuf, line: Option<usize> },
    /// Una carpeta: se muestra en el explorador.
    Folder(PathBuf),
}

/// Lanzamiento de la interfaz con lo que haya pedido la línea de comandos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Launch {
    pub targets: Vec<Target>,
    pub mode: Option<ModePref>,
    pub new_doc: bool,
    pub stdin: bool,
    pub foreground: bool,
    /// Texto leído de la entrada estándar (`-`).
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Pdf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Help,
    Version,
    Completions(Shell),
    Export {
        format: ExportFormat,
        inputs: Vec<PathBuf>,
        output: Option<PathBuf>,
    },
    Open(Launch),
}

/// Error de uso: mensaje para el usuario (se sale con código 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

fn msg(lang: Lang, es: &str, en: &str) -> String {
    match lang {
        Lang::Es => es.to_string(),
        Lang::En => en.to_string(),
    }
}

/// Interpreta los argumentos (sin el nombre del programa). `exists` dice si una ruta
/// existe; se pasa como parámetro para poder probarlo sin tocar el disco.
pub fn parse(
    args: &[String],
    lang: Lang,
    exists: &dyn Fn(&Path) -> Option<bool>,
) -> Result<Action, UsageError> {
    let mut launch = Launch::default();
    let mut export: Option<ExportFormat> = None;
    let mut output: Option<PathBuf> = None;
    let mut files: Vec<String> = Vec::new();
    let mut only_files = false;
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if only_files {
            files.push(a.clone());
            continue;
        }
        // macOS antiguos pasan `-psn_…` al abrir desde Finder.
        if a.starts_with("-psn_") {
            continue;
        }
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        let mut value = |name: &str| -> Result<String, UsageError> {
            inline
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| {
                    UsageError(match lang {
                        Lang::Es => format!("falta el valor de {name}"),
                        Lang::En => format!("missing value for {name}"),
                    })
                })
        };
        match flag {
            "--" => only_files = true,
            "-" => launch.stdin = true,
            "-h" | "--help" => return Ok(Action::Help),
            "-V" | "-v" | "--version" => return Ok(Action::Version),
            "-f" | "--foreground" => launch.foreground = true,
            "-n" | "--new" => launch.new_doc = true,
            "-r" | "--read" => launch.mode = Some(ModePref::Read),
            "-e" | "--edit" => launch.mode = Some(ModePref::Edit),
            "-s" | "--split" => launch.mode = Some(ModePref::Split),
            "--export" => {
                let v = value("--export")?;
                export = Some(match v.to_lowercase().as_str() {
                    "html" => ExportFormat::Html,
                    "pdf" => ExportFormat::Pdf,
                    _ => {
                        return Err(UsageError(match lang {
                            Lang::Es => format!("formato de exportación desconocido: {v} (usa html o pdf)"),
                            Lang::En => format!("unknown export format: {v} (use html or pdf)"),
                        }))
                    }
                });
            }
            "-o" | "--output" => output = Some(PathBuf::from(value("--output")?)),
            "--completions" => {
                let v = value("--completions")?;
                let sh = match v.as_str() {
                    "bash" => Shell::Bash,
                    "zsh" => Shell::Zsh,
                    "fish" => Shell::Fish,
                    _ => {
                        return Err(UsageError(match lang {
                            Lang::Es => format!("shell no soportada: {v} (usa bash, zsh o fish)"),
                            Lang::En => format!("unsupported shell: {v} (use bash, zsh or fish)"),
                        }))
                    }
                };
                return Ok(Action::Completions(sh));
            }
            f if f.starts_with('-') => {
                return Err(UsageError(match lang {
                    Lang::Es => format!(
                        "opción desconocida: {a}\nPara abrir un archivo cuyo nombre empieza por «-», usa: folio -- {a}"
                    ),
                    Lang::En => format!(
                        "unknown option: {a}\nTo open a file whose name starts with '-', use: folio -- {a}"
                    ),
                }))
            }
            _ => files.push(a.clone()),
        }
    }

    if let Some(format) = export {
        if launch.stdin {
            return Err(UsageError(msg(
                lang,
                "--export no lee de la entrada estándar; indica un archivo",
                "--export does not read standard input; give a file",
            )));
        }
        if files.is_empty() {
            return Err(UsageError(msg(
                lang,
                "--export necesita al menos un archivo",
                "--export needs at least one file",
            )));
        }
        if output.is_some() && files.len() > 1 {
            return Err(UsageError(msg(
                lang,
                "--output solo se puede usar con un archivo",
                "--output can only be used with one file",
            )));
        }
        return Ok(Action::Export {
            format,
            inputs: files.into_iter().map(PathBuf::from).collect(),
            output,
        });
    }
    if output.is_some() {
        return Err(UsageError(msg(
            lang,
            "--output solo tiene sentido con --export",
            "--output only makes sense with --export",
        )));
    }

    for f in files {
        launch.targets.push(target(&f, exists));
    }
    Ok(Action::Open(launch))
}

/// `notas.md:42` abre en la línea 42, salvo que exista un archivo llamado así.
fn target(arg: &str, exists: &dyn Fn(&Path) -> Option<bool>) -> Target {
    let p = PathBuf::from(arg);
    match exists(&p) {
        Some(true) => return Target::Folder(p),
        Some(false) => {
            return Target::File {
                path: p,
                line: None,
            }
        }
        None => {}
    }
    // `archivo:línea` o `archivo:línea:columna` (como lo imprimen grep y los compiladores).
    let mut rest = arg;
    let mut nums = Vec::new();
    while let Some((head, tail)) = rest.rsplit_once(':') {
        match tail.parse::<usize>() {
            Ok(n) if !head.is_empty() && nums.len() < 2 => {
                nums.push(n);
                rest = head;
            }
            _ => break,
        }
    }
    if let Some(line) = nums.last().copied() {
        let base = PathBuf::from(rest);
        if exists(&base) == Some(false) {
            return Target::File {
                path: base,
                line: Some(line.max(1)),
            };
        }
    }
    Target::File {
        path: p,
        line: None,
    }
}

/// `Some(true)` carpeta, `Some(false)` archivo, `None` no existe.
pub fn disk_exists(p: &Path) -> Option<bool> {
    std::fs::metadata(p).ok().map(|m| m.is_dir())
}

pub fn help(lang: Lang) -> String {
    match lang {
        Lang::Es => format!(
            "Folio {VERSION}: visor y editor de Markdown

Uso:
  folio [OPCIONES] [ARCHIVO[:LÍNEA] | CARPETA | -]...
  folio --export html|pdf ARCHIVO... [-o SALIDA]

Desde una terminal, Folio se separa de ella: puedes cerrarla y la ventana sigue abierta.
Si Folio ya está abierto, los archivos llegan a esa ventana como pestañas nuevas.

Opciones:
  -h, --help              Muestra esta ayuda
  -V, --version           Muestra la versión
  -f, --foreground        Se queda en la terminal (útil para ver mensajes de error)
  -n, --new               Abre un documento vacío
  -r, --read              Abre los archivos en modo lectura
  -e, --edit              Abre los archivos en modo edición
  -s, --split             Abre los archivos en vista dividida
      --export FORMATO    Exporta a html o pdf sin abrir la ventana
  -o, --output RUTA       Archivo de salida de --export (por defecto, junto al original)
      --completions SHELL Imprime el autocompletado para bash, zsh o fish
  -                       Lee el documento de la entrada estándar
  --                      Lo que sigue son archivos, aunque empiecen por «-»

Ejemplos:
  folio notas.md            Abre notas.md
  folio notas.md:42         Abre notas.md en la línea 42
  folio .                   Muestra la carpeta actual en el explorador
  cat README.md | folio -   Abre lo que llega por la tubería
  folio --export pdf a.md   Crea a.pdf
"
        ),
        Lang::En => format!(
            "Folio {VERSION}: Markdown viewer and editor

Usage:
  folio [OPTIONS] [FILE[:LINE] | FOLDER | -]...
  folio --export html|pdf FILE... [-o OUTPUT]

When started from a terminal, Folio detaches from it: you can close the terminal and the
window stays open. If Folio is already running, files open as new tabs in that window.

Options:
  -h, --help              Show this help
  -V, --version           Show the version
  -f, --foreground        Stay attached to the terminal (useful to see error messages)
  -n, --new               Open an empty document
  -r, --read              Open files in reading mode
  -e, --edit              Open files in editing mode
  -s, --split             Open files in split view
      --export FORMAT     Export to html or pdf without opening a window
  -o, --output PATH       Output file for --export (next to the original by default)
      --completions SHELL Print shell completion for bash, zsh or fish
  -                       Read the document from standard input
  --                      Everything after this is a file, even if it starts with '-'

Examples:
  folio notes.md            Open notes.md
  folio notes.md:42         Open notes.md at line 42
  folio .                   Show the current folder in the explorer
  cat README.md | folio -   Open what comes through the pipe
  folio --export pdf a.md   Create a.pdf
"
        ),
    }
}

pub fn completions(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash => include_str!("../packaging/completions/folio.bash"),
        Shell::Zsh => include_str!("../packaging/completions/_folio"),
        Shell::Fish => include_str!("../packaging/completions/folio.fish"),
    }
}

fn export_path(input: &Path, format: ExportFormat) -> PathBuf {
    input.with_extension(match format {
        ExportFormat::Html => "html",
        ExportFormat::Pdf => "pdf",
    })
}

/// Exporta sin abrir ventana. Devuelve el código de salida.
pub fn export(format: ExportFormat, inputs: &[PathBuf], output: Option<&Path>, lang: Lang) -> i32 {
    let mut code = 0;
    for input in inputs {
        let text = match crate::files::read_text(input) {
            Ok(t) => t,
            Err(e) => {
                eprintln!(
                    "folio: {} {}: {e}",
                    msg(lang, "no se pudo leer", "could not read"),
                    input.display()
                );
                code = 1;
                continue;
            }
        };
        let out = output
            .map(Path::to_path_buf)
            .unwrap_or_else(|| export_path(input, format));
        if out == *input {
            eprintln!(
                "folio: {}",
                msg(
                    lang,
                    "la salida no puede ser el mismo archivo de entrada",
                    "the output cannot be the input file"
                )
            );
            code = 1;
            continue;
        }
        let title = input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Folio".into());
        let bytes = match format {
            ExportFormat::Html => crate::export::to_html(&title, &text).into_bytes(),
            ExportFormat::Pdf => {
                let (_, body) = crate::markdown_text::split_frontmatter(&text);
                crate::export::to_pdf(&title, body)
            }
        };
        match crate::files::write_atomic_bytes(&out, &bytes) {
            Ok(()) => println!("{}", out.display()),
            Err(e) => {
                eprintln!(
                    "folio: {} {}: {e}",
                    msg(lang, "no se pudo escribir", "could not write"),
                    out.display()
                );
                code = 1;
            }
        }
    }
    code
}

/// Lee la entrada estándar si se pidió con `-` y no es una terminal.
pub fn read_stdin(launch: &mut Launch) {
    if !launch.stdin || launch.text.is_some() {
        return;
    }
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return;
    }
    let mut buf = Vec::new();
    if stdin.read_to_end(&mut buf).is_ok() {
        launch.text = Some(String::from_utf8_lossy(&buf).into_owned());
    }
}

/// ¿Se lanzó desde una terminal? Entonces hay que soltarla.
pub fn from_terminal() -> bool {
    std::io::stdout().is_terminal()
        || std::io::stderr().is_terminal()
        || std::io::stdin().is_terminal()
}

/// Relanza Folio en segundo plano, en su propia sesión y sin terminal, y devuelve
/// `true` si lo consiguió (el proceso actual debe terminar). Los mensajes del proceso
/// nuevo van a `folio.log` en el directorio de estado.
pub fn detach(args: &[String], text: Option<&str>) -> bool {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    // En una AppImage el ejecutable vive en un montaje que desaparece cuando termina
    // el proceso que lo lanzó: hay que relanzar la AppImage, no el binario de dentro.
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| std::env::current_exe().ok());
    let Some(exe) = exe else {
        return false;
    };
    let log = crate::files::state_dir().join("folio.log");
    let _ = std::fs::create_dir_all(crate::files::state_dir());
    let out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let err = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut cmd = Command::new(exe);
    cmd.arg("--foreground")
        .args(args)
        .stdin(if text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(out)
        .stderr(err);
    // SAFETY: `setsid` es async-signal-safe; separa al hijo de la sesión de la terminal
    // para que no reciba SIGHUP al cerrarla.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    match cmd.spawn() {
        Ok(mut child) => {
            if let (Some(t), Some(mut pipe)) = (text, child.stdin.take()) {
                let _ = pipe.write_all(t.as_bytes());
            }
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(p: &Path) -> Option<bool> {
        match p.to_str()? {
            "notas.md" | "-raro.md" | "a.md" | "b.md" | "c:1.md" => Some(false),
            "docs" | "." => Some(true),
            _ => None,
        }
    }

    fn run(args: &[&str]) -> Result<Action, UsageError> {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse(&v, Lang::Es, &fake)
    }

    fn open(args: &[&str]) -> Launch {
        match run(args) {
            Ok(Action::Open(l)) => l,
            other => panic!("se esperaba abrir: {other:?}"),
        }
    }

    #[test]
    fn version_y_ayuda_no_son_archivos() {
        assert_eq!(run(&["--version"]), Ok(Action::Version));
        assert_eq!(run(&["-V"]), Ok(Action::Version));
        assert_eq!(run(&["--help"]), Ok(Action::Help));
        assert_eq!(run(&["a.md", "-h"]), Ok(Action::Help));
    }

    #[test]
    fn opciones_desconocidas_son_un_error() {
        let e = run(&["--versoin"]).unwrap_err();
        assert!(e.0.contains("--versoin"));
        assert!(run(&["-x"]).is_err());
    }

    #[test]
    fn doble_guion_abre_archivos_con_guion() {
        let l = open(&["--", "-raro.md"]);
        assert_eq!(
            l.targets,
            vec![Target::File {
                path: "-raro.md".into(),
                line: None
            }]
        );
    }

    #[test]
    fn linea_al_final_del_nombre() {
        let l = open(&["notas.md:42", "notas.md:7:3"]);
        assert_eq!(
            l.targets,
            vec![
                Target::File {
                    path: "notas.md".into(),
                    line: Some(42)
                },
                Target::File {
                    path: "notas.md".into(),
                    line: Some(7)
                },
            ]
        );
        // Si existe un archivo con «:» en el nombre, se respeta.
        assert_eq!(
            open(&["c:1.md"]).targets,
            vec![Target::File {
                path: "c:1.md".into(),
                line: None
            }]
        );
    }

    #[test]
    fn carpetas_modos_y_entrada_estandar() {
        let l = open(&["-e", "--foreground", ".", "-", "--new"]);
        assert_eq!(l.mode, Some(ModePref::Edit));
        assert!(l.foreground && l.stdin && l.new_doc);
        assert_eq!(l.targets, vec![Target::Folder(".".into())]);
    }

    #[test]
    fn exportar_sin_ventana() {
        assert_eq!(
            run(&["--export", "pdf", "a.md", "b.md"]),
            Ok(Action::Export {
                format: ExportFormat::Pdf,
                inputs: vec!["a.md".into(), "b.md".into()],
                output: None
            })
        );
        assert_eq!(
            run(&["--export=html", "a.md", "-o", "x.html"]),
            Ok(Action::Export {
                format: ExportFormat::Html,
                inputs: vec!["a.md".into()],
                output: Some("x.html".into())
            })
        );
        assert!(run(&["--export", "doc", "a.md"]).is_err());
        assert!(run(&["--export", "pdf"]).is_err());
        assert!(run(&["--export", "pdf", "a.md", "b.md", "-o", "x"]).is_err());
        assert!(run(&["-o", "x", "a.md"]).is_err());
    }

    #[test]
    fn autocompletado() {
        assert_eq!(
            run(&["--completions", "zsh"]),
            Ok(Action::Completions(Shell::Zsh))
        );
        assert!(run(&["--completions", "tcsh"]).is_err());
        for sh in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            assert!(completions(sh).contains("--export"));
        }
    }

    #[test]
    fn exportar_de_verdad() {
        let dir = std::env::temp_dir().join(format!("folio-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let md = dir.join("doc.md");
        std::fs::write(&md, "# Hola\n\nTexto.").unwrap();
        assert_eq!(
            export(
                ExportFormat::Html,
                std::slice::from_ref(&md),
                None,
                Lang::Es
            ),
            0
        );
        let html = std::fs::read_to_string(dir.join("doc.html")).unwrap();
        assert!(html.contains("Hola"));
        assert_eq!(
            export(ExportFormat::Pdf, std::slice::from_ref(&md), None, Lang::Es),
            0
        );
        assert!(std::fs::read(dir.join("doc.pdf"))
            .unwrap()
            .starts_with(b"%PDF"));
        assert_eq!(
            export(ExportFormat::Html, &[dir.join("no.md")], None, Lang::Es),
            1
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
