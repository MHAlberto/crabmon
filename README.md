<div align="center">

<img src="assets/branding/crabmon-mascot.png" alt="Mascota de CrabMon" width="220" />

# CrabMon

**Open. Play. Nothing else.**

Emulador nativo para **Windows x86-64** con biblioteca local para **Game Boy**, **Game Boy Color** y **Game Boy Advance** — **100% en Rust**, sin cuenta y sin conexión.

[![CI](https://github.com/MHAlberto/crabmon/actions/workflows/ci.yml/badge.svg)](https://github.com/MHAlberto/crabmon/actions/workflows/ci.yml)
[![Release](https://github.com/MHAlberto/crabmon/actions/workflows/release.yml/badge.svg)](https://github.com/MHAlberto/crabmon/releases)
[![Pages](https://github.com/MHAlberto/crabmon/actions/workflows/pages.yml/badge.svg)](https://mhalberto.github.io/crabmon/)
[![Version](https://img.shields.io/badge/version-v0.1.5-ff6b35)](https://github.com/MHAlberto/crabmon/releases)
[![Rust](https://img.shields.io/badge/Rust-100%25_Native-orange?logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows_x64-0078D6)](https://mhalberto.github.io/crabmon/descargas/)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-7c5cff)](LICENSE)

[**Sitio Web y Descargas →**](https://mhalberto.github.io/crabmon/) · [**GitHub Releases**](https://github.com/MHAlberto/crabmon/releases) · [**Historial de versiones**](https://mhalberto.github.io/crabmon/versiones/) · [**Hoja de ruta a 1.0.0**](https://mhalberto.github.io/crabmon/hoja-de-ruta/) · [**Contribuir**](CONTRIBUTING.md)

</div>

---

## ¿Qué es CrabMon?

**CrabMon** es un emulador nativo de escritorio para Windows x86-64 pensado para abrir tus propios cartuchos y jugar sin distracciones. Combina una biblioteca local, guardado independiente de batería y estados instantáneos, **Marco de estudio** con acabados configurables y modo **Zen** para dejar la pantalla solo con el juego.

![Biblioteca de CrabMon en Windows con los cartuchos sintéticos de prueba](website/assets/biblioteca.png)

### Características principales (`v0.1.5`)

- **Local-first y sin telemetría:** funciona 100% sin cuenta ni conexión. Las consultas de actualización en GitHub solo ocurren cuando pulsas **Actualizaciones** o si activas la comprobación opcional en **Configuración**.
- **Biblioteca local y continuidad:** arrastra ROMs `.gb`, `.gbc` o `.gba`, importa carpetas completas (`Ctrl+Shift+O`), marca favoritos, filtra por consola y retoma tu partida con **Continuar**.
- **Modos de pantalla sin distracciones:** alterna **Modo Zen** (`F10`), **Pantalla completa** (`F11`) y **Marco de estudio** (`F2`) con los acabados **Estudio oscuro**, **Papel claro** y **Noche OLED**, conservando las proporciones del juego.
- **Mandos y controles claros:** detección y prueba de mandos en **Controles** (incluyendo soporte opcional en segundo plano), además de paleta de comandos (`Ctrl+Shift+P`) y guía de atajos (`F1`).
- **Velocidad y audio controlados:** cambia entre `1×`, `2×`, `4×`, `8×` y **Sin límite** (con `Tab` para alternar `1×`/`2×`), muestra FPS de emulación y elige si pausar o mantener el juego activo en segundo plano.
- **Guardados seguros e independientes:** la batería del cartucho se conserva separada de las ranuras de estado instantáneo (`F5`/`F6`/`F8`). Desinstalar conserva tus partidas.

![Reproductor de CrabMon ejecutando el cartucho sintético de Game Boy Advance](website/assets/reproductor.png)

---

## Descarga rápida

Descarga el instalador por usuario o el ZIP portable (con verificación `SHA256SUMS`) desde:

- [**Sitio de Descargas de CrabMon**](https://mhalberto.github.io/crabmon/descargas/)
- [**GitHub Releases**](https://github.com/MHAlberto/crabmon/releases)

> **Rutas de datos locales:** la versión instalada guarda preferencias en `%APPDATA%\CrabMon` y partidas en `%LOCALAPPDATA%\CrabMon`. El ZIP portable guarda todo en `CrabMonData` junto a `CrabMon.exe`.

---

## Controles y atajos rápidos

| Acción | Tecla / Atajo |
| --- | --- |
| Abrir ROM / Importar carpeta | `Ctrl+O` · `Ctrl+Shift+O` |
| Paleta de comandos / Atajos | `Ctrl+Shift+P` · `F1` |
| Marco de estudio / Zen / Pantalla completa | `F2` · `F10` · `F11` |
| Alternar velocidad `1×` / `2×` | `Tab` |
| Guardar estado / Cambiar ranura / Cargar | `F5` · `F6` · `F8` |
| Cruceta / A y B / L y R | Flechas · `Z` / `X` · `Q` / `E` |
| Start / Select | `Enter` · `Shift derecho` |

---

## Arquitectura (Cargo Workspace)

```text
crabmon/
├── Cargo.toml                    # Workspace raíz (Rust 2024, unsafe_code = "deny")
├── .gitattributes                # Configuración de Linguist (100% Rust) y finales de línea
├── assets/branding/              # Mascota oficial vectorial (SVG) y PNG maestro
├── apps/
│   ├── desktop/                  # Aplicación nativa en egui/eframe + wgpu (UI, audio, mandos, redb)
│   └── updater/                  # Aplicador de actualizaciones verificadas en Windows
├── crates/
│   ├── emulation/                # Adaptadores GB, GBC y GBA independientes de UI/SO + ROMs sintéticas
│   └── update/                   # Verificación Ed25519 y metadatos de actualización
├── xtask/                        # Automatización: verify, branding (.ico/.png), empaquetado y GitHub Pages
├── packaging/windows/            # Instalador Inno Setup, manifiesto, icono y smoke tests
├── website/                      # Portal estático generado para GitHub Pages
└── docs/                         # Arquitectura, ADRs, compatibilidad, rendimiento y seguridad
```

---

## Desarrollo en Windows

Se requiere **Rust 1.96**, compilador **MSVC x64** y **Windows SDK**. El instalador usa **Inno Setup 7.1.1**. Consulta la [guía de releases](docs/development/release.md) para el entorno de compilación.

```powershell
# Verificación completa (formato, clippy, pruebas, compilación y recursos)
cargo run --locked -p xtask -- verify

# Compilar release del escritorio
cargo build --release --locked -p crabmon-desktop

# Generar ROMs sintéticas originales y lanzar CrabMon en modo portable
cargo run --locked -p crabmon-emulation --example smoke_roms -- target/smoke-roms
.\target\release\CrabMon.exe --portable --open "target\smoke-roms\CrabMon Advance.gba"
```

Documentación técnica: [Arquitectura](docs/architecture/system.md) · [Investigación de motores](docs/research/emulation.md) · [Matriz de compatibilidad](docs/compatibility/matrix.md) · [Rendimiento](docs/development/performance.md) · [Modelo de amenazas](docs/security/threat-model.md) · [Seguridad](SECURITY.md).

---

## Estado actual y alcance

- Los adaptadores de **GB**, **GBC** y **GBA** se prueban con programas sintéticos originales incluidos en el repositorio. Los juegos comerciales permanecen en estado `Not tested`.
- **Nintendo DS** y **Nintendo 3DS** quedan fuera del alcance de la primera versión.
- Las compilaciones con una clave **Ed25519** configurada pueden descargar, verificar y aplicar el instalador tras guardar las partidas. El ZIP portable se actualiza descargando el nuevo paquete de GitHub Releases.

---

## Ecosistema Crab

Otros proyectos nativos en Rust de la misma familia:

- [**CrapSort**](https://mhalberto.github.io/crabsort/) — Organizador nativo de archivos con Dry-Run y Rollback SQLite.
- [**CrabPDF**](https://mhalberto.github.io/crabpdf/) — Lector nativo de PDF, libros electrónicos y cómics con extensiones.

---

## Contribuidores

<a href="https://github.com/MHAlberto/crabmon/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=MHAlberto/crabmon" alt="Contribuidores de CrabMon" />
</a>

¿Quieres aportar? Revisa la [Guía de contribución](CONTRIBUTING.md) y el [Código de conducta](CODE_OF_CONDUCT.md).

---

## Licencia y aviso legal

Distribuido bajo licencia [**Apache-2.0**](LICENSE). Las dependencias conservan sus licencias según los [avisos de terceros](THIRD_PARTY_NOTICES.md).

CrabMon es un proyecto independiente, sin afiliación con Nintendo, Game Freak ni The Pokémon Company. El repositorio carece de ROMs de juegos comerciales, BIOS propietarios y portadas oficiales.
