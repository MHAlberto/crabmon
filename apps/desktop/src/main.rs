#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod services;
mod ui;

use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

use eframe::egui;
use services::{Paths, Services, Settings};

const HELP: &str = concat!(
    "CrabMon ",
    env!("CARGO_PKG_VERSION"),
    " — Open. Play. Nothing else.

Uso: CrabMon.exe [opciones] [ROM]
  --open <archivo>  Abre una ROM .gb, .gbc o .gba
  --resume         Continúa el último juego
  --zen            Empieza en modo Zen al abrir un juego
  --fullscreen     Abre en pantalla completa
  --portable       Usa CrabMonData junto al ejecutable
  --safe-mode      Omite audio, mando, actualizaciones y preferencias visuales
  --help           Muestra esta guía
  --version        Muestra la versión

F10 permite salir de Zen y F11 de pantalla completa."
);

#[derive(Debug, Default, PartialEq, Eq)]
struct Startup {
    open: Option<PathBuf>,
    resume: bool,
    zen: bool,
    fullscreen: bool,
    portable: bool,
    safe_mode: bool,
    capture: Option<PathBuf>,
    capture_frame: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Invocation {
    Help,
    Version,
    Run(Startup),
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Invocation, String> {
    let mut run = Startup::default();
    let mut positional = false;
    while let Some(arg) = args.next() {
        match arg.to_str().filter(|_| !positional) {
            Some("--help" | "-h") => return Ok(Invocation::Help),
            Some("--version" | "-V") => return Ok(Invocation::Version),
            Some("--open") => set_path(
                &mut run.open,
                args.next().ok_or("Falta el nombre del archivo.")?,
            )?,
            Some("--resume") => run.resume = true,
            Some("--zen") => run.zen = true,
            Some("--fullscreen") => run.fullscreen = true,
            Some("--portable") => run.portable = true,
            Some("--safe-mode") => run.safe_mode = true,
            Some("--qa-capture") => set_path(
                &mut run.capture,
                args.next().ok_or("Falta la ruta de captura.")?,
            )?,
            Some("--qa-capture-frame") => run.capture_frame = true,
            Some("--") => positional = true,
            Some(s) if s.starts_with('-') => return Err(format!("Opción desconocida: {s}")),
            _ => set_path(&mut run.open, arg)?,
        }
    }
    if run.open.is_some() && run.resume {
        return Err("Elige una ROM o usa --resume.".into());
    }
    Ok(Invocation::Run(run))
}

fn set_path(slot: &mut Option<PathBuf>, path: OsString) -> Result<(), String> {
    if path.is_empty() || slot.is_some() {
        return Err("Se esperaba una sola ruta.".into());
    }
    *slot = Some(path.into());
    Ok(())
}

fn run(mut startup: Startup) -> Result<(), String> {
    startup.portable |= env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("CrabMon.portable")))
        .is_some_and(|path| path.is_file());
    let paths = Paths::new(startup.portable)?;
    let (mut settings, settings_notice) = match paths.settings() {
        Ok(value) => (value, None),
        Err(error) => (Settings::default(), Some(error)),
    };
    if startup.safe_mode {
        settings.window_size = None;
        settings.window_position = None;
        settings.zoom = 1.0;
        settings.always_on_top = false;
        startup.fullscreen = false;
        startup.zen = false;
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("org.crabmon.desktop")
        .with_decorations(false)
        .with_resizable(true)
        .with_inner_size(settings.window_size.unwrap_or([1120.0, 740.0]))
        .with_min_inner_size([440.0, 300.0])
        .with_fullscreen(startup.fullscreen);
    if let Some(pos) = settings.window_position {
        viewport = viewport.with_position(pos);
    }
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/branding/crabmon.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let native = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "CrabMon",
        native,
        Box::new(move |cc| {
            let services = Services::start(paths, settings, startup.safe_mode, cc.egui_ctx.clone())
                .map_err(std::io::Error::other)?;
            if let Some(error) = settings_notice {
                services.report(format!("Preferencias: {error}"));
            }
            Ok(Box::new(ui::Desktop::new(services, startup)))
        }),
    )
    .map_err(|err| err.to_string())
}

fn main() -> ExitCode {
    let result = match parse(env::args_os().skip(1)) {
        Ok(Invocation::Help) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Invocation::Version) => {
            println!("CrabMon {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Invocation::Run(startup)) => run(startup),
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = result {
        eprintln!("CrabMon: {error}");
        rfd::MessageDialog::new()
            .set_title("CrabMon")
            .set_level(rfd::MessageLevel::Error)
            .set_description(error)
            .show();
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_accepts_unicode_and_enforces_exclusive_sources() {
        let invocation = |args: &[&str]| parse(args.iter().map(OsString::from));
        let Invocation::Run(startup) = invocation(&["--zen", "--open", "Pokémon Á.gba"]).unwrap()
        else {
            panic!("Expected to launch the app");
        };
        assert_eq!(startup.open, Some(PathBuf::from("Pokémon Á.gba")));
        assert!(startup.zen);
        assert!(invocation(&["crab.gb", "--resume"]).is_err());
        assert!(invocation(&["--open"]).is_err());
    }
}
