mod app;
mod clipboard;
mod config;
mod diagram;
mod document;
mod export;
mod files;
mod format;
mod highlight;
mod history;
mod i18n;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod markdown_text;
mod palette;
mod search;
mod theme;
mod thumbnail;
mod ui;
mod watcher;

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = thumbnail::cli(&args) {
        std::process::exit(code);
    }
    app::run()
}
