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

La medida incluye la ejecución del motor, la conversión RGBA y el drenado de audio. Los tiempos corresponden a un cartucho ya en memoria. El arranque de la aplicación, la latencia de entrada, el uso de GPU, CPU y memoria bajo carga comercial requieren medidas adicionales. La aceleración disponible depende del ROM y del equipo.
