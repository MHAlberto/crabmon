#[path = "../tests/common/mod.rs"]
mod common;

fn main() -> std::io::Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "target/smoke-roms".into());
    let directory = std::path::Path::new(&output);
    std::fs::create_dir_all(directory)?;
    for (name, console) in common::FILES {
        std::fs::write(directory.join(name), common::make(console))?;
    }
    Ok(())
}
