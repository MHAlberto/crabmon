# Emulation adapters

- Keep each upstream API behind `EmulatorCore`. The desktop must be able to run it from a dedicated worker.
- Confirm firmware provenance and license before introducing an emulator core.
- Treat cartridge headers and serialized states as untrusted. Keep state input bounded and preserve the existing machine if a decoder fails.
- Use the original fixture generator for smoke and timing checks. Include the ROM revision and test scope in compatibility claims.
