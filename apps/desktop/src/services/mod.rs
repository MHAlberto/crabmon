mod audio;
mod controllers;
mod model;
mod rom;
mod storage;
mod update_download;
mod worker;

use std::{
    mem,
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{self, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
};

use crabmon_emulation::{Input, VideoFrame};
use eframe::egui;

pub use model::{
    ArcadeSkin, ControllerFamily, ControllerStatus, Entry, Request, Settings, Snapshot, Theme,
    UpdateInfo, UpdateProgress,
};
pub use storage::Paths;

#[derive(Default)]
struct Shared {
    snapshot: Mutex<Snapshot>,
    camera: Mutex<Option<Vec<VideoFrame>>>,
    recycled: Mutex<Option<Vec<VideoFrame>>>,
    keyboard: Mutex<Input>,
    pending_settings: Mutex<Option<Settings>>,
    notices: Mutex<Vec<String>>,
    staged_update: Mutex<Option<tempfile::TempDir>>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

enum Message {
    Request(Request),
    Wake,
    Shutdown(SyncSender<Result<(), String>>),
}

pub struct Services {
    queue: SyncSender<Message>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Services {
    pub fn start(
        paths: Paths,
        settings: Settings,
        safe: bool,
        ctx: egui::Context,
    ) -> Result<Self, String> {
        let (queue, receiver) = mpsc::sync_channel(32);
        let shared = Arc::new(Shared {
            snapshot: Mutex::new(Snapshot {
                settings,
                busy: true,
                ..Snapshot::default()
            }),
            ..Shared::default()
        });
        let worker = thread::Builder::new()
            .name("crabmon-session".into())
            .stack_size(crabmon_emulation::WORKER_STACK_BYTES)
            .spawn({
                let shared = Arc::clone(&shared);
                move || worker::run(paths, safe, shared, receiver, ctx)
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            queue,
            shared,
            worker: Some(worker),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.shared.snapshot).clone()
    }

    pub fn take_frame(&self) -> Option<Vec<VideoFrame>> {
        lock(&self.shared.camera).take()
    }

    pub fn recycle_frame(&self, frames: Vec<VideoFrame>) {
        *lock(&self.shared.recycled) = Some(frames);
    }

    pub fn send(&self, request: Request) -> bool {
        match self.queue.try_send(Message::Request(request)) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.shared
                    .notice("Hay operaciones pendientes. Vuelve a intentar el comando.");
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                self.shared
                    .notice("Se cerró el servicio. Reinicia CrabMon.");
                false
            }
        }
    }

    pub fn take_notices(&self) -> Vec<String> {
        mem::take(&mut *lock(&self.shared.notices))
    }

    pub fn report(&self, notice: String) {
        self.shared.notice(notice);
    }

    pub fn install_update(&mut self) -> Result<(), String> {
        let staged = lock(&self.shared.staged_update)
            .take()
            .ok_or("Descarga y verifica primero el instalador.")?;
        let use_helper = staged.path().join("manifest.json").is_file();
        let helper = use_helper
            .then(|| {
                std::env::current_exe()
                    .ok()
                    .map(|exe| exe.with_file_name("CrabMonUpdater.exe"))
                    .filter(|path| path.is_file())
            })
            .flatten();
        let installer = staged.path().join("installer.exe");
        if helper.is_none() && !installer.is_file() {
            *lock(&self.shared.staged_update) = Some(staged);
            return Err("No se encontró el instalador descargado.".into());
        }
        if let Err(error) = self.shutdown() {
            *lock(&self.shared.staged_update) = Some(staged);
            return Err(error);
        }
        if let Some(helper) = helper {
            std::process::Command::new(helper)
                .arg("--apply")
                .arg(staged.path())
                .arg(std::process::id().to_string())
                .spawn()
                .map_err(storage::display)?;
        } else {
            std::process::Command::new(installer)
                .spawn()
                .map_err(storage::display)?;
        }
        let _ = staged.keep();
        Ok(())
    }

    pub fn is_shutdown(&self) -> bool {
        self.worker.is_none()
    }

    pub fn set_input(&self, input: Input) {
        *lock(&self.shared.keyboard) = input;
    }

    pub fn configure(&self, mut settings: Settings) {
        settings.normalize();
        lock(&self.shared.snapshot).settings = settings.clone();
        *lock(&self.shared.pending_settings) = Some(settings);
        let _ = self.queue.try_send(Message::Wake);
    }

    pub fn shutdown(&mut self) -> Result<(), String> {
        if self.worker.is_none() {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue
            .send(Message::Shutdown(tx))
            .map_err(|_| "El servicio se cerró antes de guardar.".to_owned())?;
        rx.recv()
            .map_err(|_| "El servicio se cerró antes de confirmar el guardado.".to_owned())??;
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "El hilo de emulación se cerró con un error.".to_owned())?;
        }
        Ok(())
    }
}

impl Shared {
    fn notice(&self, message: impl Into<String>) {
        let mut queue = lock(&self.notices);
        if queue.len() == 12 {
            queue.remove(0);
        }
        queue.push(message.into());
    }

    fn publish_frame(&self, frames: &[VideoFrame]) {
        let mut last = lock(&self.camera);
        let mut recycle = lock(&self.recycled);
        let mut output = last.take().or_else(|| recycle.take()).unwrap_or_default();
        output.resize_with(frames.len(), || VideoFrame {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        });
        for (src, dst) in frames.iter().zip(&mut output) {
            dst.width = src.width;
            dst.height = src.height;
            dst.rgba.clear();
            dst.rgba.extend_from_slice(&src.rgba);
        }
        *last = Some(output);
    }
}

#[cfg(test)]
#[path = "../../../../crates/emulation/tests/common/mod.rs"]
mod fixtures;

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        thread,
        time::{Duration, Instant},
    };

    use crabmon_emulation::Console;

    use super::*;

    fn until(mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !condition() {
            assert!(Instant::now() < deadline, "desktop worker timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn nonempty_directory(path: &Path) -> bool {
        fs::read_dir(path).is_ok_and(|mut files| files.next().is_some())
    }

    #[test]
    fn desktop_session_imports_runs_saves_and_resumes_a_synthetic_cartridge() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let file = root.join(fixtures::FILES[0].0);
        fs::write(&file, fixtures::make(Console::Gb)).unwrap();

        let paths = Paths::isolated(root);
        let start = || {
            Services::start(
                paths.clone(),
                Settings::default(),
                true,
                egui::Context::default(),
            )
            .unwrap()
        };
        let mut service = start();
        assert!(service.send(Request::OpenPath(file.clone())));
        until(|| {
            service.take_frame().is_some_and(|frames| {
                let distinct = frames.first().is_some_and(|frame| {
                    frame
                        .rgba
                        .chunks_exact(4)
                        .any(|pixel| pixel != &frame.rgba[..4])
                });
                service.recycle_frame(frames);
                distinct
            })
        });
        let entry = service.snapshot().playing.unwrap();
        service.take_frame();
        assert!(service.send(Request::Focus {
            window: false,
            blocked: false
        }));
        until(|| service.take_frame().is_some());
        assert!(!service.snapshot().paused);

        let mut settings = service.snapshot().settings;
        settings.pause_unfocused = true;
        service.configure(settings);
        until(|| service.snapshot().paused);
        assert!(service.send(Request::Focus {
            window: true,
            blocked: false
        }));
        until(|| !service.snapshot().paused);
        assert!(service.send(Request::Focus {
            window: true,
            blocked: true
        }));
        until(|| service.snapshot().paused);
        assert!(service.send(Request::Focus {
            window: true,
            blocked: false
        }));
        until(|| !service.snapshot().paused);

        assert!(service.send(Request::Suspend));
        until(|| service.snapshot().paused);
        let moved = root.join("temporary-location.gb");
        fs::rename(&file, &moved).unwrap();
        assert!(service.send(Request::Resume));
        until(|| {
            let snapshot = service.snapshot();
            !snapshot.paused && snapshot.playing.is_some_and(|game| game.id == entry.id)
        });
        fs::rename(moved, &file).unwrap();
        assert!(service.send(Request::SaveState));
        assert!(service.send(Request::Screenshot));
        until(|| {
            root.join("states")
                .join(format!("{}.1.crabstate", entry.id))
                .is_file()
        });
        until(|| nonempty_directory(&root.join("screenshots")));
        service.shutdown().unwrap();
        assert!(paths.read_battery(&entry.id).unwrap().is_some());
        assert!(
            root.join("states")
                .join(format!("{}.recovery.crabstate", entry.id))
                .is_file()
        );

        let mut reopened = start();
        assert!(reopened.send(Request::Resume));
        until(|| {
            reopened
                .snapshot()
                .playing
                .is_some_and(|playing| playing.id == entry.id)
        });
        reopened.shutdown().unwrap();
        assert!(file.exists());
    }
}
