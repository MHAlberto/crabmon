mod branding;
mod notices;
mod packages;
mod pages;

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let usage = "Usage: xtask <verify|resources|check-resources|check-tag TAG|package-windows EXE ISCC [UPDATER [OUTPUT]]|package-windows-authenticode EXE ISCC UPDATER SIGNTOOL THUMBPRINT TIMESTAMP_URL|hash-release DIRECTORY|verify-release DIRECTORY|update-manifest DIRECTORY REPOSITORY RFC3339|pages REPOSITORY RELEASE_JSON OUTPUT>";
    let dist = root.join("dist");
    match args.first().and_then(|arg| arg.to_str()) {
        None | Some("--help" | "-h") => println!("{usage}"),
        Some("resources") if args.len() == 1 => branding::write(root, false)?,
        Some("check-resources") if args.len() == 1 => branding::write(root, true)?,
        Some("verify") if args.len() == 1 => verify(root)?,
        Some("check-tag") if args.len() == 2 => packages::check_tag(string(&args[1])?)?,
        Some("package-windows") if (3..=5).contains(&args.len()) => {
            packages::package_windows(
                root,
                Path::new(&args[1]),
                Path::new(&args[2]),
                args.get(3).map(Path::new),
                None,
                args.get(4).map_or(dist.as_path(), Path::new),
            )?;
        }
        Some("package-windows-authenticode") if args.len() == 7 => {
            let signing = packages::Authenticode::new(
                Path::new(&args[4]),
                string(&args[5])?,
                string(&args[6])?,
            )?;
            packages::package_windows(
                root,
                Path::new(&args[1]),
                Path::new(&args[2]),
                Some(Path::new(&args[3])),
                Some(&signing),
                &dist,
            )?;
        }
        Some("hash-release") if args.len() == 2 => packages::hash_release(Path::new(&args[1]))?,
        Some("verify-release") if args.len() == 2 => packages::verify_release(Path::new(&args[1]))?,
        Some("update-manifest") if args.len() == 4 => {
            packages::write_update_manifest(
                Path::new(&args[1]),
                string(&args[2])?,
                string(&args[3])?,
            )?;
        }
        Some("pages") if args.len() == 4 => {
            pages::build(
                root,
                string(&args[1])?,
                Path::new(&args[2]),
                Path::new(&args[3]),
            )?;
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}

fn string(value: &OsString) -> Result<&str> {
    value
        .to_str()
        .ok_or_else(|| "Expected a Unicode string".into())
}

fn verify(root: &Path) -> Result<()> {
    let cargo = env::var_os("CARGO")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cargo"));
    for args in [
        &["fmt", "--all", "--", "--check"][..],
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        &["test", "--workspace", "--locked"],
        // Windows keeps the running xtask executable open. Cargo has already built it.
        &["build", "--workspace", "--locked", "--exclude", "xtask"],
    ] {
        command(Command::new(&cargo).current_dir(root).args(args))?;
    }
    branding::write(root, true)
}

fn command(command: &mut Command) -> Result<()> {
    let status = command.status()?;
    if !status.success() {
        return Err(format!("{command:?} exited with {status}").into());
    }
    Ok(())
}
