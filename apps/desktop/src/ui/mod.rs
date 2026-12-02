mod arcade;
mod commands;
mod covers;
mod dialogs;
mod library;
mod player;
mod preferences;

use crate::Startup;
use crate::services::{Request, Services, Settings, Snapshot, Theme, UpdateProgress};
use commands::{CONTROLS, Chord, Command, GameKey, SPECS, spec};
use crabmon_emulation::Input;
use dialogs::Dialog;
use eframe::egui::{self, Context, Event, Key, Ui, ViewportCommand};
use preferences::Remap;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

mod overlays;
mod style;

enum Action {
    Command(Command),
    Request(Request),
    Dialog(Dialog),
    Grid(bool),
    ShowFps(bool),
    ToggleTheme,
    Remove(String, String),
}

enum Overlay {
    Commands { palette: bool },
    Settings,
    Reset,
    Remove { id: String, title: String },
    Slots,
    Updates,
    UpdateFailure(String),
    CloseError(String),
}

struct Capture {
    path: PathBuf,
    require_frame: bool,
    first_game_frame: Option<Instant>,
    wait_frames: u8,
    requested: bool,
    saved: Option<Receiver<Result<(), String>>>,
    started: Instant,
}

pub struct Desktop {
    services: Services,
    settings: Settings,
    startup: Option<Startup>,
    logo: Option<egui::TextureHandle>,
    library: library::Library,
    player: player::Player,
    covers: covers::Covers,
    playing_id: Option<String>,
    library_visible: bool,
    overlay: Option<Overlay>,
    preferences_tab: preferences::Tab,
    remap: Option<Remap>,
    remap_error: Option<String>,
    palette: overlays::PaletteState,
    dialog: Option<Receiver<Option<Request>>>,
    notices: VecDeque<(String, Instant)>,
    keys: BTreeSet<Key>,
    shift_held: bool,
    shift_was_held: bool,
    focus: Option<(bool, bool)>,
    watching_controllers: bool,
    startup_zen: bool,
    capture: Option<Capture>,
    shutdown_done: bool,
    update_install_attempted: bool,
}

impl Desktop {
    pub fn new(services: Services, startup: Startup) -> Self {
        let settings = services.snapshot().settings;
        Self {
            services,
            settings,
            startup: Some(startup),
            logo: None,
            library: library::Library::default(),
            player: player::Player::default(),
            covers: covers::Covers::default(),
            playing_id: None,
            library_visible: true,
            overlay: None,
            dialog: None,
            preferences_tab: preferences::Tab::default(),
            remap: None,
            remap_error: None,
            palette: overlays::PaletteState::default(),
            notices: VecDeque::new(),
            keys: BTreeSet::new(),
            shift_held: false,
            shift_was_held: false,
            focus: None,
            watching_controllers: false,
            startup_zen: false,
            capture: None,
            shutdown_done: false,
            update_install_attempted: false,
        }
    }

    fn start(&mut self, ctx: &Context) {
        let Some(startup) = self.startup.take() else {
            return;
        };
        style::install(ctx);
        self.logo = style::load_logo(ctx);
        self.apply_appearance(ctx);
        self.startup_zen = startup.zen;
        self.player.fullscreen = startup.fullscreen;
        if let Some(path) = startup.capture {
            self.capture = Some(Capture {
                path,
                require_frame: startup.capture_frame,
                first_game_frame: None,
                wait_frames: 2,
                requested: false,
                saved: None,
                started: Instant::now(),
            });
        }
        if let Some(path) = startup.open {
            self.send(Request::OpenPath(path));
        } else if startup.resume {
            self.send(Request::Resume);
        }
    }

    fn apply_appearance(&mut self, ctx: &Context) {
        ctx.set_theme(match self.settings.theme {
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
            Theme::System => egui::ThemePreference::System,
        });
        ctx.set_zoom_factor(self.settings.zoom);
        let level = if self.settings.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        self.player.update_filter(self.settings.bilinear);
    }

    fn apply_settings(&mut self, ctx: &Context, settings: Settings) {
        self.settings = settings;
        self.apply_appearance(ctx);
        self.services.configure(self.settings.clone());
    }

    fn send(&mut self, request: Request) {
        if !self.services.send(request) {
            self.notice("El proceso está ocupado. Inténtalo de nuevo.".to_owned());
        }
    }

    fn notice(&mut self, message: String) {
        if self.notices.len() >= 4 {
            self.notices.pop_front();
        }
        self.notices
            .push_back((message, Instant::now() + Duration::from_secs(6)));
    }

    fn poll(&mut self, ctx: &Context, snap: &Snapshot) {
        self.covers.poll(ctx);
        if let Some(dialog) = &self.dialog {
            match dialog.try_recv() {
                Ok(reply) => {
                    self.dialog = None;
                    if let Some(request) = reply {
                        if matches!(request, Request::OpenPath(_)) {
                            self.library_visible = false;
                        }
                        self.send(request);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.dialog = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let id = snap.playing.as_ref().map(|entry| entry.id.as_str());
        if self.playing_id.as_deref() != id {
            self.playing_id = id.map(str::to_owned);
            self.player.clear();
            self.clear_keys();
            self.library_visible = id.is_none();
            if id.is_some() && self.startup_zen {
                self.startup_zen = false;
                self.set_zen(ctx, true);
            } else if id.is_none() && self.player.zen {
                self.set_zen(ctx, false);
            }
        }
        if let Some(frames) = self.services.take_frame() {
            if snap.playing.is_some() {
                self.player.submit(ctx, &frames, self.settings.bilinear);
            }
            self.services.recycle_frame(frames);
        }
        for notice in self.services.take_notices() {
            self.notice(notice);
        }
        let now = Instant::now();
        self.notices.retain(|(_, end)| *end > now);
        let window = ctx.input(|input| input.focused);
        let blocked = self.dialog.is_some() || self.overlay.is_some() || self.library_visible;
        if self.focus != Some((window, blocked)) {
            self.clear_keys();
            if self.services.send(Request::Focus { window, blocked }) {
                self.focus = Some((window, blocked));
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn perform(&mut self, ctx: &Context, snap: &Snapshot, action: Action) {
        match action {
            Action::Command(command) => self.command(ctx, snap, command),
            Action::Request(request) => {
                if matches!(
                    request,
                    Request::Play(_) | Request::Resume | Request::OpenPath(_)
                ) {
                    self.library_visible = false;
                }
                self.send(request);
            }
            Action::Dialog(dialog) => self.open_dialog(ctx, dialog),
            Action::Grid(grid) => {
                let mut settings = self.settings.clone();
                settings.grid_view = grid;
                self.apply_settings(ctx, settings);
            }
            Action::ShowFps(show_fps) => {
                let mut settings = self.settings.clone();
                settings.show_fps = show_fps;
                self.apply_settings(ctx, settings);
            }
            Action::ToggleTheme => {
                let mut settings = self.settings.clone();
                settings.theme = if ctx.theme() == egui::Theme::Dark {
                    Theme::Light
                } else {
                    Theme::Dark
                };
                self.apply_settings(ctx, settings);
            }
            Action::Remove(id, title) => self.open_overlay(Overlay::Remove { id, title }),
        }
        ctx.request_repaint();
    }

    fn command(&mut self, ctx: &Context, snap: &Snapshot, command: Command) {
        if command == Command::Zen && self.player.zen {
            self.set_zen(ctx, false);
            return;
        }
        if !command.enabled(snap, self.player.screen_count()) {
            return;
        }
        if spec(command).confirms {
            self.open_overlay(Overlay::Reset);
            return;
        }
        match command {
            Command::Open => self.open_dialog(ctx, Dialog::Open),
            Command::Import => self.open_dialog(ctx, Dialog::Import),
            Command::Folder => self.open_dialog(ctx, Dialog::Folder),
            Command::Library => {
                self.set_zen(ctx, false);
                self.set_fullscreen(ctx, false);
                self.library_visible = true;
                self.clear_keys();
                self.send(Request::Suspend);
            }
            Command::Resume => {
                self.library_visible = false;
                self.send(Request::Resume);
            }
            Command::Palette | Command::Shortcuts => {
                let palette = command == Command::Palette;
                self.palette.reset();
                self.open_overlay(Overlay::Commands { palette });
            }
            Command::View => {
                self.set_zen(ctx, false);
                let mut settings = self.settings.clone();
                settings.arcade_mode = !settings.arcade_mode;
                self.apply_settings(ctx, settings);
            }
            Command::Controls => {
                self.preferences_tab = preferences::Tab::Game;
                self.open_overlay(Overlay::Settings);
            }
            Command::Save => self.send(Request::SaveState),
            Command::Slot => self.open_overlay(Overlay::Slots),
            Command::Load => self.send(Request::LoadState),
            Command::Recovery => self.send(Request::Recovery),
            Command::Screen => self.player.next_screen(),
            Command::Zen => {
                self.library_visible = false;
                self.set_zen(ctx, true);
            }
            Command::Fullscreen => {
                self.set_fullscreen(ctx, !self.player.fullscreen);
            }
            Command::Screenshot => self.send(Request::Screenshot),
            Command::Speed => self.send(Request::Speed(if snap.speed == 1 { 2 } else { 1 })),
            Command::Pause => {
                self.clear_keys();
                self.send(Request::TogglePause);
            }
            Command::Theme => {
                let mut settings = self.settings.clone();
                settings.theme = match settings.theme {
                    Theme::System => Theme::Light,
                    Theme::Light => Theme::Dark,
                    Theme::Dark => Theme::System,
                };
                self.apply_settings(ctx, settings);
            }
            Command::Updates => {
                self.send(Request::CheckUpdates);
                self.open_overlay(Overlay::Updates);
            }
            Command::Settings => self.open_overlay(Overlay::Settings),
            Command::Reset => unreachable!("reset has a confirmation"),
            Command::Quit => self.close(ctx),
        }
    }

    fn open_overlay(&mut self, overlay: Overlay) {
        self.overlay = Some(overlay);
        self.clear_keys();
    }

    fn open_dialog(&mut self, ctx: &Context, dialog: Dialog) {
        if self.dialog.is_none() {
            self.clear_keys();
            self.dialog = Some(dialog.spawn(ctx.clone()));
        }
    }

    fn set_zen(&mut self, ctx: &Context, zen: bool) {
        if zen == self.player.zen {
            return;
        }
        self.player.zen = zen;
        ctx.send_viewport_cmd(ViewportCommand::Decorations(!zen));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(!self.player.immersive()));
    }

    fn set_fullscreen(&mut self, ctx: &Context, fullscreen: bool) {
        if fullscreen != self.player.fullscreen {
            self.player.fullscreen = fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(fullscreen));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(
                self.library_visible || !self.player.immersive(),
            ));
        }
    }

    fn close(&mut self, ctx: &Context) {
        if self.shutdown_done {
            return;
        }
        if self.settings.automatic_update_check
            && self.settings.automatic_update_download
            && !self.update_install_attempted
            && !self.services.is_shutdown()
            && self.services.snapshot().update_progress == UpdateProgress::Ready
        {
            self.install_update(ctx);
            return;
        }
        self.clear_keys();
        self.remember_window(ctx);
        match self.services.shutdown() {
            Ok(()) => self.finish_close(ctx),
            Err(error) => self.open_overlay(Overlay::CloseError(error)),
        }
    }

    fn install_update(&mut self, ctx: &Context) {
        self.update_install_attempted = true;
        self.clear_keys();
        self.remember_window(ctx);
        match self.services.install_update() {
            Ok(()) => self.finish_close(ctx),
            Err(error) => self.open_overlay(Overlay::UpdateFailure(error)),
        }
    }

    fn finish_close(&mut self, ctx: &Context) {
        self.shutdown_done = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn remember_window(&mut self, ctx: &Context) {
        if !self.player.fullscreen {
            let (inner, outer) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
            self.settings.window_size = inner.map(|rect| rect.size().into());
            self.settings.window_position = outer.map(|rect| [rect.min.x, rect.min.y]);
        }
        self.services.configure(self.settings.clone());
    }

    fn shortcuts(&mut self, ctx: &Context, snap: &Snapshot) {
        let modal = self.overlay.is_some() || self.dialog.is_some();
        let menu = egui::Popup::is_any_open(ctx);
        let typing = ctx.egui_wants_keyboard_input() && self.library_visible;
        let chords = pressed_chords(ctx);
        for chord in chords {
            if chord.key == Key::F11 && chord.mods.is_none() && self.player.fullscreen {
                consume(ctx, chord);
                self.set_fullscreen(ctx, false);
                continue;
            }
            if chord.key == Key::F10 && chord.mods.is_none() && self.player.zen {
                consume(ctx, chord);
                self.set_zen(ctx, false);
                continue;
            }
            if modal || menu || (typing && chord.navigates_text()) {
                continue;
            }
            if let Some(found) = SPECS.iter().find(|spec| {
                spec.binding(&self.settings) == Some(chord)
                    && spec.command.enabled(snap, self.player.screen_count())
            }) {
                consume(ctx, chord);
                self.command(ctx, snap, found.command);
                if self.overlay.is_some() || self.dialog.is_some() || self.shutdown_done {
                    break;
                }
            }
        }
    }

    fn clear_keys(&mut self) {
        self.keys.clear();
        self.shift_held = false;
        self.services.set_input(Input::default());
    }

    fn keyboard_input(&mut self, ctx: &Context, snap: &Snapshot) -> Input {
        let focused = ctx.input(|i| i.focused);
        let right_shift = right_shift(ctx, focused);
        let shift_pressed = right_shift && !self.shift_was_held;
        self.shift_was_held = right_shift;
        let blocked = !focused
            || self.library_visible
            || snap.playing.is_none()
            || snap.paused
            || self.overlay.is_some()
            || self.dialog.is_some()
            || egui::Popup::is_any_open(ctx);
        if blocked {
            self.clear_keys();
            return Input::default();
        }
        let ctrl_held = ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt || i.modifiers.mac_cmd);
        if ctrl_held {
            self.clear_keys();
            return Input::default();
        }

        let keys = std::array::from_fn::<_, 10, _>(|index| CONTROLS[index].binding(&self.settings));
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if !keys.contains(&GameKey::Key(*key)) {
                    return true;
                }
                if !pressed {
                    self.keys.remove(key);
                } else if !repeat && !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd {
                    self.keys.insert(*key);
                }
                false
            });
        });
        self.shift_held = right_shift && (shift_pressed || self.shift_held);
        let held = |binding| match binding {
            GameKey::Key(key) => self.keys.contains(&key),
            GameKey::RightShift => self.shift_held,
        };
        let [up, down, left, right, a, b, l, r, start, select] = keys.map(held);
        Input {
            up,
            down,
            left,
            right,
            a,
            b,
            l,
            r,
            start,
            select,
        }
    }

    fn capture(&mut self, ctx: &Context, busy: bool) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        if let Some(saved) = &capture.saved {
            if let Ok(result) = saved.try_recv() {
                self.capture = None;
                match result {
                    Ok(()) => self.close(ctx),
                    Err(error) => {
                        eprintln!("{error}");
                        self.close(ctx);
                    }
                }
                return;
            }
        } else if capture.requested {
            let image = ctx.input(|input| {
                input.events.iter().find_map(|event| match event {
                    Event::Screenshot {
                        user_data, image, ..
                    } if user_data
                        .data
                        .as_deref()
                        .and_then(|data| data.downcast_ref::<&str>())
                        == Some(&"CrabMon UI capture") =>
                    {
                        Some(std::sync::Arc::clone(image))
                    }
                    _ => None,
                })
            });
            if let Some(image) = image {
                let path = capture.path.clone();
                let (tx, rx) = mpsc::sync_channel(1);
                capture.saved = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let result = image::save_buffer_with_format(
                        path,
                        image.as_raw(),
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    )
                    .map_err(|error| format!("No se pudo guardar la captura: {error}"));
                    let _ = tx.send(result);
                    ctx.request_repaint();
                });
            }
        } else if !busy && (!capture.require_frame || self.player.screen_count() > 0) {
            let ready = !capture.require_frame
                || capture
                    .first_game_frame
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    >= Duration::from_millis(1200);
            if ready {
                if capture.wait_frames == 0 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::new(
                        "CrabMon UI capture",
                    )));
                    capture.requested = true;
                } else {
                    capture.wait_frames -= 1;
                }
            }
        }
        if capture.started.elapsed() > Duration::from_secs(15) {
            self.capture = None;
            eprintln!("No se pudo obtener una captura de la ventana.");
            self.close(ctx);
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
}

impl eframe::App for Desktop {
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.start(&ctx);
        let snap = self.services.snapshot();
        self.poll(&ctx, &snap);
        if ctx.input(|input| input.viewport().close_requested()) && !self.shutdown_done {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close(&ctx);
        }
        if self.shutdown_done {
            return;
        }
        self.shortcuts(&ctx, &snap);
        let keyboard = self.keyboard_input(&ctx, &snap);
        if self.dialog.is_none() && self.overlay.is_none() {
            let files = ctx.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
            if !files.is_empty() {
                self.send(Request::Import(
                    files.iter().map(|file| file.path().to_owned()).collect(),
                ));
            }
        }

        let show_chrome = self.library_visible || !self.player.immersive();
        if show_chrome {
            let subtitle = if !self.library_visible {
                snap.playing.as_ref().map(|game| game.title.as_str())
            } else {
                None
            };
            style::window_titlebar(root, self.logo.as_ref(), subtitle);
            style::window_resize_handles(&ctx);
        }

        let (action, pointer) = if !self.library_visible && snap.playing.is_some() {
            self.player.show(root, &snap, &self.settings)
        } else {
            let library = egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(style::colors(root).canvas))
                .show(root, |ui| {
                    self.library
                        .show(ui, &snap, &self.settings, &mut self.covers)
                });
            (library.inner, Input::default())
        };
        if let Some(action) = action {
            self.perform(&ctx, &snap, action);
        }
        self.show_overlay(&ctx, &snap);
        let watching = matches!(self.overlay, Some(Overlay::Settings))
            && self.preferences_tab == preferences::Tab::Game;
        if watching != self.watching_controllers
            && self.services.send(Request::WatchControllers(watching))
        {
            self.watching_controllers = watching;
        }
        if !self.library_visible
            && self.player.immersive()
            && self.overlay.is_none()
            && self.dialog.is_none()
        {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        if let Some(remaining) = self.show_notice(&ctx) {
            ctx.request_repaint_after(remaining);
        }
        if !self.library_visible && self.overlay.is_none() && self.dialog.is_none() && !snap.paused
        {
            self.services.set_input(join(keyboard, pointer));
        } else {
            self.services.set_input(Input::default());
        }
        if snap.busy || self.dialog.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if !self.player.zen && !self.library_visible && !snap.paused {
            ctx.request_repaint_after(Duration::from_millis(24));
        }
        self.capture(&ctx, snap.busy);
    }
}

fn pressed_chords(ctx: &Context) -> Vec<Chord> {
    ctx.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => Some(Chord::from_event(*key, *modifiers)),
                _ => None,
            })
            .collect()
    })
}

fn consume(ctx: &Context, chord: Chord) {
    ctx.input_mut(|input| {
        input.events.retain(|event| !matches!(event, Event::Key { key, pressed: true, modifiers, .. } if Chord::from_event(*key, *modifiers) == chord));
    });
}

fn join(a: Input, b: Input) -> Input {
    Input {
        up: a.up || b.up,
        down: a.down || b.down,
        left: a.left || b.left,
        right: a.right || b.right,
        a: a.a || b.a,
        b: a.b || b.b,
        l: a.l || b.l,
        r: a.r || b.r,
        start: a.start || b.start,
        select: a.select || b.select,
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn right_shift(_ctx: &Context, focused: bool) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_RSHIFT};
    // SAFETY: GetAsyncKeyState reads the state of a fixed virtual key and takes no pointers.
    focused && unsafe { GetAsyncKeyState(i32::from(VK_RSHIFT)) < 0 }
}

#[cfg(not(windows))]
fn right_shift(ctx: &Context, focused: bool) -> bool {
    focused && ctx.input(|input| input.modifiers.matches_exact(egui::Modifiers::SHIFT))
}
