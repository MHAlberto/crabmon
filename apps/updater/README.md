# Proceso auxiliar de actualización

`CrabMonUpdater.exe` aplica el instalador de la misma compilación de CrabMon. El escritorio crea un directorio directo `update-*` bajo `%LOCALAPPDATA%\CrabMon\cache`, descarga en `installer.exe` y conserva los bytes exactos de `manifest.json` y `manifest.sig`. Tras persistir la sesión invoca `CrabMonUpdater.exe --apply <directorio> <PID>` y se cierra.

El auxiliar vuelve a validar la firma Ed25519, la versión de la compilación, el origen, el tamaño y el SHA-256. Rechaza enlaces y puntos de reanálisis, directorios fuera de su caché, archivos adicionales y ejecutables de otra arquitectura. Mantiene abiertos el instalador y las carpetas en modo de lectura compartida durante la verificación y el lanzamiento. Espera hasta 45 segundos al PID con un permiso de sincronización y muestra cualquier error. Los archivos temporales conocidos se eliminan tras éxito.

El instalador usa el contexto y los privilegios del usuario. La protección de archivos presupone que la cuenta del proceso de CrabMon y la caché local permanecen bajo control del usuario. Un proceso con los mismos permisos sigue pudiendo alterar el programa instalado o interferir con la cuenta. El modo portable requiere una actualización manual. Sin la clave pública de la publicación, el auxiliar no aplica archivos.

La espera y los modos de compartición se apoyan en las API documentadas de Microsoft. [OpenProcess](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-openprocess) · [WaitForSingleObject](https://learn.microsoft.com/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject) · [CreateFileW](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew)
