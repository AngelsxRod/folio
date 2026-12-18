//! Instancia única: si Folio ya está abierto, los archivos nuevos se envían a esa
//! instancia (por un socket Unix en el directorio de ejecución) y se abren como pestañas.
//!
//! Protocolo: una petición por línea. Una ruta absoluta sola abre ese archivo (es el
//! formato de versiones anteriores); las demás peticiones empiezan por `\u{1}` y llevan
//! sus campos separados por tabuladores.

use crate::cli::{Launch, Target};
use crate::config::ModePref;
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::stream;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Lo que un lanzamiento pide a la ventana abierta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Open {
        path: PathBuf,
        line: Option<usize>,
        mode: Option<ModePref>,
    },
    Folder(PathBuf),
    New {
        mode: Option<ModePref>,
        text: Option<String>,
    },
}

const MARK: char = '\u{1}';

fn mode_code(m: Option<ModePref>) -> &'static str {
    match m {
        Some(ModePref::Read) => "r",
        Some(ModePref::Edit) => "e",
        Some(ModePref::Split) => "s",
        None => "-",
    }
}

fn mode_from(s: &str) -> Option<ModePref> {
    match s {
        "r" => Some(ModePref::Read),
        "e" => Some(ModePref::Edit),
        "s" => Some(ModePref::Split),
        _ => None,
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

impl Request {
    pub fn encode(&self) -> String {
        match self {
            Request::Open {
                path,
                line: None,
                mode: None,
            } => escape(&path.to_string_lossy()),
            Request::Open { path, line, mode } => format!(
                "{MARK}open\t{}\t{}\t{}",
                mode_code(*mode),
                line.unwrap_or(0),
                escape(&path.to_string_lossy())
            ),
            Request::Folder(p) => format!("{MARK}folder\t{}", escape(&p.to_string_lossy())),
            Request::New { mode, text } => format!(
                "{MARK}new\t{}\t{}",
                mode_code(*mode),
                text.as_deref().map(escape).unwrap_or_default()
            ),
        }
    }

    pub fn decode(line: &str) -> Option<Request> {
        let Some(rest) = line.strip_prefix(MARK) else {
            return (!line.is_empty()).then(|| Request::Open {
                path: PathBuf::from(unescape(line)),
                line: None,
                mode: None,
            });
        };
        let f: Vec<&str> = rest.split('\t').collect();
        match f.as_slice() {
            ["open", m, l, p] => Some(Request::Open {
                path: PathBuf::from(unescape(p)),
                line: l.parse().ok().filter(|n| *n > 0),
                mode: mode_from(m),
            }),
            ["folder", p] => Some(Request::Folder(PathBuf::from(unescape(p)))),
            ["new", m, t] => Some(Request::New {
                mode: mode_from(m),
                text: (!t.is_empty()).then(|| unescape(t)),
            }),
            _ => None,
        }
    }
}

/// Traduce un lanzamiento a peticiones con rutas absolutas.
pub fn requests(l: &Launch) -> Vec<Request> {
    let mut out: Vec<Request> = l
        .targets
        .iter()
        .map(|t| match t {
            Target::File { path, line } => Request::Open {
                path: absolute(path),
                line: *line,
                mode: l.mode,
            },
            Target::Folder(p) => Request::Folder(absolute(p)),
        })
        .collect();
    if l.text.is_some() || l.new_doc {
        if let Some(t) = &l.text {
            out.push(Request::New {
                mode: l.mode,
                text: Some(t.clone()),
            });
        }
        if l.new_doc {
            out.push(Request::New {
                mode: l.mode,
                text: None,
            });
        }
    }
    out
}

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

pub fn socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    base.join(format!("folio-{user}.sock"))
}

pub fn absolute(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| {
        std::env::current_dir()
            .map(|d| d.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    })
}

/// Envía las peticiones a la instancia que ya está corriendo. `true` si había una.
pub fn forward(sock: &Path, reqs: &[Request]) -> bool {
    let Ok(mut s) = UnixStream::connect(sock) else {
        return false;
    };
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let mut msg = String::new();
    for r in reqs {
        msg.push_str(&r.encode());
        msg.push('\n');
    }
    s.write_all(msg.as_bytes()).is_ok()
}

/// Ocupa el socket para recibir archivos de futuros lanzamientos.
/// Elimina un socket huérfano de una ejecución anterior que no terminó bien.
pub fn bind(sock: &Path) -> Option<UnixListener> {
    if sock.exists() && UnixStream::connect(sock).is_err() {
        let _ = std::fs::remove_file(sock);
    }
    UnixListener::bind(sock).ok()
}

pub fn install(listener: UnixListener) {
    *LISTENER.lock().unwrap() = Some(listener);
}

fn accept_loop(l: UnixListener, tx: mpsc::UnboundedSender<Vec<Request>>) {
    for conn in l.incoming().flatten() {
        let reqs: Vec<Request> = BufReader::new(conn)
            .lines()
            .map_while(Result::ok)
            .filter_map(|l| Request::decode(&l))
            .collect();
        if tx.unbounded_send(reqs).is_err() {
            break;
        }
    }
}

/// Flujo de lotes de peticiones recibidos de otros lanzamientos.
pub fn incoming() -> impl Stream<Item = Vec<Request>> {
    stream::channel(8, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let listener = LISTENER.lock().unwrap().take();
        if let Some(l) = listener {
            std::thread::spawn(move || accept_loop(l, tx));
        }
        while let Some(reqs) = rx.next().await {
            let _ = out.send(reqs).await;
        }
        std::future::pending::<()>().await
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_segunda_instancia_reenvia_y_la_primera_recibe() {
        let sock = std::env::temp_dir().join(format!("folio-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        assert!(!forward(&sock, &[]), "sin instancia no debe conectar");
        // Una ruta sola sigue siendo el formato antiguo.
        assert_eq!(
            Request::decode("/tmp/x.md"),
            Some(Request::Open {
                path: "/tmp/x.md".into(),
                line: None,
                mode: None
            })
        );
        let l = bind(&sock).expect("bind");
        let (tx, mut rx) = mpsc::unbounded();
        std::thread::spawn(move || accept_loop(l, tx));
        let open = |p: &str| Request::Open {
            path: PathBuf::from(p),
            line: None,
            mode: None,
        };
        let sent = vec![
            open("/tmp/a.md"),
            Request::Open {
                path: "/tmp/b.md".into(),
                line: Some(42),
                mode: Some(ModePref::Edit),
            },
            Request::Folder("/tmp".into()),
            Request::New {
                mode: None,
                text: Some("# Hola\n\ttab \\ fin\r\n".into()),
            },
            Request::New {
                mode: Some(ModePref::Split),
                text: None,
            },
        ];
        assert!(forward(&sock, &sent));
        let got = iced::futures::executor::block_on(rx.next()).unwrap();
        assert_eq!(got, sent);
        let _ = std::fs::remove_file(&sock);
    }

    #[test]
    fn socket_huerfano_se_reutiliza() {
        let sock = std::env::temp_dir().join(format!("folio-stale-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        drop(UnixListener::bind(&sock).unwrap()); // queda el archivo, sin nadie escuchando
        assert!(sock.exists());
        assert!(bind(&sock).is_some());
        let _ = std::fs::remove_file(&sock);
    }
}
