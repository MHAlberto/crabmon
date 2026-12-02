# Changelog

## 0.1.9

- **Corrección de `F10` (Modo Zen):** al entrar o salir de Zen ya no aparecen dos barras de botones de minimizar/maximizar/cerrar (la ventana mantiene siempre su barra superior integrada sin reactivar decoraciones nativas de Windows).
- **Detección real de encendido/apagado para PlayStation 5 DualSense y PS4 DualShock 4 por Bluetooth:** rastrea actividad real de reportes HID (timeout de 2.5 s) para mostrar el mando como **desconectado** cuando está apagado aunque siga vinculado en Windows, y cambiar al instante a **`PS5 conectado`** al encenderlo.
- **Actualizaciones en 1 clic descargando e instalando el `.exe` directamente desde GitHub Releases:** descarga `CrabMon-Setup-{version}-win-x64.exe` con barra de progreso en vivo, verifica su **SHA-256 contra `SHA256SUMS.txt`**, guarda todas tus partidas y ejecuta el instalador directamente (manteniendo verificación Ed25519 cuando hay clave configurada).
- **Mini mejoras de interfaz:** botón `×` para limpiar la búsqueda en biblioteca, truncado limpio con puntos suspensivos en subtítulos de tarjetas, soporte de atajo remapeado para salir de pantalla completa y leyenda completa del mapeo de botones PlayStation.

Validado en Windows x86-64 con `xtask verify` (44/44 pruebas en verde) y cartuchos sintéticos originales. Los juegos comerciales continúan en `Not tested`.

## 0.1.6

- **Corrección completa del mapeo HID Bluetooth de PlayStation 5 DualSense y PlayStation 4 DualShock 4 en Windows:** distingue el bus Bluetooth del USB para decodificar reportes `0x01` rellenados a 78 bytes por Windows (corrige el movimiento continuo hacia arriba al conectar por Bluetooth) y mapea todos los controles: cruceta (D-pad), palanca izquierda, `✕` (A), `○` y `□` (B), `△` y `Options` (Start), `Create / Share` (Select), `L1` / `R1` y `R2` (Turbo 2×).
- **Ventana de Configuración y Controles redimensionada:** modal más amplio (`hasta 760 px`) y con mayor altura útil para que Configuración y el visualizador de Controles se vean igual de cómodos y proporcionados que Atajos.

Validado en Windows x86-64 con `xtask verify` (42/42 pruebas en verde) y cartuchos sintéticos originales. Los juegos comerciales continúan en `Not tested`.

## 0.1.5

- **Motor HID nativo en Windows para PlayStation 5 DualSense y PlayStation 4 DualShock 4 por Bluetooth y USB** (sin DS4Windows ni Steam Input): detecta tu mando DualSense al instante, decodifica reportes `0x01`/`0x31`/`0x11` con cruceta, stick izquierdo, botones `✕`/`○`, `L1`/`R1` y **R2 Turbo 2×**, y muestra un botón con icono de mando y punto verde (`PS5 conectado`) en la barra superior.
- **Una sola barra superior unificada sin logo duplicado y sin footer:** Controles, Atajos, Configuración, Actualizaciones, Tema y los botones de ventana (`—`, `□`, `×`) viven ahora en una sola línea limpia, y se eliminó la barra inferior de estado de la biblioteca.
- **Portadas reales y mejor metadata:** limpieza automática de nombres de ROM, detección de portadas locales junto al cartucho, captura automática del fotograma real del juego tras 3 segundos de partida y tarjetas temáticas estilizadas mientras no hay portada.
- **Actualizaciones 1-clic con soporte de pre-releases:** detección de nuevas versiones en GitHub incluso cuando solo hay pre-releases publicadas, con punto indicador en la barra superior y botón directo de descarga/instalación.

Validado en Windows x86-64 con `xtask verify` (42/42 pruebas en verde) y cartuchos sintéticos originales. Los juegos comerciales continúan en `Not tested`.

## 0.1.4

- Barra de título integrada y homogénea con el tema de CrabMon (estilo CrabPDF / Windows 11): arrastre fluido, doble clic para maximizar, redimensionamiento por bordes y botones nativos de minimizar, maximizar/restaurar y cerrar integrados en la ventana.
- Detección continua de mandos Bluetooth y USB en segundo plano desde cualquier pantalla (incluyendo Biblioteca): al encender un control **PlayStation 5 DualSense**, **PlayStation 4 DualShock 4**, **Xbox One / Series** o **Switch Pro**, aparece automáticamente un botón verde de estado (`● PS5 conectado`) en la barra superior y un aviso de conexión.

Validado en Windows x86-64 con `xtask verify` (34/34 pruebas en verde) y cartuchos sintéticos originales. Los juegos comerciales continúan en `Not tested`.

## 0.1.3

- Soporte mejorado de mandos Bluetooth y USB en Windows (**PS5 DualSense**, **PS4 DualShock 4**, hasta **4× Xbox One/Series** y **Switch Pro**) con detección hot-plug automática, fallback raw seguro para DS4/DualSense, limpieza SOCD neutra y **R2 / RT Turbo 2×**.
- Visualizador interactivo de mando en vivo en **Controles** con glifos dinámicos (`✕ / ○` en PlayStation, `A / B` en Xbox), **Marco de estudio** limpio (*Estudio oscuro*, *Papel claro*, *Noche OLED*), barra del reproductor alineada y avisos visibles en modo Zen y Pantalla completa.
- Protección de partidas con backups rotativos automáticos (`.sav.bak1`–`.sav.bak3`), soporte de redimensionado GBA EEPROM (`512 ↔ 8192` bytes), sobrescritura segura de estados antiguos y detección corregida de Pokémon Gen 2.
- Timeouts HTTP por fase para descargas de actualización más estables y `restartreplace` en el instalador de Windows.

Validado en Windows x86-64 con `xtask verify` (34/34 pruebas en verde) y cartuchos sintéticos originales de GB, GBC y GBA. Los juegos comerciales continúan en `Not tested`.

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
