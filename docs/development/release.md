# Compilación, empaquetado y publicación en Windows

La versión objetivo es Windows 10 y Windows 11 x86-64 con MSVC. Se requieren el SDK de Windows, las herramientas C++ de Visual Studio Build Tools y los componentes definidos en `rust-toolchain.toml`.

## Paquetes locales

Desde PowerShell en la raíz del repositorio:

```powershell
cargo run --locked -p xtask -- verify
cargo build --locked --release -p crabmon-desktop -p crabmon-updater --target x86_64-pc-windows-msvc
$iscc = ./packaging/windows/prepare-compiler.ps1 -ToolDir target/tools
cargo run --locked -p xtask -- package-windows target/x86_64-pc-windows-msvc/release/CrabMon.exe $iscc `
  target/x86_64-pc-windows-msvc/release/CrabMonUpdater.exe
cargo run --locked -p xtask -- verify-release dist
```

`xtask` comprueba la arquitectura y el subsistema Windows, comprime el ejecutable con las licencias y el marcador portátil, y genera `SHA256SUMS.txt`. El instalador incluye el proceso de actualización. El paquete portable se actualiza manualmente. Usa `cargo xtask resources` para regenerar el icono de Windows y el PNG del proyecto. `cargo xtask check-resources` comprueba que los archivos concuerdan con su fuente.

Para conservar los paquetes de varias versiones, añade una carpeta como `dist/0.1.1` después del ejecutable auxiliar y pásala también a `verify-release`.

El instalador permite elegir asociaciones `Abrir con` para `.gb`, `.gbc` y `.gba`. Respeta el controlador predeterminado de Windows. Usa `%LOCALAPPDATA%\Programs\CrabMon`, crea el acceso del menú Inicio y ofrece un acceso en el escritorio. La desinstalación retira archivos y registros del propio instalador y conserva los datos de usuario. Para comprobar un paquete, ejecuta la prueba rápida en un perfil de prueba sin una instalación existente.

```powershell
./packaging/windows/smoke.ps1 -Executable dist/CrabMon.exe `
  -Installer dist/CrabMon-Setup-0.1.0-win-x64.exe `
  -Portable dist/CrabMon-Portable-0.1.0-win-x64.zip `
  -Version 0.1.0 -Scratch target/smoke-v0.1.0 -ExpectUpdater
```

El SBOM SPDX 2.3 del workflow cubre el workspace, incluidos el escritorio, el proceso de actualización y las herramientas de preparación. El archivo de avisos adjunto al instalador se genera a partir de las dependencias resueltas para Windows.

El compilador Inno Setup 7.1.1 x64 se obtiene de su publicación oficial inmutable. El script compara el SHA-256 fijado, valida la firma Authenticode con el editor Pyrsys B.V. y extrae los archivos en `target/tools` con `/PORTABLE=1 /CURRENTUSER`. Su licencia permite uso y redistribución en sus condiciones, incluyendo conservar avisos en cualquier redistribución. La edición utilizada durante la prueba mostró `Non-commercial use only`. El autor solicita que los usuarios comerciales adquieran una licencia y publica su definición de uso comercial. [Publicación oficial](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1) · [Licencia de la versión](https://github.com/jrsoftware/issrc/blob/is-7_1_1/license.txt) · [Licencias comerciales](https://jrsoftware.org/inno-setup/purchase)

## GitHub Actions

1. Activa GitHub Pages con **GitHub Actions** como origen y configura el entorno `github-pages`. Protege la rama principal y las etiquetas `v*`. Configura revisores y restringe los entornos `release-signing` y `release-publish` a las etiquetas protegidas. Activa releases inmutables cuando estén disponibles.
2. Haz coincidir la versión del Cargo Workspace y la etiqueta. Una etiqueta protegida crea un borrador únicamente tras pasar pruebas, auditoría, prueba rápida de instalación, SBOM, checksums y attestations. También puedes ejecutar el workflow manualmente sobre la referencia de la etiqueta con `publish=false`.
3. Para firmar el manifiesto, configura `CRABMON_UPDATE_PUBLIC_KEY` como variable de repositorio con la clave pública Ed25519 de 32 bytes en hexadecimal. Guarda la semilla privada correspondiente como `CRABMON_UPDATE_SIGNING_SEED` en el entorno `release-signing`. La semilla se entrega solo al proceso de firma. Si ambos valores están ausentes, el workflow distribuye los artefactos sin un manifiesto de actualización.
4. Comprueba la matriz de compatibilidad, los resultados de seguridad, el comportamiento en Windows 10 y Windows 11, y la lista de requisitos de entrega. Cuando la evidencia permita lanzar una versión estable, establece `CRABMON_STABLE_READY_TAG` en el valor de la etiqueta exacta dentro de `release-publish`. Ejecuta la publicación manual sobre la misma referencia con `publish=true`.
5. Para publicar una versión previa, ejecuta el mismo workflow con `publish=true` y `prerelease=true`. Este modo usa la etiqueta protegida y la aprobación de `release-publish`. GitHub la muestra como versión previa fuera del canal estable de actualizaciones.
6. El job vuelve a descargar el borrador y verifica sus hashes y las attestations de la etiqueta, el commit y el workflow antes de publicarlo. Luego solicita un despliegue desde la rama principal. Pages enlaza la versión estable y la versión previa más recientes, según disponibilidad, y verifica los nombres y la carga de los adjuntos. El historial incorpora las publicaciones y omite los borradores.

Si un borrador ya existe, el workflow se detiene antes de reemplazarlo. El mantenedor puede revisar los artefactos y reanudar la publicación desde el mismo borrador. Si el despliegue falla después de publicar, ejecuta `pages.yml` de nuevo desde la rama principal. Las attestations requieren un plan de GitHub compatible con el nivel de visibilidad del repositorio. [Attestations y requisitos de GitHub](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)

## Firma de código Windows

El manifiesto Ed25519 autentica actualizaciones y la attestation acredita procedencia de la compilación. Authenticode es un modo opcional de empaquetado con un certificado legítimo accesible en el almacén del usuario a través de su proveedor de claves. La clave privada permanece en el proveedor. El comando firma el escritorio y el auxiliar antes de empaquetar. Inno Setup llama a SignTool para firmar el instalador y el desinstalador. Los hashes se calculan sobre los archivos finales. Usa el servidor RFC 3161 permitido por el emisor del certificado.

```powershell
cargo xtask package-windows-authenticode $desktop $iscc $updater $signtool $thumbprint $timestampUrl
```

La compilación local de esta entrega usa el modo sin Authenticode. La firma y el sellado de tiempo se validarán con un certificado autorizado. [Microsoft SignTool](https://learn.microsoft.com/windows/win32/seccrypto/signtool) · [Firma con Inno Setup](https://jrsoftware.org/ishelp/topic_setup_signtool.htm)

Para reportar una detección errónea a Microsoft, presenta el archivo y su contexto de distribución en el portal de envío de muestras. [Microsoft Security Intelligence](https://www.microsoft.com/wdsi/filesubmission)
