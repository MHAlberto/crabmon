use std::{fs, path::Path};

use image::{
    ImageEncoder, RgbaImage,
    codecs::png::PngEncoder,
    imageops::{FilterType, resize},
};

use crate::Result;

const SIZES: [u16; 7] = [16, 24, 32, 48, 64, 128, 256];
const MASTER_PATH: &str = "assets/branding/crabmon-mascot.png";

pub(crate) fn write(root: &Path, check: bool) -> Result<()> {
    let master_path = root.join(MASTER_PATH);
    let master = image::open(&master_path)
        .map_err(|error| format!("Failed to open {}: {error}", master_path.display()))?
        .into_rgba8();

    let mut entries = Vec::with_capacity(SIZES.len());
    for size in SIZES {
        let art = raster(&master, size);
        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(
            art.as_raw(),
            art.width(),
            art.height(),
            image::ExtendedColorType::Rgba8,
        )?;
        entries.push((size, png));
    }

    let mut ico = vec![0, 0, 1, 0];
    ico.extend((entries.len() as u16).to_le_bytes());
    let mut next_offset = (6 + 16 * entries.len()) as u32;
    for (size, png) in &entries {
        let dimension = *size as u8;
        ico.extend([dimension, dimension, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        let size = png.len() as u32;
        ico.extend(size.to_le_bytes());
        ico.extend(next_offset.to_le_bytes());
        next_offset += size;
    }
    for (_, png) in &entries {
        ico.extend_from_slice(png);
    }

    let web_icon = &entries.last().expect("largest icon").1;
    for (path, bytes) in [
        ("packaging/windows/crabmon.ico", ico.as_slice()),
        ("assets/branding/crabmon.png", web_icon.as_slice()),
        ("website/assets/crabmon.png", web_icon.as_slice()),
    ] {
        let path = root.join(path);
        if check {
            if fs::read(&path)? != bytes {
                return Err(format!(
                    "Stale branding asset {}. Run xtask resources.",
                    path.display()
                )
                .into());
            }
        } else {
            fs::create_dir_all(path.parent().expect("brand output path"))?;
            fs::write(path, bytes)?;
        }
    }
    Ok(())
}

fn raster(master: &RgbaImage, size: u16) -> RgbaImage {
    let target = u32::from(size);
    if master.width() == target && master.height() == target {
        master.clone()
    } else {
        resize(master, target, target, FilterType::Lanczos3)
    }
}
