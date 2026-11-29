use crabmon_emulation::Console;

pub const FILES: [(&str, Console); 3] = [
    ("CrabMon Smoke.gb", Console::Gb),
    ("CrabMon Color.gbc", Console::Gbc),
    ("CrabMon Advance.gba", Console::Gba),
];

const CRAB: [&str; 16] = [
    "................",
    ".##..........##.",
    "###..........###",
    "###..........###",
    ".###........###.",
    "..###..##..###..",
    "....########....",
    "...###.##.###...",
    "...##########...",
    "..############..",
    ".###.######.###.",
    ".##...####...##.",
    "..#..##..##..#..",
    "....##....##....",
    "................",
    "................",
];

const LETTERS: [[&str; 7]; 7] = [
    [
        ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.",
    ],
    [
        "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
    ],
    [
        ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
    ],
    [
        "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.",
    ],
    [
        "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
    ],
    [
        ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
    ],
    [
        "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
    ],
];

pub fn make(console: Console) -> Vec<u8> {
    match console {
        Console::Gb => gb(false),
        Console::Gbc => gb(true),
        Console::Gba => gba(),
        _ => unreachable!("only implemented consoles have fixtures"),
    }
}

fn gb(color: bool) -> Vec<u8> {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x50, 0x01]); // jp $0150
    let name: &[u8; 13] = if color {
        b"CRABMON COLOR"
    } else {
        b"CRABMON SMOKE"
    };
    rom[0x134..0x141].copy_from_slice(name);
    rom[0x143] = if color { 0x80 } else { 0x00 };
    rom[0x147] = if color { 0x10 } else { 0x03 }; // MBC3 + RTC, or MBC1
    rom[0x149] = if color { 0x03 } else { 0x02 };
    rom[0x14d] = rom[0x134..0x14d]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_sub(*byte).wrapping_sub(1));

    let mut code = vec![
        0xf3, 0xaf, 0xe0, 0x40, // di; xor a; ldh ($40), a (LCD off)
        0x3e, 0xe4, 0xe0, 0x47, // ld a, $e4; ldh ($47), a (DMG palette)
    ];
    if color {
        code.extend([0x3e, 0x80, 0xe0, 0x68]); // write CGB palette with autoincrement
        for byte in [0xb9, 0x6f, 0x87, 0x26, 0xd2, 0x56, 0x62, 0x18] {
            code.extend([0x3e, byte, 0xe0, 0x69]);
        }
    }
    code.extend([
        0x21, 0x00, 0x80, 0x11, 0x00, 0x02, 0x06, 0xc0, // tiles: HL=VRAM, DE=ROM, B=count
        0x1a, 0x13, 0x22, 0x05, 0x20, 0xfa, // copy tile data
        0x21, 0x00, 0x98, 0x11, 0x00, 0x04, 0x01, 0x00, 0x04, // tile map: HL, DE, BC
        0x1a, 0x13, 0x22, 0x0b, 0x78, 0xb1, 0x20, 0xf8, // copy still while BC != 0
        0x3e, 0x0a, 0xea, 0x00, 0x00, // enable cartridge RAM
        0x3e, 0x42, 0xea, 0x00, 0xa0, // write $42 to RAM for the smoke check
        0x3e, 0x80, 0xe0, 0x26, // APU power
        0x3e, 0x22, 0xe0, 0x24, // master volume
        0x3e, 0x11, 0xe0, 0x25, // pulse channel 1 to both ears
        0x3e, 0x80, 0xe0, 0x11, // pulse duty
        0x3e, 0x43, 0xe0, 0x12, // envelope
        0x3e, 0xd6, 0xe0, 0x13, // pitch low
        0x3e, 0x86, 0xe0, 0x14, // trigger pulse, pitch high
        0x3e, 0x91, 0xe0, 0x40, // LCD on, show tiles
        0x3e, 0x10, 0xe0, 0x00, // select button group on JOYP
        0xf0, 0x00, 0xe6, 0x01, 0xe0, 0x43, 0x18, 0xf8, // A changes horizontal scroll
    ]);
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);

    for (tile_y, rows) in CRAB.chunks_exact(8).enumerate() {
        for (tile_x, column) in [0, 8].into_iter().enumerate() {
            let address = 0x210 + (tile_y * 2 + tile_x) * 16;
            for (row, cells) in rows.iter().enumerate() {
                rom[address + row * 2] = raster(cells.as_bytes()[column..column + 8].iter());
            }
            rom[0x400 + (7 + tile_y) * 32 + 9 + tile_x] = (1 + tile_y * 2 + tile_x) as u8;
        }
    }
    for (index, glyph) in LETTERS.iter().enumerate() {
        for (row, cells) in glyph.iter().enumerate() {
            rom[0x200 + (index + 5) * 16 + row * 2 + 1] = raster(cells.as_bytes().iter()) >> 1;
        }
        rom[0x400 + 11 * 32 + 7 + index] = (5 + index) as u8;
    }
    rom
}

fn raster<'a>(cells: impl Iterator<Item = &'a u8>) -> u8 {
    cells.enumerate().fold(0, |mask, (column, cell)| {
        mask | (u8::from(*cell == b'#') << (7 - column))
    })
}

fn gba() -> Vec<u8> {
    const WIDTH: usize = 240;
    const HEIGHT: usize = 160;
    const PIXELS: usize = 0x200;
    // The ROM contains only our program and original bitmap data.
    let mut rom = vec![0; PIXELS + WIDTH * HEIGHT * 2];
    rom[..4].copy_from_slice(&0xea00_002eu32.to_le_bytes()); // ARM b $080000c0
    rom[0xa0..0xac].copy_from_slice(b"CRABMON AGBA");
    rom[0xac..0xb0].copy_from_slice(b"CMON");
    rom[0xb2] = 0x96;
    rom[0xbd] = rom[0xa0..0xbd]
        .iter()
        .fold(0xe7u8, |sum, byte| sum.wrapping_sub(*byte));
    let program: [u32; 26] = [
        0xe59f_00b8,
        0xe59f_10b8,
        0xe1c0_10b0, // set DISPCNT, bitmap mode 3
        0xe59f_00b4,
        0xe59f_10b4,
        0xe59f_20b4, // VRAM address, bitmap, word count
        0xe491_3004,
        0xe480_3004,
        0xe252_2001,
        0x1aff_fffb, // copy bitmap to VRAM
        0xe59f_00a4,
        0xe3a0_1042,
        0xe5c0_1000, // write $42 to SRAM
        0xe59f_009c,
        0xe3a0_1080,
        0xe5c0_1000, // enable the APU
        0xe59f_0094,
        0xe59f_1094,
        0xe580_1000, // set volume and panning
        0xe59f_0090,
        0xe59f_1090,
        0xe1c0_10b0, // set pulse duty and envelope
        0xe59f_108c,
        0xe1c0_10b2, // trigger a pulse note
        0xe1a0_0000, // nop
        0xeaff_fffe, // spin
    ];
    for (index, word) in program.into_iter().enumerate() {
        let offset = 0xc0 + index * 4;
        rom[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    let data: [u32; 12] = [
        0x0400_0000,
        0x0403,
        0x0600_0000,
        0x0800_0200,
        19200,
        0x0e00_0000,
        0x0400_0084,
        0x0400_0080,
        0x0002_1122,
        0x0400_0062,
        0x4380,
        0x86d6,
    ];
    for (index, word) in data.into_iter().enumerate() {
        let offset = 0x180 + index * 4;
        rom[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    rom[0x160..0x166].copy_from_slice(b"SRAM_V");

    let mut bitmap = vec![rgb5(3, 10, 12); WIDTH * HEIGHT];
    for (y, row) in CRAB.iter().enumerate() {
        for (x, cell) in row.bytes().enumerate() {
            if cell == b'#' {
                paint(
                    &mut bitmap,
                    WIDTH,
                    72 + x * 6,
                    21 + y * 6,
                    6,
                    rgb5(30, 16, 10),
                );
            }
        }
    }
    for (index, glyph) in LETTERS.iter().enumerate() {
        for (y, row) in glyph.iter().enumerate() {
            for (x, cell) in row.bytes().enumerate() {
                if cell == b'#' {
                    paint(
                        &mut bitmap,
                        WIDTH,
                        58 + index * 18 + x * 3,
                        119 + y * 3,
                        3,
                        rgb5(30, 31, 26),
                    );
                }
            }
        }
    }
    for (pixel, value) in rom[PIXELS..].chunks_exact_mut(2).zip(bitmap) {
        pixel.copy_from_slice(&value.to_le_bytes());
    }
    rom
}

fn paint(bitmap: &mut [u16], width: usize, x: usize, y: usize, scale: usize, color: u16) {
    for row in y..y + scale {
        let column = row * width + x;
        bitmap[column..column + scale].fill(color);
    }
}

const fn rgb5(red: u16, green: u16, blue: u16) -> u16 {
    red | green << 5 | blue << 10
}
