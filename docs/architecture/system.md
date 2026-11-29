# Arquitectura de CrabMon

```mermaid
flowchart LR
  UI["eframe / egui"] --> Services["Servicios de escritorio"]
  Services --> Worker["Hilo de sesión"]
  Worker --> Core["EmulatorCore"]
  Core --> GB["gbc · GB/GBC"]
  Core --> GBA["TermBoy · GBA"]
  Worker --> Local["redb + archivos"]
  Worker --> Audio["rtrb → CPAL → WASAPI"]
  Worker --> Mailbox["Último fotograma RGBA"]
  Mailbox --> UI
  UI --> WGPU["Texturas wgpu"]
  Worker --> Update["Consulta HTTPS en segundo plano"]
```

**Contrato de emulación.** `EmulatorCore` recibe entrada, ejecuta un cuadro y expone una lista de superficies RGBA. El audio sale en pares estéreo normalizados con una frecuencia informada por el motor. Capacidades por cartucho habilitan estados, batería y reloj. El anfitrión reinicia recreando el motor y restaurando la batería.

**Hilos y recursos.** La interfaz consume snapshots, solicita comandos por una cola acotada y reutiliza las superficies de vídeo. El worker posee la sesión, los archivos y la consulta de mandos. El callback de audio consume un búfer SPSC y entrega silencio cuando faltan muestras. La temporización de la emulación usa reloj monotónico y espera bloqueante en pausa. La red usa un worker separado.

**Datos.** `catalog_v1` mapea BLAKE3 del cartucho a metadatos JSON. La configuración TOML se guarda en APPDATA. LOCALAPPDATA contiene catálogo, partidas, portadas, capturas, caché y copias. La opción portable usa `CrabMonData` junto al ejecutable. Los cartuchos permanecen en su ubicación de origen.

**Partidas.** El guardado nativo se guarda como `<hash>.sav`. Las tres copias previas se conservan bajo `backups`. Los estados `CRABST01` tienen cabecera JSON con ROM, motor, versión, fecha, longitud y BLAKE3 de la carga. La batería actual tiene prioridad al restaurar un estado. El intento de recuperar el último juego usa el estado de recuperación más reciente compatible.

**Actualización.** Se consulta el último release estable mediante la API de GitHub. Un manifiesto exacto firmado con Ed25519 liga el binario a la versión, plataforma, variante, tamaño, origen y digest SHA-256. En instalaciones con clave pública, el usuario descarga con progreso y cancelación o activa la descarga automática y la instalación al cerrar. Tras confirmar las partidas, el proceso auxiliar espera el cierre de CrabMon y verifica otra vez el instalador con el archivo abierto contra escrituras y cambios de nombre. Las instalaciones portables se actualizan manualmente desde Releases. El canal experimental queda pendiente.
