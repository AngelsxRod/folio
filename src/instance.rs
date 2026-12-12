//! Instancia única: si Folio ya está abierto, los archivos nuevos se envían a esa
//! instancia (por un socket Unix en el directorio de ejecución) y se abren como pestañas.

use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::stream;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

pub fn socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    base.join(format!("folio-{user}.sock"))
}

fn absolute(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| {
        std::env::current_dir()
            .map(|d| d.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    })
}

/// Envía las rutas a la instancia que ya está corriendo. `true` si había una.
pub fn forward(sock: &Path, paths: &[PathBuf]) -> bool {
    let Ok(mut s) = UnixStream::connect(sock) else {
        return false;
    };
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let mut msg = String::new();
    for p in paths {
        msg.push_str(&absolute(p).to_string_lossy());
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

fn accept_loop(l: UnixListener, tx: mpsc::UnboundedSender<Vec<PathBuf>>) {
    for conn in l.incoming().flatten() {
        let paths: Vec<PathBuf> = BufReader::new(conn)
            .lines()
            .map_while(Result::ok)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();
        if tx.unbounded_send(paths).is_err() {
            break;
        }
    }
}

/// Flujo de lotes de rutas recibidos de otros lanzamientos.
pub fn incoming() -> impl Stream<Item = Vec<PathBuf>> {
    stream::channel(8, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let listener = LISTENER.lock().unwrap().take();
        if let Some(l) = listener {
            std::thread::spawn(move || accept_loop(l, tx));
        }
        while let Some(paths) = rx.next().await {
            let _ = out.send(paths).await;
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
        let l = bind(&sock).expect("bind");
        let (tx, mut rx) = mpsc::unbounded();
        std::thread::spawn(move || accept_loop(l, tx));
        assert!(forward(
            &sock,
            &[PathBuf::from("/tmp/a.md"), PathBuf::from("/tmp/b.md")]
        ));
        let got = iced::futures::executor::block_on(rx.next()).unwrap();
        assert_eq!(got.len(), 2);
        assert!(got[0].ends_with("a.md") && got[1].ends_with("b.md"));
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
