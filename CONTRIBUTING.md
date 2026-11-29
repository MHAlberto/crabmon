# Contribuir a CrabMon

Usa Rust 1.96, MSVC x64 y el Windows SDK. Antes de enviar un cambio ejecuta `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` y `cargo test --workspace --locked`.

Describe qué entrada normal de la aplicación validaste, el sistema utilizado y los resultados reproducibles. Usa Conventional Commits. Para pruebas de emulación, genera las ROMs sintéticas con `cargo run --locked -p crabmon-emulation --example smoke_roms -- target/smoke-roms`.

Consulta [AGENTS.md](AGENTS.md) para las restricciones de datos y [el plan](docs/development/plan.md) para criterios de entrega.
