mod app;
mod cli;
mod clipboard;
mod config;
mod diagram;
mod document;
mod explorer;
mod export;
mod files;
mod format;
mod highlight;
mod history;
mod i18n;
mod icons;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod markdown_text;
mod palette;
mod search;
mod select;
mod theme;
mod thumbnail;
mod ui;
mod watcher;

use cli::Action;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = thumbnail::cli(&args) {
        std::process::exit(code);
    }
    let lang = i18n::Lang::resolve(config::Config::load().language);
    let action = match cli::parse(&args, lang, &cli::disk_exists) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("folio: {}", e.0);
            eprintln!(
                "{}",
                match lang {
                    i18n::Lang::Es => "Prueba «folio --help» para ver las opciones.",
                    i18n::Lang::En => "Try 'folio --help' to see the options.",
                }
            );
            std::process::exit(2);
        }
    };
    let mut launch = match action {
        Action::Help => {
            print!("{}", cli::help(lang));
            return;
        }
        Action::Version => {
            println!("folio {}", cli::VERSION);
            return;
        }
        Action::Completions(sh) => {
            print!("{}", cli::completions(sh));
            return;
        }
        Action::Export {
            format,
            inputs,
            output,
        } => std::process::exit(cli::export(format, &inputs, output.as_deref(), lang)),
        Action::Open(l) => l,
    };
    cli::read_stdin(&mut launch);
    // Instancia única: si ya hay una abierta, le pasamos lo pedido y salimos.
    let sock = instance::socket_path();
    if instance::forward(&sock, &instance::requests(&launch)) {
        return;
    }
    // Desde una terminal, Folio se relanza en segundo plano para que se pueda cerrar.
    if !launch.foreground
        && std::env::var_os("FOLIO_FOREGROUND").is_none()
        && cli::from_terminal()
        && cli::detach(&args, launch.text.as_deref())
    {
        return;
    }
    if let Err(e) = app::run(launch, sock) {
        eprintln!("folio: {e}");
        std::process::exit(1);
    }
}
