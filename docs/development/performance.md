# Medición de rendimiento

Windows 10 Pro 22H2 (19045), Intel Core i5-9400, MSVC x64. Se ejecutaron compilaciones optimizadas con los cartuchos sintéticos originales. Cada prueba de emulación excluyó 30 cuadros de calentamiento y midió los siguientes 600. Se tomaron 21 muestras de inicio del motor.

| Motor | Carga mediana | Cuadros por segundo sin límite | Velocidad |
| --- | ---: | ---: | ---: |
| GB | 0.242 ms | 2 074.16 | 34.73× |
| GBC | 0.203 ms | 2 342.00 | 39.21× |
| GBA | 0.500 ms | 300.85 | 5.04× |

```powershell
cargo run --locked --release -p crabmon-emulation --example benchmark -- 600
```

La medida incluye la ejecución del motor, la conversión RGBA y el drenado de audio. Los tiempos corresponden a un cartucho ya en memoria. La aceleración disponible depende de la ROM y del equipo.

## Aplicación nativa en Windows

Una ejecución de cada modo, Windows 10 Pro 19045.6466, i5-9400, compilación release y perfil portable aislado. El reloj parte del lanzamiento del proceso. La captura incluye renderizado, transferencia y codificación del PNG.

| Escenario | Primera ventana detectada | PNG guardado | Pico del conjunto residente |
| --- | ---: | ---: | ---: |
| Biblioteca poblada | 106 ms | 1 397 ms | 253.29 MiB |
| Reproductor GBA, ROM sintética | 50 ms | 1 731 ms | 266.76 MiB |

Se registró la aparición de un HWND y el pico total de `PeakWorkingSet64`. Quedan pendientes la primera pintura visible, el arranque frío y caliente con muestras repetidas, memoria privada y gráfica, latencia de entrada y rendimiento con ROMs comerciales. La medición no permite declarar alcanzados los objetivos de arranque o RAM.

Usa `pwsh -File tests/smoke/desktop.ps1` desde la raíz para repetir la prueba con tu compilación. El script crea su propio perfil portable, ejecuta los tres cartuchos originales y muestra las rutas de las capturas. La ruta de medición actual espera después del primer fotograma para permitir el dibujo completo del cartucho.
