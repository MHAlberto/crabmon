# Modelo de amenazas

| Entrada o superficie | Tratamiento | Validación pendiente |
| --- | --- | --- |
| Cabeceras de ROM y cartuchos | Límites por consola, validación de cabecera, identificación BLAKE3, adaptadores aislados de la UI y capturas de panics recuperables en la sesión. | Fuzzing prolongado del motor y aislamiento en proceso. |
| Partidas y estados | Archivos limitados, validación de formato e integridad, índices verificados, redb exclusivo y reemplazo atómico con copias. | Campaña de fallos de disco y apagado forzado. |
| Portadas y datos locales | PNG/JPEG limitados, decodificación acotada, catálogo versionado, conservación de una base que no puede abrirse. | Pruebas de recuperación y migración entre máquinas. |
| Dependencias y CI | Lockfiles, auditoría y licencias en flujos separados, acciones fijadas, secretos restringidos y attestations en publicación. | Primera ejecución en el repositorio oficial. |
| Actualización y distribución | TLS, origen fijo, firma Ed25519, comprobación de versión y validación de bytes. El auxiliar verifica de nuevo el instalador y mantiene un bloqueo de escritura y eliminación mientras lo lanza. Sin clave, se ofrece consulta y enlace oficial. | Actualización portable, Authenticode y prueba de extremo a extremo con un release firmado. |

El atacante local con permisos de escritura sobre la cuenta puede manipular el catálogo y sus partidas. La integridad de un estado local detecta corrupción y errores de compatibilidad. El checksum local carece de autenticación frente a quien puede volver a calcularlo.
