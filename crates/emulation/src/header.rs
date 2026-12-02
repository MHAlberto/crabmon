//! Bounded cartridge header recognition shared by import and fuzzing.

use crate::Console;

fn gb(rom: &[u8]) -> Option<Console> {
    let header = rom.get(0x134..=0x14d)?;
    if !(32 * 1024..=8 * 1024 * 1024).contains(&rom.len()) || !rom.len().is_multiple_of(0x4000) {
        return None;
    }
    let size = match rom[0x148] {
        n @ 0..=8 => 0x8000 << n,
        0x52 => 72 * 0x4000,
        0x53 => 80 * 0x4000,
        0x54 => 96 * 0x4000,
        _ => return None,
    };
    let valid = rom.len() >= size
        && rom[0x149] <= 5
        && header[..25]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_sub(*byte).wrapping_sub(1))
            == header[25];
    valid.then_some(match rom[0x143] {
        0x80 | 0xc0 => Console::Gbc,
        _ => Console::Gb,
    })
}

fn gba(rom: &[u8]) -> bool {
    if !(0xc0..=32 * 1024 * 1024).contains(&rom.len()) {
        return false;
    }
    let Some(header) = rom.get(0xa0..=0xbd) else {
        return false;
    };
    rom[0xb2] == 0x96
        && rom.len().is_multiple_of(2)
        && header[..29]
            .iter()
            .fold(0xe7u8, |sum, byte| sum.wrapping_sub(*byte))
            == header[29]
}

pub fn detect(rom: &[u8]) -> Result<Console, String> {
    let gb = gb(rom);
    match (gb, gba(rom)) {
        (Some(console), false) => Ok(console),
        (None, true) => Ok(Console::Gba),
        _ => Err("La cabecera no identifica un cartucho GB, GBC o GBA válido.".into()),
    }
}
