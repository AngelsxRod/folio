//! Recarga en vivo del archivo abierto (notify).

use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::stream;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};

/// Emite `()` cada vez que cambia el archivo (mira el directorio padre para
/// sobrevivir a guardados atómicos que reemplazan el archivo).
pub fn watch(path: &Path) -> impl Stream<Item = ()> {
    let path = path.to_path_buf();
    stream::channel(8, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let target = path.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if ev.paths.iter().any(|p| p.file_name() == target.file_name())
                    && !ev.kind.is_access()
                {
                    let _ = tx.unbounded_send(());
                }
            }
        });
        let Ok(mut watcher): Result<RecommendedWatcher, _> = watcher else {
            return std::future::pending().await;
        };
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let dir = if dir.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            dir
        };
        if watcher.watch(&dir, RecursiveMode::NonRecursive).is_err() {
            return std::future::pending().await;
        }
        while rx.next().await.is_some() {
            // Pequeño debounce: agrupa ráfagas de eventos.
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            while rx.try_recv().is_ok() {}
            let _ = out.send(()).await;
        }
    })
}
