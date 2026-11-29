use std::{fs, path::Path};

use image::{ImageBuffer, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};

use crate::Result;

const SIZES: [u16; 7] = [16, 24, 32, 48, 64, 128, 256];

const LEFT_CLAW: &[(f32, f32)] = &[
    (5.25, 7.0),
    (7.25, 6.0),
    (7.75, 8.3),
    (9.0, 8.1),
    (8.75, 6.0),
    (10.0, 6.9),
    (10.5, 9.1),
    (9.75, 11.1),
    (8.5, 12.0),
    (9.0, 13.3),
    (7.7, 14.0),
    (6.75, 12.1),
    (5.0, 11.0),
    (4.65, 9.25),
];

const LEFT_LEGS: &[&[(f32, f32)]] = &[
    &[
        (8.0, 13.75),
        (6.9, 13.2),
        (5.0, 14.2),
        (4.8, 15.4),
        (6.9, 14.7),
        (8.5, 15.4),
    ],
    &[
        (8.5, 15.7),
        (7.0, 15.65),
        (5.7, 17.3),
        (5.9, 18.4),
        (7.6, 17.2),
        (9.6, 17.2),
    ],
];

pub(crate) fn write(root: &Path, check: bool) -> Result<()> {
    let mut entries = Vec::with_capacity(SIZES.len());
    for size in SIZES {
        let art = raster(size);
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

fn raster(size: u16) -> RgbaImage {
    let size = u32::from(size);
    let unit = 24.0 / size as f32;
    ImageBuffer::from_fn(size, size, |pixel_x, pixel_y| {
        let mut summed = [0u32; 4];
        for sy in [0.125, 0.375, 0.625, 0.875] {
            for sx in [0.125, 0.375, 0.625, 0.875] {
                let x = (pixel_x as f32 + sx) * unit;
                let y = (pixel_y as f32 + sy) * unit;
                let color = sample(x, y);
                for (component, value) in summed.iter_mut().zip(color) {
                    *component += u32::from(value);
                }
            }
        }
        Rgba(summed.map(|value| (value / 16) as u8))
    })
}

fn sample(x: f32, y: f32) -> [u8; 4] {
    const INK: [u8; 4] = [30, 30, 49, 255];
    const IRIS: [u8; 4] = [190, 182, 255, 255];
    const SCREEN: [u8; 4] = [50, 45, 80, 255];
    const LIME: [u8; 4] = [200, 240, 163, 255];

    if !rounded(x - 12.0, y - 12.0, 11.35, 11.35, 5.3) {
        return [0; 4];
    }
    if rounded(x - 12.0, y - 13.85, 5.35, 4.25, 1.3) {
        if rounded(x - 12.0, y - 13.85, 3.85, 2.4, 0.65) {
            if ((9.65..=10.85).contains(&x) || (13.15..=14.35).contains(&x))
                && (13.2..=14.55).contains(&y)
            {
                return LIME;
            }
            return SCREEN;
        }
        return IRIS;
    }
    let half_x = x.min(24.0 - x);
    if inside(LEFT_CLAW, half_x, y) || LEFT_LEGS.iter().any(|leg| inside(leg, half_x, y)) {
        return IRIS;
    }
    INK
}

fn rounded(x: f32, y: f32, dx: f32, dy: f32, radius: f32) -> bool {
    let qx = (x.abs() - dx + radius).max(0.0);
    let qy = (y.abs() - dy + radius).max(0.0);
    qx * qx + qy * qy <= radius * radius
}

fn inside(vertices: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut is_inside = false;
    for (&(ax, ay), &(bx, by)) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            is_inside = !is_inside;
        }
    }
    is_inside
}
