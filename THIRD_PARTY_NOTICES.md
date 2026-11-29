# Avisos de terceros

CrabMon se distribuye bajo Apache-2.0. Sus dependencias mantienen sus licencias originales. El inventario exacto de revisiones de compilación está en `Cargo.lock`.

| Componente | Versión | Licencia upstream |
| --- | --- | --- |
| [gbc](https://github.com/axle-h/gbc) | 0.1.1 | MIT o Apache-2.0 |
| [TermBoy](https://github.com/roma-888/termboy) (core y GBA) | 0.5.0 | MIT |
| [egui y eframe](https://github.com/emilk/egui) | 0.36.2 | MIT o Apache-2.0 |
| [wgpu](https://github.com/gfx-rs/wgpu) | 30.0.2 | MIT o Apache-2.0 |
| [CPAL](https://github.com/RustAudio/cpal) | 0.18.2 | Apache-2.0 |
| [gilrs](https://gitlab.com/gilrs-project/gilrs) | 0.11.1 | Apache-2.0 o MIT |
| [redb](https://github.com/cberner/redb) | 5.0.0 | MIT o Apache-2.0 |
| [BLAKE3](https://github.com/BLAKE3-team/BLAKE3) | 1.8.8 | CC0-1.0, Apache-2.0 o Apache-2.0 WITH LLVM-exception |
| [ed25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek) | 3.0.0 | BSD-3-Clause |
| [ureq](https://github.com/algesten/ureq) | 3.1.4 | MIT o Apache-2.0 |
| [Inno Setup](https://jrsoftware.org/inno-setup) | 7.1.1 | Licencia de Inno Setup. Herramienta de empaquetado. |

Los paquetes de distribución incluyen los avisos de licencia de las dependencias del ejecutable. La emulación GBA usa una implementación HLE en Rust. El usuario aporta sus cartuchos y portadas.
