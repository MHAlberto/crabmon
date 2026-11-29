# Entrega de CrabMon 0.1.0

## Arquitectura y archivos

| Ruta | Contenido |
| --- | --- |
| `apps/desktop` | Ventana eframe, biblioteca, comandos, reproductor, WASAPI, entrada y servicios locales. |
| `crates/emulation` | Reconocimiento de cabeceras, contrato headless, adaptadores, cartuchos originales sintéticos y benchmark. |
| `crates/update`, `apps/updater` | Consulta de versiones, formato y verificación Ed25519, verificación SHA-256, descargador y proceso auxiliar de Windows. |
| `packaging/windows`, `xtask` | Icono, manifest, instalador por usuario, paquete portable, avisos de terceros, checksums y preparación de Pages. |
| `fuzz`, `.github` | Fuzzing de cabeceras, CI, auditoría, publicación protegida y sitio. |
| `docs`, `website` | Arquitectura, decisiones, investigación, seguridad, compatibilidad, rendimiento, guías y capturas de la aplicación. |

El código propio se licencia bajo Apache-2.0. `Cargo.lock` fija el grafo de dependencias. El anfitrión usa Rust 1.96, eframe 0.36.2, wgpu 30.0.2, CPAL 0.18.2 y redb 5.0.0. Los motores seleccionados son `gbc` 0.1.1, MIT o Apache-2.0, y TermBoy 0.5.0, MIT. Ofrecen interfaces headless y evitan distribuir firmware propietario. Consulta la [comparativa](../research/emulation.md), los [avisos de terceros](../../THIRD_PARTY_NOTICES.md) y la [arquitectura](../architecture/system.md).

## Funcionalidad y verificación

- Biblioteca offline con importación desde archivos, carpetas y arrastre. Filtros, favoritos, búsqueda, portadas propias, reubicación por hash y seguimiento del tiempo jugado.
- Reproductor en modos estándar, Zen y Arcade, escalado, controlador de entrada, guardados, estados versionados, recuperación y copias rotativas.
- Cartuchos sintéticos ejecutados en GB, GBC y GBA, con pruebas de vídeo, audio, entrada, SRAM y casos de Flash y EEPROM. El escritorio abrió los tres cartuchos, conservó las partidas y reanudó una sesión en Zen.
- El actualizador comprueba la firma y los bytes del instalador. El auxiliar vuelve a verificarlos en Windows tras confirmar el guardado y el cierre del escritorio. La instalación asistida requiere configurar la clave pública.
- El paquete local incluye `CrabMon.exe`, `CrabMon-Setup-0.1.0-win-x64.exe`, `CrabMon-Portable-0.1.0-win-x64.zip`, `SHA256SUMS.txt`, `SBOM.spdx.json` y avisos de terceros. El instalador contiene el auxiliar de actualización.
- Consulta las [mediciones reproducibles](performance.md) y las [pruebas de compatibilidad](../compatibility/matrix.md).

## Resultados de la compilación local

Las 22 pruebas del workspace pasaron en Windows x64. El smoke de escritorio abrió las tres ROMs originales, arrancó en modo seguro y recuperó una partida en Zen. Los tres archivos de batería contenían el marcador que escriben los cartuchos de prueba. El script también comprobó que se conservaran los estados de recuperación y el tema elegido.

Se comprobaron los SHA-256, la arquitectura PE x64, el contenido del ZIP y la presencia del auxiliar en el SBOM SPDX 2.3. En Windows 10, la instalación, reinstalación y desinstalación por usuario conservaron la partida de prueba. El directorio local `dist` contiene los paquetes y sus sumas. Los ejecutables locales se generaron sin firma Authenticode.

La auditoría de GitHub detectó RUSTSEC-2026-0620 en la dependencia de Ed25519. El lockfile fija `curve25519-dalek` 5.1.0 a través de `ed25519-dalek` 3.0.0. El formato de los manifiestos y sus firmas se conserva. [Aviso de RustSec](https://github.com/RustSec/advisory-db/blob/ab9242e/crates/curve25519-dalek/RUSTSEC-2026-0620.md)

## GitHub

- [Repositorio](https://github.com/MHAlberto/crabmon)
- [GitHub Pages](https://mhalberto.github.io/crabmon/)
- [GitHub Actions](https://github.com/MHAlberto/crabmon/actions)
- [GitHub Releases](https://github.com/MHAlberto/crabmon/releases)
- [Milestones](https://github.com/MHAlberto/crabmon/milestones)

Pages está desplegado con capturas reales y mantiene el aviso de versión pendiente. La rama principal tiene protección contra borrado y sobrescritura. Los tags de versión y los entornos de publicación tienen protecciones independientes. El permiso de Projects no estaba disponible en la sesión de GitHub utilizada.

## Condiciones para el release estable

Validar Windows 11, los juegos comerciales con ROMs aportadas legalmente y una actualización completa desde un release firmado. Configurar la clave autorizada, completar la revisión de licencia de Inno Setup según el uso y aprobar la publicación desde un tag protegido. La [guía de releases](release.md) describe los pasos y los controles.

El RTC de GBA, la actualización portable automática, el canal experimental, el aislamiento del motor en otro proceso y la recuperación avanzada de base de datos requieren trabajo posterior. Los motores de Nintendo DS y Nintendo 3DS pertenecen a futuras versiones. Los objetivos de RAM, latencia y arranque requieren más mediciones. El informe de [seguridad](../security/threat-model.md) detalla los límites de la verificación local.
