# Plan de implementación

| Entrega | Criterio de aceptación |
| --- | --- |
| Base nativa | El workspace compila para Windows MSVC x64. La ventana, la biblioteca y los comandos usan los mismos servicios. |
| Motores | GB, GBC y GBA producen vídeo, audio y entrada con fixtures redistribuibles. Cada adaptador declara sus capacidades. |
| Datos locales | Los cartuchos se identifican por contenido. Pruebas demuestran que guardar, reabrir, mover y eliminar una entrada preservan la ROM. |
| Experiencia | El usuario puede salir de Zen y de pantalla completa con teclado. Temas y preferencias sobreviven un reinicio. |
| Distribución | El ejecutable, el instalador por usuario y el ZIP portable pasan pruebas en Windows. |
| Actualización | La consulta es explícita por defecto. La instalación exige firma, tamaño, digest, origen, versión y persistencia de partidas verificados. |
| Lanzamiento | GitHub reúne resultados de compatibilidad, seguridad, instalación y rendimiento antes de publicar el release estable. |

El anfitrión define los contratos. Los agentes de emulación, interfaz y distribución trabajan en zonas disjuntas. El anfitrión integra y verifica. Los diez roles especializados quedan disponibles para futuras sesiones del proyecto.

