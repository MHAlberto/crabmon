# ADR 0001 · Aplicación nativa y composición de módulos

El workspace usa Rust 1.96 y apunta a Windows MSVC x64. Se agrupan las responsabilidades pequeñas para compartir tipos sin ciclos. `emulation` publica el contrato sin tipos de ventana. `desktop` posee el catálogo, archivos de usuario, transporte audiovisual y vistas. `update` interpreta metadatos de GitHub independientemente del emulador. `xtask` se ejecuta al construir, verificar o empaquetar.

Se elige eframe con wgpu y AccessKit para una ventana nativa. CPAL comunica con WASAPI. redb aporta transacciones locales. Los guardados de batería se almacenan aparte del catálogo, bajo la identidad de contenido del cartucho.

Los motores y la biblioteca de juegos nunca dependen del repositorio remoto. La clave pública y el repositorio de GitHub se configuran en tiempo de compilación.

