# CrabMon

**Open. Play. Nothing else.**

CrabMon es un emulador nativo para Windows x86-64 con una biblioteca local para Game Boy, Game Boy Color y Game Boy Advance. Carga tus propios cartuchos, guarda el progreso del juego y usa el modo Zen para que la pantalla se quede con el juego. Funciona sin cuenta y sin conexión.

[Sitio de CrabMon](https://mhalberto.github.io/crabmon/) · [Descargas](https://mhalberto.github.io/crabmon/descargas/) · [Historial de versiones](https://mhalberto.github.io/crabmon/versiones/) · [Hoja de ruta a 1.0.0](https://mhalberto.github.io/crabmon/hoja-de-ruta/)

![Biblioteca de CrabMon en Windows con los cartuchos sintéticos de prueba](website/assets/biblioteca.png)

## Guía rápida

1. Descarga el instalador por usuario o el ZIP portable desde [GitHub Releases](https://github.com/MHAlberto/crabmon/releases). Para usar el ZIP, extráelo a una carpeta escribible y abre `CrabMon.exe`.
2. Pulsa **Ctrl+O** y elige una ROM propia `.gb`, `.gbc` o `.gba`. También puedes arrastrarla a la biblioteca o importar una carpeta con **Ctrl+Shift+O**.
3. Usa **Biblioteca** para pausar y volver a tus ROMs. Pulsa **Continuar** para retomar la sesión activa. Si cerraste CrabMon, **Continuar** intenta recuperar la última sesión guardada.
4. Abre **Controles** para ver las teclas de juego y probar un mando que Windows detecte. Empareja primero los mandos Bluetooth desde Windows.
5. El menú **Velocidad** cambia entre 1×, 2×, 4×, 8× y sin límite, y permite mostrar los FPS de emulación. **Tab** alterna 1× y 2×. **F2** cambia el modo Arcade y **Configuración → General** permite elegir su skin y el tema claro u oscuro.
6. **Configuración → General** permite mantener el juego y el audio activos en segundo plano, o pausarlos cuando cambias de ventana. En **Controles** puedes habilitar el mando en segundo plano. El modo de velocidad **Sin límite** silencia el audio.
7. **F1** muestra los atajos de la aplicación y **Ctrl+Shift+P** busca comandos. **F10** activa Zen y **F11** alterna pantalla completa. Usa la misma tecla para restaurar la interfaz.

Las flechas mueven el personaje. **Z** y **X** son A y B, **Q** y **E** son L y R, **Enter** es Start y **Shift derecho** es Select. **F5** guarda el estado, **F6** cambia de ranura y **F8** recupera el estado.

CrabMon conserva el guardado del cartucho de forma independiente del estado instantáneo. La versión instalada guarda preferencias en `%APPDATA%\CrabMon` y partidas en `%LOCALAPPDATA%\CrabMon`. Podrás encontrar las partidas del ZIP portable en `CrabMonData` junto al ejecutable. Desinstalar conserva las partidas.

## Desarrollo en Windows

Se requiere Rust 1.96, el compilador MSVC x64 y el Windows SDK. El instalador usa Inno Setup 7.1.1. Las instrucciones del compilador aislado y los flujos de GitHub están en la [guía de releases](docs/development/release.md).

```powershell
cargo build --release --locked -p crabmon-desktop
cargo test --workspace --locked
cargo run --locked -p crabmon-emulation --example smoke_roms -- target/smoke-roms
.\target\release\CrabMon.exe --portable --open "target\smoke-roms\CrabMon Advance.gba"
```

Consulta la [arquitectura](docs/architecture/system.md), la [investigación de motores](docs/research/emulation.md), la [matriz de compatibilidad](docs/compatibility/matrix.md) y el [reporte de rendimiento](docs/development/performance.md). Revisa [seguridad](SECURITY.md) para reportar problemas en privado.

## Estado de la primera versión

Los adaptadores de GB, GBC y GBA se prueban con programas sintéticos originales. Los juegos comerciales siguen en `Not tested`. Nintendo DS y Nintendo 3DS quedan fuera del alcance de la primera versión. El código se distribuye bajo [Apache-2.0](LICENSE). Las dependencias conservan sus licencias según los [avisos de terceros](THIRD_PARTY_NOTICES.md).

Usa **Buscar actualizaciones** en la biblioteca para consultar GitHub. Las compilaciones con una clave Ed25519 configurada pueden descargar y verificar el instalador en segundo plano y aplicarlo después de guardar las partidas. El ZIP portable se actualiza descargando el paquete nuevo de GitHub Releases.

CrabMon es un proyecto independiente, sin afiliación con Nintendo, Game Freak ni The Pokémon Company. El repositorio carece de ROMs de juegos comerciales, BIOS propietarios y portadas oficiales.
