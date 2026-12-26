//! Per-user Windows companion process.

mod protocol;
#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1
        || !matches!(
            args[0].as_str(),
            "run" | "status" | "stop" | "install" | "uninstall"
        )
    {
        eprintln!("Usage: devnotify-agent <run|status|stop|install|uninstall>");
        return std::process::ExitCode::from(2);
    }
    #[cfg(windows)]
    let result = windows::execute(&args[0]);
    #[cfg(not(windows))]
    let result: Result<(), String> = Err("The local agent requires Windows.".into());
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
