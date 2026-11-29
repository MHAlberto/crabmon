#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("--version") if args.next().is_none() => {
            println!("CrabMonUpdater {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help") if args.next().is_none() => {
            println!("CrabMonUpdater --apply <directorio temporal> <PID de CrabMon>");
            ExitCode::SUCCESS
        }
        Some("--apply") => {
            let result = match (args.next(), args.next(), args.next()) {
                (Some(path), Some(pid), None) => {
                    windows::apply(std::path::PathBuf::from(path), &pid)
                }
                _ => Err("Argumentos de actualización inválidos.".into()),
            };
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    windows::show_error(&error.to_string());
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("Uso: CrabMonUpdater --apply <directorio temporal> <PID de CrabMon>");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("CrabMonUpdater requiere Windows.");
    ExitCode::FAILURE
}
