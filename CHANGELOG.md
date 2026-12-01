# Changelog

## 0.1.2

- Nueva mascota oficial de CrabMon (cangrejo rojo-naranja con mando retro en fondo transparente) integrada en el icono de Windows (`crabmon.ico`), la barra superior, la pantalla vacía de biblioteca, el README y GitHub Pages.
- Rediseño visual de la biblioteca y el reproductor inspirado en la estética sobria de CrabPDF: paleta grafito/pizarra en temas claro y oscuro, botón rápido de cambio de tema en la barra superior, tarjetas limpias con badges de consola (`GB`, `GBC`, `GBA`) y barra de estado inferior.
- Sitio web en GitHub Pages renovado con hero de la mascota, selector de tema claro/oscuro, enlaces al ecosistema Crab y metadatos OpenGraph.
- Actualización de dependencia transitiva `sha2` (`0.11.2` → `0.11.3`) para retirar la versión marcada como yanked y restaurar la auditoría `cargo deny`.
- Configuración de `.gitattributes` para GitHub Linguist y nuevo `CODE_OF_CONDUCT.md`.

La versión se validó en Windows x86-64 con los cartuchos sintéticos de prueba de GB, GBC y GBA y la suite `xtask verify`. Los juegos comerciales continúan en `Not tested`.

## 0.1.1

- Botón **Biblioteca** en el reproductor. La sesión se pausa y puede continuar desde la memoria.
- Panel **Controles** con detección de mandos, selección y prueba de botones. Los atajos de CrabMon se muestran por categorías.
- Marcos Arcade Clásico, Marfil y Grafito, y preferencias de apariencia persistentes.
- Selector de velocidad con FPS visibles en el reproductor. F10 y F11 aprovechan el área disponible conservando las proporciones del juego.
- Juego y audio en segundo plano, con uso del mando opcional. Se descarta el audio anterior al pausar, cargar un estado o cambiar de velocidad. Si falla la salida, CrabMon intenta abrirla de nuevo.
- Botón **Buscar actualizaciones** en la biblioteca y resultado visible de la consulta a GitHub.

La versión previa se probó con cartuchos sintéticos para Game Boy, Game Boy Color y Game Boy Advance en Windows 10. La validación en Windows 11, por modelo de mando y de actualización firmada sigue pendiente.

## 0.1.0 en preparación

- Biblioteca y reproductor nativo para Windows x86-64.
- Adaptadores Game Boy, Game Boy Color y Game Boy Advance con cartuchos sintéticos de prueba.
- Modos estándar, Zen y Arcade, comandos y preferencias persistentes.
- Guardado del cartucho, estados con versión y recuperación local.
- Empaquetado de Windows y flujos de GitHub para validar y distribuir la aplicación.
