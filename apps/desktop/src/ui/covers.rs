use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};

const MAX_COVERS: usize = 64;
const MAX_PENDING: usize = 8;
const MAX_FILE: u64 = 12 * 1024 * 1024;
const THUMBNAIL_SIZE: u32 = 320;

struct Cached {
    revision: u64,
    last_used: u64,
    texture: Option<TextureHandle>,
    pending: bool,
}

struct Work {
    path: PathBuf,
    revision: u64,
    ctx: Context,
}

struct Thumbnail {
    path: PathBuf,
    revision: u64,
    image: Option<ColorImage>,
}

pub(super) struct Covers {
    cache: HashMap<PathBuf, Cached>,
    clock: u64,
    jobs: SyncSender<Work>,
    completed: Receiver<Thumbnail>,
}

impl Default for Covers {
    fn default() -> Self {
        let (jobs, requests) = mpsc::sync_channel::<Work>(MAX_PENDING);
        let (results, completed) = mpsc::sync_channel(MAX_PENDING);
        std::thread::spawn(move || {
            while let Ok(Work {
                path,
                revision,
                ctx,
            }) = requests.recv()
            {
                let image = thumbnail(&path);
                if results
                    .send(Thumbnail {
                        path,
                        revision,
                        image,
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            cache: HashMap::new(),
            clock: 0,
            jobs,
            completed,
        }
    }
}

impl Covers {
    pub fn poll(&mut self, ctx: &Context) {
        while let Ok(Thumbnail {
            path,
            revision,
            image,
        }) = self.completed.try_recv()
        {
            if let Some(item) = self.cache.get_mut(&path)
                && item.revision == revision
            {
                item.texture =
                    image.map(|image| ctx.load_texture("cover", image, TextureOptions::LINEAR));
                item.pending = false;
            }
        }
    }

    pub fn get(
        &mut self,
        ctx: &Context,
        path: Option<&Path>,
        revision: u64,
    ) -> Option<&TextureHandle> {
        let path = path?;
        self.clock = self.clock.wrapping_add(1);
        if self
            .cache
            .get(path)
            .is_some_and(|item| item.revision != revision)
        {
            self.cache.remove(path);
        }
        if !self.cache.contains_key(path) {
            if self.cache.len() >= MAX_COVERS {
                let oldest = self
                    .cache
                    .iter()
                    .filter(|(_, item)| !item.pending)
                    .min_by_key(|(_, item)| item.last_used)
                    .map(|(path, _)| path.clone());
                self.cache.remove(&oldest?);
            }
            if self
                .jobs
                .try_send(Work {
                    path: path.to_owned(),
                    revision,
                    ctx: ctx.clone(),
                })
                .is_ok()
            {
                self.cache.insert(
                    path.to_owned(),
                    Cached {
                        revision,
                        last_used: self.clock,
                        texture: None,
                        pending: true,
                    },
                );
            }
        }
        let item = self.cache.get_mut(path)?;
        item.last_used = self.clock;
        item.texture.as_ref()
    }
}

fn thumbnail(path: &Path) -> Option<ColorImage> {
    let mut file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(80 * 1024 * 1024);
    reader.limits(limits);
    let thumb = reader
        .decode()
        .ok()?
        .thumbnail(THUMBNAIL_SIZE, THUMBNAIL_SIZE)
        .into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    ))
}
