use crate::services::Request;
use eframe::egui::Context;
use std::sync::mpsc::{self, Receiver};

pub(super) enum Dialog {
    Open,
    Import,
    Folder,
    Cover(String),
    Locate(String),
}

impl Dialog {
    pub fn spawn(self, ctx: Context) -> Receiver<Option<Request>> {
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let result = self.pick();
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        receiver
    }

    fn pick(self) -> Option<Request> {
        let request = match self {
            Self::Open => Request::OpenPath(rom("Abrir ROM").pick_file()?),
            Self::Import => Request::Import(rom("Importar ROMs").pick_files()?),
            Self::Folder => Request::ImportFolder(
                rfd::FileDialog::new()
                    .set_title("Importar carpeta")
                    .pick_folder()?,
            ),
            Self::Cover(id) => Request::Cover(
                id,
                rfd::FileDialog::new()
                    .set_title("Seleccionar portada")
                    .add_filter("Imagen", &["png", "jpg", "jpeg"])
                    .pick_file()?,
            ),
            Self::Locate(id) => Request::Relocate(id, rom("Localizar ROM").pick_file()?),
        };
        Some(request)
    }
}

fn rom(title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Game Boy / Color / Advance", &["gb", "gbc", "gba"])
}
