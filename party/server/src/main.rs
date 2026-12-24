#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match linux::run(&words) {
        Ok(text) => {
            print!("{text}");
            std::process::ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("The party server runs on Linux only.");
}

#[cfg(target_os = "linux")]
mod linux {
    use poe2_autobuild_party::{control, parties::VERSION, server, settings::Settings};
    use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
    use tokio::signal::unix::{SignalKind, signal};
    use tokio::sync::watch;

    pub fn run(words: &[String]) -> Result<String, String> {
        let settings = Settings::read(|name| std::env::var(name).ok())?;
        match words.first().map(String::as_str) {
            None => serve(settings).map(|()| String::new()),
            Some("help" | "--help" | "-h") => Ok(control::HELP.into()),
            Some("version" | "--version") => Ok(format!("{VERSION}\n")),
            Some(_) => control::ask(&settings.data, words).map(|t| t + "\n"),
        }
    }
    fn serve(settings: Settings) -> Result<(), String> {
        let port = settings.port;
        // One listener takes both kinds of addresses, unless the system has no IPv6.
        let listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, port)).or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)));
        let listener = listener.map_err(|e| format!("Port {port} cannot be used: {e}"))?;
        let folder = settings.data.display().to_string();
        let work = async {
            let (tell, stop) = watch::channel(false);
            let (mut end, mut interrupt) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
            tokio::task::spawn_local(async move {
                tokio::select! { _ = end.recv() => {}, _ = interrupt.recv() => {} }
                let _ = tell.send(true);
            });
            server::run(listener, settings, stop).await
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default());
        runtime.and_then(|r| r.block_on(work)).map_err(|e| format!("The server cannot run with the folder {folder}: {e}"))
    }
}
