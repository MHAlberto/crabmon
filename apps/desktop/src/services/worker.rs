use std::{
    io::{Cursor, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use crabmon_emulation::{EmulatorCore, Input, VideoFrame};
use eframe::egui;

use super::{
    Entry, Message, Paths, Request, Settings, Shared, UpdateInfo, UpdateProgress,
    audio::Audio,
    controllers::Controllers,
    lock,
    rom::{self, read_rom},
    storage::{Catalog, display, unix_time},
    update_download::Download,
};

type Result<T> = std::result::Result<T, String>;

const CHECKPOINT: Duration = Duration::from_secs(20);
const AUDIO_RETRY: Duration = Duration::from_secs(2);
const DAY: u64 = 24 * 60 * 60;
const AUTO_COVER_FRAMES: u32 = 180;

struct Session {
    entry: Entry,
    core: Box<dyn EmulatorCore>,
    paused: bool,
    run_since: Option<Instant>,
    uncommitted_time: Duration,
    checkpoint_at: Instant,
    session_frames: u32,
    auto_cover_attempted: bool,
}

impl Session {
    fn set_running(&mut self, running: bool) {
        if running {
            self.run_since.get_or_insert_with(Instant::now);
        } else if let Some(since) = self.run_since.take() {
            self.uncommitted_time += since.elapsed();
        }
    }

    fn checkpoint(&mut self, paths: &Paths, catalog: &mut Catalog, recovery: bool) -> Result<()> {
        self.checkpoint_at = Instant::now() + CHECKPOINT;
        if let Some(battery) = self.core.battery_save().map_err(display)? {
            paths.write_battery(&self.entry.id, &battery)?;
        }
        let mut entry = catalog.get(&self.entry.id)?.clone();
        if let Some(running_since) = self.run_since.as_mut() {
            self.uncommitted_time += running_since.elapsed();
            *running_since = Instant::now();
        }
        let seconds = self.uncommitted_time.as_secs();
        if seconds > 0 {
            entry.play_seconds = entry.play_seconds.saturating_add(seconds);
            catalog.upsert(entry.clone())?;
            self.uncommitted_time -= Duration::from_secs(seconds);
        }
        self.entry = entry;
        if recovery && self.core.capabilities().states {
            paths.save_state(&mut *self.core, &self.entry, None)?;
        }
        Ok(())
    }
}

struct Worker {
    paths: Paths,
    catalog: Option<Catalog>,
    shared: Arc<Shared>,
    ctx: egui::Context,
    session: Option<Session>,
    settings: Settings,
    settings_dirty: bool,
    focus: bool,
    input_blocked: bool,
    speed: u8,
    slot: u8,
    safe: bool,
    audio: Option<Audio>,
    audio_retry_at: Instant,
    audio_issue: bool,
    audio_samples: Vec<[f32; 2]>,
    controllers: Controllers,
    frame_due: Instant,
    fps_epoch: Instant,
    last_video: Option<Instant>,
    frames_run: u32,
    fps: f64,
    update_rx: Option<Receiver<Result<Option<UpdateInfo>>>>,
    download: Option<Download>,
    last_check: Option<u64>,
}

pub(super) fn run(
    paths: Paths,
    safe: bool,
    shared: Arc<Shared>,
    receiver: Receiver<Message>,
    ctx: egui::Context,
) {
    let settings = lock(&shared.snapshot).settings.clone();
    let last_check = paths.update_checked_at();
    let catalog = match Catalog::open(&paths) {
        Ok(catalog) => Some(catalog),
        Err(error) => {
            shared.notice(format!(
                "No se pudo abrir la biblioteca. Se conservó la base de datos. {error}"
            ));
            None
        }
    };
    let mut worker = Worker {
        paths,
        catalog,
        shared,
        ctx,
        session: None,
        settings,
        settings_dirty: false,
        focus: true,
        input_blocked: false,
        speed: 1,
        slot: 1,
        safe,
        audio: None,
        audio_retry_at: Instant::now(),
        audio_issue: false,
        audio_samples: Vec::with_capacity(2048),
        controllers: Controllers::new(safe),
        frame_due: Instant::now(),
        fps_epoch: Instant::now(),
        frames_run: 0,
        fps: 0.0,
        last_video: None,
        update_rx: None,
        download: None,
        last_check,
    };
    if !safe && worker.paths.installer_cache().is_some() && crabmon_update::configured_key().is_ok()
    {
        lock(&worker.shared.snapshot).update_progress = UpdateProgress::Idle;
    }
    worker.catalog_changed();
    worker.publish(false);
    loop {
        worker.apply_settings();
        worker.poll_updates();
        worker.poll_download();
        if !safe
            && worker.settings.automatic_update_check
            && crabmon_update::configured_repository().is_some()
            && worker
                .last_check
                .is_none_or(|t| unix_time().saturating_sub(t) >= DAY)
        {
            worker.check_updates();
        }
        let now = Instant::now();
        if now >= worker.controllers.inspect_at {
            worker.inspect_controllers(now);
        }
        let running = worker.is_running();
        if let Some(session) = worker.session.as_mut() {
            session.set_running(running);
            if now >= session.checkpoint_at
                && let Some(catalog) = worker.catalog.as_mut()
            {
                if let Err(e) = session.checkpoint(&worker.paths, catalog, true) {
                    worker.shared.notice(format!("Guardado automático: {e}"));
                }
                worker.catalog_changed();
                worker.publish(false);
            }
        }
        let mut wait = if running {
            worker.frame_due.saturating_duration_since(now)
        } else if worker.update_rx.is_some() || worker.download.is_some() {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(1)
        };
        wait = wait.min(worker.controllers.inspect_at.saturating_duration_since(now));
        match receiver.recv_timeout(wait) {
            Ok(Message::Request(request)) => {
                let busy = matches!(
                    request,
                    Request::Import(_)
                        | Request::ImportFolder(_)
                        | Request::OpenPath(_)
                        | Request::Play(_)
                        | Request::Relocate(..)
                        | Request::Reset
                        | Request::Resume
                        | Request::Cover(..)
                );
                if busy {
                    worker.publish(true);
                }
                if let Err(error) = worker.handle(request) {
                    worker.shared.notice(error);
                }
                worker.publish(false);
            }
            Ok(Message::Wake) => {}
            Ok(Message::Shutdown(ack)) => {
                worker.apply_settings();
                let result = worker.stop().and_then(|()| worker.persist_settings());
                let done = result.is_ok();
                let _ = ack.send(result);
                if done {
                    break;
                }
                worker.publish(false);
            }
            Err(RecvTimeoutError::Timeout) if running && Instant::now() >= worker.frame_due => {
                worker.frame()
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = worker.stop();
                let _ = worker.persist_settings();
                break;
            }
        }
    }
}

impl Worker {
    fn inspect_controllers(&mut self, now: Instant) {
        let (status, notice) = self
            .controllers
            .inspect(now, self.settings.swap_controller_ab);
        if let Some(message) = notice {
            self.shared.notice(message);
        }
        let mut snapshot = lock(&self.shared.snapshot);
        if snapshot.controllers != status {
            snapshot.controllers = status;
            drop(snapshot);
            self.ctx.request_repaint();
        }
    }

    fn set_paused(&mut self, paused: bool) {
        if let Some(session) = &mut self.session {
            session.paused = paused;
        }
        if paused {
            *lock(&self.shared.keyboard) = Input::default();
        }
        self.reset_clock();
        self.sync_audio();
    }

    fn is_running(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            !s.paused && !self.input_blocked && (self.focus || !self.settings.pause_unfocused)
        })
    }

    fn publish(&self, busy: bool) {
        let running = self.is_running();
        let mut snapshot = lock(&self.shared.snapshot);
        snapshot.playing = self.session.as_ref().map(|s| s.entry.clone());
        snapshot.capabilities = self
            .session
            .as_ref()
            .map(|s| s.core.capabilities())
            .unwrap_or_default();
        snapshot.paused = self.session.is_some() && !running;
        snapshot.speed = self.speed;
        snapshot.slot = self.slot;
        snapshot.fps = if running { self.fps } else { 0.0 };
        snapshot.busy = busy;
        drop(snapshot);
        self.ctx.request_repaint();
    }

    fn catalog_changed(&self) {
        if let Some(catalog) = &self.catalog {
            lock(&self.shared.snapshot).entries = catalog.entries();
        }
    }

    fn apply_settings(&mut self) {
        let pending = lock(&self.shared.pending_settings).take();
        if let Some(settings) = pending {
            let was_running = self.is_running();
            self.settings = settings;
            self.settings_dirty = true;
            if let Err(e) = self.persist_settings() {
                self.shared.notice(format!("Preferencias: {e}"));
            }
            if self.is_running() != was_running {
                self.reset_clock();
            }
            self.sync_audio();
            self.publish(false);
        }
    }

    fn persist_settings(&mut self) -> Result<()> {
        if self.settings_dirty {
            self.paths.write_settings(&self.settings)?;
            self.settings_dirty = false;
        }
        Ok(())
    }

    fn sync_audio(&mut self) {
        let silent = !self.is_running() || self.speed == 0 || self.settings.volume == 0.0;
        if let Some(audio) = &mut self.audio {
            audio.configure(silent, self.settings.volume);
        }
    }

    fn refresh_audio(&mut self) {
        let now = Instant::now();
        if self.audio.as_ref().is_some_and(Audio::failed) {
            self.audio = None;
            self.audio_retry_at = now + AUDIO_RETRY;
            self.audio_issue = true;
            self.shared
                .notice("Se perdió la salida de audio. Buscando una salida disponible.");
        }
        if self.safe
            || self.audio.is_some()
            || now < self.audio_retry_at
            || self.speed == 0
            || self.settings.volume == 0.0
        {
            return;
        }
        match Audio::open() {
            Ok(audio) => {
                self.audio = Some(audio);
                if self.audio_issue {
                    self.shared.notice("Salida de audio restablecida.");
                    self.audio_issue = false;
                }
                self.sync_audio();
            }
            Err(error) => {
                self.audio_retry_at = now + AUDIO_RETRY;
                if !self.audio_issue {
                    self.shared.notice(format!("Audio no disponible: {error}"));
                    self.audio_issue = true;
                }
            }
        }
    }

    fn reset_clock(&mut self) {
        self.frame_due = Instant::now();
        self.fps_epoch = self.frame_due;
        self.frames_run = 0;
        self.fps = 0.0;
        self.last_video = None;
    }

    fn catalog(&mut self) -> Result<&mut Catalog> {
        self.catalog
            .as_mut()
            .ok_or_else(|| "La biblioteca no está disponible.".into())
    }

    fn attach_sidecar_cover(&self, mut entry: Entry) -> (Entry, bool) {
        if entry.cover.is_none()
            && let Some(sidecar) = rom::find_sidecar_cover(&entry.path)
            && let Ok(cover) = self.paths.cover(&entry.id, &sidecar)
        {
            entry.cover = Some(cover);
            entry.cover_revision = entry.cover_revision.saturating_add(1);
            return (entry, true);
        }
        (entry, false)
    }

    fn import_one(&mut self, entry: Entry) -> Result<Entry> {
        let existing = self.catalog()?.get(&entry.id).ok().cloned();
        if let Some(previous) = existing {
            let moved = !previous.path.is_file() && previous.path != entry.path;
            let candidate = if moved {
                Entry {
                    path: entry.path,
                    ..previous
                }
            } else {
                previous
            };
            let (updated, cover_added) = self.attach_sidecar_cover(candidate);
            if moved || cover_added {
                self.catalog()?.upsert(updated.clone())?;
            }
            return Ok(updated);
        }
        let (entry, _) = self.attach_sidecar_cover(entry);
        self.catalog()?.upsert(entry.clone())?;
        Ok(entry)
    }

    fn import(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        if paths.is_empty() {
            return Err("No se encontraron ROMs admitidas.".into());
        }
        let mut accepted = 0;
        let mut failed = 0;
        let mut first_error = None;
        for path in paths.into_iter().take(4096) {
            match read_rom(&path).and_then(|(entry, _)| self.import_one(entry)) {
                Ok(_) => accepted += 1,
                Err(e) => {
                    failed += 1;
                    if first_error.is_none() {
                        first_error = Some(e);
                    }
                }
            }
        }
        self.catalog_changed();
        self.shared.notice(format!(
            "{accepted} ROM(s) encontradas, {failed} rechazadas. {}",
            first_error.unwrap_or_default()
        ));
        Ok(())
    }

    fn start_game(&mut self, entry: Entry, rom: Vec<u8>, recover: bool) -> Result<()> {
        self.stop()?;
        let mut core = catch_unwind(AssertUnwindSafe(|| {
            crabmon_emulation::load(entry.console, rom, None)
        }))
        .map_err(|_| "El motor rechazó la ROM de forma inesperada.".to_owned())?
        .map_err(display)?;
        if let Some(battery) = self.paths.read_battery(&entry.id)? {
            core.restore_battery(&battery).map_err(display)?;
        }
        if recover
            && core.capabilities().states
            && let Err(e) = self.paths.load_state(&mut *core, &entry, None)
        {
            self.shared.notice(format!("Punto de recuperación: {e}"));
        }
        let entry = Entry {
            last_played: Some(unix_time()),
            ..self.catalog()?.get(&entry.id)?.clone()
        };
        let (entry, _) = self.attach_sidecar_cover(entry);
        self.catalog()?.upsert(entry.clone())?;
        self.session = Some(Session {
            entry,
            core,
            paused: false,
            run_since: None,
            uncommitted_time: Duration::ZERO,
            checkpoint_at: Instant::now() + CHECKPOINT,
            session_frames: 0,
            auto_cover_attempted: false,
        });
        self.catalog_changed();
        self.reset_clock();
        self.sync_audio();
        Ok(())
    }

    fn play(&mut self, entry: Entry, recover: bool) -> Result<()> {
        let (found, rom) = read_rom(&entry.path).map_err(|e| {
            format!(
                "No se pudo abrir {}. Usa Localizar si moviste el archivo. {e}",
                entry.title
            )
        })?;
        if found.id != entry.id {
            return Err("El archivo cambió desde la importación. Importa la nueva ROM o localiza la original.".into());
        }
        self.start_game(entry, rom, recover)
    }

    fn stop(&mut self) -> Result<()> {
        if let Some(session) = self.session.as_mut() {
            session.paused = true;
            session.set_running(false);
        }
        self.sync_audio();
        if let Some(session) = self.session.as_mut() {
            let catalog = self
                .catalog
                .as_mut()
                .ok_or("La biblioteca no está disponible.")?;
            session.checkpoint(&self.paths, catalog, false)?;
            if session.core.capabilities().states
                && let Err(error) = self
                    .paths
                    .save_state(&mut *session.core, &session.entry, None)
            {
                self.shared
                    .notice(format!("Punto de recuperación: {error}"));
            }
            self.session = None;
            *lock(&self.shared.camera) = None;
            *lock(&self.shared.keyboard) = Input::default();
            self.catalog_changed();
        }
        Ok(())
    }

    fn state(&mut self, save: bool, recovery: bool) -> Result<()> {
        let session = self.session.as_mut().ok_or("Abre un juego primero.")?;
        if !session.core.capabilities().states {
            return Err("Este motor no admite estados.".into());
        }
        let slot = (!recovery).then_some(self.slot);
        if save {
            self.paths
                .save_state(&mut *session.core, &session.entry, slot)?;
            self.shared
                .notice(format!("Estado guardado en ranura {}.", self.slot));
        } else if self
            .paths
            .load_state(&mut *session.core, &session.entry, slot)?
        {
            self.shared.publish_frame(session.core.frames());
            if let Some(audio) = &mut self.audio {
                audio.flush();
            }
            self.shared.notice("Estado recuperado.");
        } else {
            return Err("No hay un estado guardado para esta ranura.".into());
        }
        Ok(())
    }

    fn handle(&mut self, request: Request) -> Result<()> {
        match request {
            Request::Import(paths) => self.import(paths)?,
            Request::ImportFolder(path) => self.import(rom::folder_roms(path)?)?,
            Request::OpenPath(path) => {
                let (entry, bytes) = read_rom(&path)?;
                let entry = self.import_one(entry)?;
                self.catalog_changed();
                self.start_game(entry, bytes, false)?;
            }
            Request::Play(id) => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|session| session.entry.id == id)
                {
                    self.set_paused(false);
                } else {
                    let entry = self.catalog()?.get(&id)?.clone();
                    self.play(entry, false)?;
                }
            }
            Request::Resume => {
                if self.session.is_some() {
                    self.set_paused(false);
                } else {
                    let entry = self
                        .catalog()?
                        .recent()
                        .ok_or("Aún no hay una partida reciente.")?;
                    self.play(entry, true)?;
                }
            }
            Request::Suspend => self.set_paused(true),
            Request::TogglePause => {
                let paused = self.session.as_ref().is_some_and(|session| !session.paused);
                self.set_paused(paused);
            }
            Request::Focus { window, blocked } => {
                let was_running = self.is_running();
                self.focus = window;
                self.input_blocked = blocked;
                if !window || blocked {
                    *lock(&self.shared.keyboard) = Input::default();
                }
                if self.is_running() != was_running {
                    self.reset_clock();
                    self.sync_audio();
                }
            }
            Request::WatchControllers(watching) => self.controllers.watch(watching),
            Request::SelectController(id) => self.controllers.select(id),
            Request::Speed(speed) if matches!(speed, 0 | 1 | 2 | 4 | 8) => {
                if self.speed != speed {
                    self.speed = speed;
                    if let Some(audio) = &mut self.audio {
                        audio.flush();
                    }
                    self.reset_clock();
                    self.sync_audio();
                }
            }
            Request::Speed(_) => return Err("Velocidad incompatible.".into()),
            Request::Favorite(id) => {
                let catalog = self.catalog()?;
                let mut entry = catalog.get(&id)?.clone();
                entry.favorite = !entry.favorite;
                catalog.upsert(entry)?;
                self.catalog_changed();
            }
            Request::Remove(id) => {
                if self.session.as_ref().is_some_and(|s| s.entry.id == id) {
                    self.stop()?;
                }
                self.catalog()?.remove(&id)?;
                self.catalog_changed();
            }
            Request::Relocate(id, path) => {
                let (found, _) = read_rom(&path)?;
                if found.id != id {
                    return Err("El archivo seleccionado no coincide con la ROM importada.".into());
                }
                let catalog = self.catalog()?;
                let entry = Entry {
                    path: found.path,
                    ..catalog.get(&id)?.clone()
                };
                catalog.upsert(entry)?;
                self.catalog_changed();
            }
            Request::Cover(id, path) => self.set_cover(&id, &path)?,
            Request::SaveState => self.state(true, false)?,
            Request::LoadState => self.state(false, false)?,
            Request::Recovery => self.state(false, true)?,
            Request::Slot(slot) if (1..=9).contains(&slot) => self.slot = slot,
            Request::Slot(_) => return Err("Ranura inválida.".into()),
            Request::Screenshot => {
                let session = self.session.as_ref().ok_or("Abre un juego primero.")?;
                let frame = session
                    .core
                    .frames()
                    .first()
                    .ok_or("Aún no hay una imagen del juego.")?;
                let path = self.paths.screenshot(&session.entry.id, frame)?;
                self.shared
                    .notice(format!("Captura guardada en {}", path.display()));
            }
            Request::Reset => {
                let entry = self
                    .session
                    .as_ref()
                    .ok_or("Abre un juego primero.")?
                    .entry
                    .clone();
                self.play(entry, false)?;
            }
            Request::CheckUpdates => self.check_updates(),
            Request::DownloadUpdate => self.start_download()?,
            Request::CancelUpdate => {
                if let Some(download) = &self.download {
                    download.cancel();
                }
            }
        }
        Ok(())
    }

    fn set_cover(&mut self, id: &str, path: &Path) -> Result<()> {
        let mut entry = self.catalog()?.get(id)?.clone();
        entry.cover = Some(self.paths.cover(id, path)?);
        entry.cover_revision = entry.cover_revision.saturating_add(1);
        self.catalog()?.upsert(entry)?;
        self.catalog_changed();
        Ok(())
    }

    fn frame(&mut self) {
        self.refresh_audio();
        let keyboard = if self.focus {
            *lock(&self.shared.keyboard)
        } else {
            Input::default()
        };
        let (input, controller_turbo, controller_notice) =
            if self.focus || self.settings.background_controller {
                self.controllers
                    .apply(keyboard, self.settings.swap_controller_ab)
            } else {
                (keyboard, false, None)
            };
        if let Some(notice) = controller_notice {
            self.shared.notice(notice);
        }
        let effective_speed = if controller_turbo && self.speed == 1 {
            2
        } else {
            self.speed
        };
        let Some(session) = &mut self.session else {
            return;
        };
        session.core.set_input(input);
        if catch_unwind(AssertUnwindSafe(|| session.core.run_frame())).is_err() {
            self.session = None;
            self.sync_audio();
            *lock(&self.shared.camera) = None;
            *lock(&self.shared.keyboard) = Input::default();
            self.shared
                .notice("El motor interrumpió la partida. Se conservó el último guardado.");
            self.publish(false);
            return;
        }
        session.session_frames = session.session_frames.saturating_add(1);
        let auto_cover_frame = if session.entry.cover.is_none()
            && !session.auto_cover_attempted
            && session.session_frames >= AUTO_COVER_FRAMES
            && (session.session_frames - AUTO_COVER_FRAMES).is_multiple_of(15)
        {
            session
                .core
                .frames()
                .first()
                .filter(|frame| is_non_blank_frame(frame))
                .cloned()
        } else {
            None
        };
        self.audio_samples.clear();
        session.core.drain_audio(&mut self.audio_samples);
        if let Some(audio) = &mut self.audio {
            audio.push(
                &self.audio_samples,
                session.core.sample_rate(),
                effective_speed,
            );
        }
        let now = Instant::now();
        let display_frame = effective_speed == 1
            || self
                .last_video
                .is_none_or(|frame| now.duration_since(frame) >= Duration::from_millis(16));
        if display_frame {
            self.last_video = Some(now);
            self.shared.publish_frame(session.core.frames());
            self.ctx.request_repaint();
        }
        let interval = Duration::from_secs_f64(
            1.0 / (session.core.fps().clamp(1.0, 120.0) * f64::from(effective_speed.max(1))),
        );
        self.frame_due = if effective_speed == 0
            || now.saturating_duration_since(self.frame_due) > interval * 3
        {
            now
        } else {
            self.frame_due + interval
        };
        self.frames_run += 1;
        let elapsed = self.fps_epoch.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.fps = f64::from(self.frames_run) / elapsed.as_secs_f64();
            self.frames_run = 0;
            self.fps_epoch = now;
            lock(&self.shared.snapshot).fps = self.fps;
        }
        if let Some(frame) = auto_cover_frame {
            self.capture_auto_cover(&frame);
        }
    }

    fn capture_auto_cover(&mut self, frame: &VideoFrame) {
        let Some(session) = &mut self.session else {
            return;
        };
        session.auto_cover_attempted = true;
        let id = session.entry.id.clone();
        let Ok(cover) = capture_frame_cover(&self.paths, &id, frame) else {
            return;
        };
        session.entry.cover = Some(cover.clone());
        session.entry.cover_revision = session.entry.cover_revision.saturating_add(1);
        if let Some(catalog) = self.catalog.as_mut()
            && let Ok(mut updated) = catalog.get(&id).cloned()
        {
            updated.cover = Some(cover);
            updated.cover_revision = updated.cover_revision.saturating_add(1);
            if catalog.upsert(updated).is_ok() {
                self.catalog_changed();
                self.publish(false);
            }
        }
    }

    fn check_updates(&mut self) {
        if self.safe {
            lock(&self.shared.snapshot).update_status =
                Some("Las consultas de actualización están desactivadas en modo seguro.".into());
            return;
        }
        if self.update_rx.is_some() {
            return;
        }
        let Some(repository) = crabmon_update::configured_repository() else {
            lock(&self.shared.snapshot).update_status = Some(
                "Esta compilación no tiene un repositorio oficial de actualizaciones configurado."
                    .into(),
            );
            return;
        };
        self.last_check = Some(unix_time());
        if let Err(e) = self.paths.mark_update_checked() {
            self.shared
                .notice(format!("Registro de actualizaciones: {e}"));
        }
        let (tx, rx) = mpsc::sync_channel(1);
        match thread::Builder::new()
            .name("crabmon-updates".into())
            .spawn(move || {
                let result = crabmon_update::check_latest(repository, env!("CARGO_PKG_VERSION"))
                    .map(|release| {
                        release.map(|r| UpdateInfo {
                            version: r.version,
                            notes: r.notes,
                            download_bytes: r.download_bytes,
                            release_url: r.release_url,
                        })
                    })
                    .map_err(display);
                let _ = tx.send(result);
            }) {
            Ok(_) => {
                self.update_rx = Some(rx);
                lock(&self.shared.snapshot).update_status = Some("Consultando GitHub…".into());
            }
            Err(e) => {
                lock(&self.shared.snapshot).update_status =
                    Some(format!("No se pudo iniciar la consulta: {e}"))
            }
        }
    }

    fn poll_updates(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("La consulta se interrumpió.".into()),
        };
        self.update_rx = None;
        match result {
            Ok(Some(info)) => {
                self.shared.notice(format!(
                    "CrabMon {} disponible en GitHub Releases.",
                    info.version
                ));
                let mut snapshot = lock(&self.shared.snapshot);
                snapshot.update = Some(info);
                snapshot.update_status = None;
                drop(snapshot);
                let idle = lock(&self.shared.snapshot).update_progress == UpdateProgress::Idle;
                if self.settings.automatic_update_download
                    && idle
                    && let Err(error) = self.start_download()
                {
                    self.shared.notice(format!("Descarga automática: {error}"));
                }
            }
            Ok(None) => {
                let mut snapshot = lock(&self.shared.snapshot);
                snapshot.update = None;
                snapshot.update_status = Some("No hay una versión estable más reciente.".into());
            }
            Err(e) => lock(&self.shared.snapshot).update_status = Some(e),
        }
        self.ctx.request_repaint();
    }

    fn start_download(&mut self) -> Result<()> {
        if self.download.is_some() {
            return Ok(());
        }
        let cache = self
            .paths
            .installer_cache()
            .filter(|_| !self.safe)
            .ok_or("Usa el paquete oficial para actualizar esta instalación.")?;
        crabmon_update::configured_key().map_err(display)?;
        let repo = crabmon_update::configured_repository()
            .ok_or("Falta el repositorio de actualizaciones.")?;
        let version = lock(&self.shared.snapshot)
            .update
            .as_ref()
            .map(|info| info.version.clone())
            .ok_or("Busca una actualización primero.")?;
        let download = Download::start(
            cache,
            repo,
            version,
            Arc::clone(&self.shared),
            self.ctx.clone(),
        )?;
        *lock(&self.shared.staged_update) = None;
        lock(&self.shared.snapshot).update_progress = UpdateProgress::Downloading {
            received: 0,
            total: 0,
        };
        self.download = Some(download);
        Ok(())
    }

    fn poll_download(&mut self) {
        let Some(download) = &self.download else {
            return;
        };
        let result = match download.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("La descarga se interrumpió.".into()),
        };
        self.download = None;
        let progress = match result {
            Ok(staged) => {
                *lock(&self.shared.staged_update) = Some(staged);
                self.shared
                    .notice("El instalador se descargó y su firma es válida.");
                UpdateProgress::Ready
            }
            Err(error) => UpdateProgress::Failed(error),
        };
        lock(&self.shared.snapshot).update_progress = progress;
        self.ctx.request_repaint();
    }
}

fn is_non_blank_frame(frame: &VideoFrame) -> bool {
    if frame.width == 0 || frame.height == 0 || frame.rgba.len() < 8 {
        return false;
    }
    let first = &frame.rgba[..4];
    frame.rgba.chunks_exact(4).any(|pixel| pixel != first)
}

fn capture_frame_cover(paths: &Paths, id: &str, frame: &VideoFrame) -> Result<PathBuf> {
    let pixels =
        image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, frame.rgba.clone())
            .ok_or_else(|| "El fotograma no tiene el tamaño esperado.".to_owned())?;
    let mut bytes = Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(display)?;
    let mut tmp = tempfile::NamedTempFile::new().map_err(display)?;
    tmp.write_all(bytes.get_ref()).map_err(display)?;
    tmp.flush().map_err(display)?;
    paths.cover(id, tmp.path())
}
