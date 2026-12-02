use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use crabmon_emulation::{Console, header::detect};

use super::Entry;

pub(super) const MIB: u64 = 1024 * 1024;
const MAX_IMPORT_ITEMS: usize = 4096;

pub(super) fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Archivo inválido o demasiado grande",
        ));
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Archivo demasiado grande",
        ));
    }
    Ok(data)
}

pub(super) fn supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            ["gb", "gbc", "gba"]
                .into_iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

pub(super) fn clean_filename_title(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy();
    let mut cleaned = String::with_capacity(stem.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    for ch in stem.chars() {
        match ch {
            '(' => {
                paren_depth = paren_depth.saturating_add(1);
                cleaned.push(' ');
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                cleaned.push(' ');
            }
            '[' => {
                bracket_depth = bracket_depth.saturating_add(1);
                cleaned.push(' ');
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                cleaned.push(' ');
            }
            _ if paren_depth > 0 || bracket_depth > 0 => {}
            '_' => cleaned.push(' '),
            c if !c.is_control() => cleaned.push(c),
            _ => {}
        }
    }
    let normalized: String = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect();
    (!normalized.is_empty()).then_some(normalized)
}

fn prefer_filename_title(header: &str, filename: &str) -> bool {
    if header.is_empty() {
        return true;
    }
    let header_all_caps =
        header.chars().any(char::is_alphabetic) && !header.chars().any(char::is_lowercase);
    if !header_all_caps {
        return false;
    }
    let has_mixed_case =
        filename.chars().any(char::is_uppercase) && filename.chars().any(char::is_lowercase);
    let has_words = filename.split_whitespace().count() >= 2;
    (has_mixed_case && filename.len() >= header.len())
        || (has_words && filename.len() > header.len())
        || (has_mixed_case && filename.eq_ignore_ascii_case(header))
}

fn is_regular_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_file()
}

pub(super) fn find_sidecar_cover(rom_path: &Path) -> Option<PathBuf> {
    let parent = rom_path.parent()?;
    let stem = rom_path.file_stem()?;
    let with_ext = |ext: &str| {
        let mut name = stem.to_os_string();
        name.push(ext);
        name
    };
    let candidates = [
        parent.join(with_ext(".png")),
        parent.join(with_ext(".jpg")),
        parent.join(with_ext(".jpeg")),
        parent.join("covers").join(with_ext(".png")),
    ];
    candidates.into_iter().find(|path| is_regular_file(path))
}

pub(super) fn read_rom(path: &Path) -> Result<(Entry, Vec<u8>), String> {
    let path = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = read_bounded(&path, 32 * MIB).map_err(|e| format!("{}: {e}", path.display()))?;
    let console = detect(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = match console {
        Console::Gb => &data[0x134..0x144],
        Console::Gbc => &data[0x134..0x13f],
        Console::Gba => &data[0xa0..0xac],
        _ => return Err("Consola sin motor activo.".into()),
    };
    let header_title = String::from_utf8_lossy(name.split(|&b| b == 0).next().unwrap_or_default())
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let header_title = header_title.trim();
    let clean_name = clean_filename_title(&path);
    let display_name = path.file_stem().unwrap_or_default().to_string_lossy();
    let title = match clean_name {
        Some(filename) if prefer_filename_title(header_title, &filename) => filename,
        _ if !header_title.is_empty() => header_title.to_owned(),
        _ => display_name.chars().take(200).collect(),
    };
    let generation = match console {
        Console::Gb | Console::Gbc if header_title == "PM_CRYSTAL" => Some(2),
        Console::Gb | Console::Gbc if header_title.starts_with("POKEMON") => {
            ["GOLD", "SILVER", "CRYSTAL", "GLD", "SLV", "C"]
                .into_iter()
                .any(|suffix| {
                    header_title.strip_prefix("POKEMON").is_some_and(|s| {
                        s.trim_matches(|c: char| c.is_whitespace() || c == '_') == suffix
                    })
                })
                .then_some(2)
                .or(Some(1))
        }
        Console::Gba
            if [b"AXV", b"AXP", b"BPE", b"BPR", b"BPG"]
                .contains(&data[0xac..0xaf].try_into().unwrap_or(b"---")) =>
        {
            Some(3)
        }
        _ => None,
    };
    Ok((
        Entry {
            id: blake3::hash(&data).to_hex().to_string(),
            title,
            console,
            path,
            favorite: false,
            play_seconds: 0,
            last_played: None,
            generation,
            cover: None,
            cover_revision: 0,
        },
        data,
    ))
}

pub(super) fn folder_roms(root: PathBuf) -> Result<Vec<PathBuf>, String> {
    let mut pending = vec![(root, true)];
    let mut paths = Vec::new();
    let mut visited = 0;
    while let Some((dir, is_root)) = pending.pop() {
        let contents = match fs::read_dir(&dir) {
            Ok(contents) => contents,
            Err(e) if is_root => return Err(format!("{}: {e}", dir.display())),
            Err(_) => continue,
        };
        for item in contents {
            visited += 1;
            if visited > MAX_IMPORT_ITEMS {
                return Err(format!(
                    "La carpeta supera el límite de {MAX_IMPORT_ITEMS} elementos."
                ));
            }
            let Ok(item) = item else {
                continue;
            };
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            if meta.is_dir() {
                pending.push((path, false));
            } else if meta.is_file() && supported_extension(&path) {
                paths.push(path);
            }
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gb_fixture() -> Vec<u8> {
        let mut bytes = vec![0; 0x8000];
        bytes[0x14d] = 0xe7;
        bytes
    }

    #[test]
    fn detects_by_header_and_rejects_damage() {
        let mut bytes = gb_fixture();
        assert_eq!(detect(&bytes).unwrap(), Console::Gb);
        bytes[0x143] = 0x80;
        bytes[0x14d] = 0x67;
        assert_eq!(detect(&bytes).unwrap(), Console::Gbc);
        bytes[0x148] = 0xff;
        assert!(detect(&bytes).is_err());
        for size in 0..0x150 {
            let _ = detect(&bytes[..size]);
        }
        let mut advance = vec![0; 512];
        advance[0xb2] = 0x96;
        advance[0xbd] = 0x51;
        assert_eq!(detect(&advance).unwrap(), Console::Gba);
        advance[0xbd] ^= 1;
        assert!(detect(&advance).is_err());
    }

    #[test]
    fn identity_ignores_path_and_extension() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("crab.gb");
        let second = dir.path().join("mud.gba");
        fs::write(&first, gb_fixture()).unwrap();
        fs::copy(&first, &second).unwrap();
        let (first, _) = read_rom(&first).unwrap();
        let (second, _) = read_rom(&second).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(second.console, Console::Gb);
    }

    fn gb_with_title(title: &str, cgb: bool) -> Vec<u8> {
        let mut bytes = vec![0; 0x8000];
        let limit = if cgb { 11 } else { 16 };
        let raw = title.as_bytes();
        bytes[0x134..0x134 + raw.len().min(limit)].copy_from_slice(&raw[..raw.len().min(limit)]);
        if cgb {
            bytes[0x143] = 0x80;
        }
        bytes[0x14d] = bytes[0x134..0x14d]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_sub(*byte).wrapping_sub(1));
        bytes
    }

    fn gba_with_code(title: &str, code: &[u8; 3]) -> Vec<u8> {
        let mut bytes = vec![0; 512];
        let raw = title.as_bytes();
        bytes[0xa0..0xa0 + raw.len().min(12)].copy_from_slice(&raw[..raw.len().min(12)]);
        bytes[0xac..0xaf].copy_from_slice(code);
        bytes[0xb2] = 0x96;
        bytes[0xbd] = bytes[0xa0..0xbd]
            .iter()
            .fold(0xe7u8, |sum, byte| sum.wrapping_sub(*byte));
        bytes
    }

    #[test]
    fn detects_pokemon_gen1_gen2_and_gen3_titles() {
        let dir = tempfile::tempdir().unwrap();
        let cases: &[(&str, Vec<u8>, Option<u8>)] = &[
            ("red.gb", gb_with_title("POKEMON RED", false), Some(1)),
            ("blue.gb", gb_with_title("POKEMON BLUE", false), Some(1)),
            ("gold.gbc", gb_with_title("POKEMON_GLD", true), Some(2)),
            ("silver.gbc", gb_with_title("POKEMON_SLV", true), Some(2)),
            ("crystal.gbc", gb_with_title("PM_CRYSTAL", true), Some(2)),
            (
                "emerald.gba",
                gba_with_code("POKEMON EMER", b"BPE"),
                Some(3),
            ),
            (
                "firered.gba",
                gba_with_code("POKEMON FIRE", b"BPR"),
                Some(3),
            ),
            ("homebrew.gb", gb_with_title("CRABMON", false), None),
        ];
        for (name, data, expected) in cases {
            let path = dir.path().join(name);
            fs::write(&path, data).unwrap();
            let (entry, _) = read_rom(&path).unwrap();
            assert_eq!(entry.generation, *expected, "case {name}");
        }
    }

    #[test]
    fn cleans_filename_titles_and_prefers_readable_names() {
        assert_eq!(
            clean_filename_title(Path::new("Pokemon Emerald (USA).gba")).as_deref(),
            Some("Pokemon Emerald")
        );
        assert_eq!(
            clean_filename_title(Path::new(
                "Pokemon_FireRed_Version_(USA, Europe)_(Rev 1)_[!].gba"
            ))
            .as_deref(),
            Some("Pokemon FireRed Version")
        );
        assert_eq!(
            clean_filename_title(Path::new("Pokemon Cristal (Spain) (En,Fr,De,Es,It).gbc"))
                .as_deref(),
            Some("Pokemon Cristal")
        );
        assert_eq!(clean_filename_title(Path::new("(USA) [!].gba")), None);

        let dir = tempfile::tempdir().unwrap();
        let emerald = dir.path().join("Pokemon Emerald (USA).gba");
        fs::write(&emerald, gba_with_code("POKEMON EMER", b"BPE")).unwrap();
        let (entry, _) = read_rom(&emerald).unwrap();
        assert_eq!(entry.title, "Pokemon Emerald");

        let generic = dir.path().join("rom.gba");
        fs::write(&generic, gba_with_code("CRABMON AGBA", b"AAA")).unwrap();
        let (entry, _) = read_rom(&generic).unwrap();
        assert_eq!(entry.title, "CRABMON AGBA");
    }

    #[test]
    fn finds_sidecar_cover_files() {
        let dir = tempfile::tempdir().unwrap();
        let rom_path = dir.path().join("Pokemon Emerald (USA).gba");
        fs::write(&rom_path, gba_with_code("POKEMON EMER", b"BPE")).unwrap();
        assert_eq!(find_sidecar_cover(&rom_path), None);

        let covers_dir = dir.path().join("covers");
        fs::create_dir(&covers_dir).unwrap();
        let nested = covers_dir.join("Pokemon Emerald (USA).png");
        fs::write(&nested, b"png").unwrap();
        assert_eq!(find_sidecar_cover(&rom_path), Some(nested));

        let adjacent = dir.path().join("Pokemon Emerald (USA).jpg");
        fs::write(&adjacent, b"jpg").unwrap();
        assert_eq!(find_sidecar_cover(&rom_path), Some(adjacent));
    }
}
