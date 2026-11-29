use super::commands::{Chord, Command, SPECS, Spec};
use super::preferences::{self, Remap};
use super::{Desktop, Overlay, consume, pressed_chords, style};
use crate::services::{Request, Settings, Snapshot, UpdateProgress};
use eframe::egui::{
    self, Align, Align2, Context, Key, Layout, Modal, RichText, ScrollArea, Ui, ViewportCommand,
    vec2,
};

#[derive(Default)]
pub(super) struct PaletteState {
    search: String,
    selected: usize,
    focus: bool,
}

impl PaletteState {
    pub fn reset(&mut self) {
        self.search.clear();
        self.selected = 0;
        self.focus = true;
    }
}

impl Desktop {
    pub(super) fn show_overlay(&mut self, ctx: &Context, snap: &Snapshot) {
        let Some(overlay) = self.overlay.take() else {
            return;
        };
        if self.player.immersive() {
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
        }
        let response = Modal::new(egui::Id::new("crabmon-dialog")).show(ctx, |ui| {
            let width = (ctx.content_rect().width() - 60.0).clamp(200.0, 560.0);
            ui.set_width(width);
            ui.set_max_width(width);
            self.overlay_body(ui, snap, &overlay)
        });
        match response.inner {
            Resolution::Keep if !response.should_close() => self.overlay = Some(overlay),
            Resolution::Keep | Resolution::Close if self.services.is_shutdown() => {
                self.finish_close(ctx);
            }
            Resolution::Command(command) => self.command(ctx, snap, command),
            Resolution::Send(request) => self.send(request),
            Resolution::InstallUpdate => self.install_update(ctx),
            Resolution::ShowUpdates => self.open_overlay(Overlay::Updates),
            Resolution::Close | Resolution::Keep => {
                self.remap = None;
                self.remap_error = None;
            }
        }
        if !self.library_visible && self.player.immersive() && self.overlay.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(false));
        }
    }

    fn overlay_body(&mut self, ui: &mut Ui, snap: &Snapshot, overlay: &Overlay) -> Resolution {
        match overlay {
            Overlay::Commands { palette } => {
                let ctx = ui.ctx().clone();
                let label = if *palette {
                    "Paleta de comandos"
                } else {
                    "Atajos de teclado"
                };
                if title(ui, label) {
                    return Resolution::Close;
                }
                if let Some(command) = show_commands(
                    ui,
                    &self.settings,
                    snap,
                    self.player.screen_count(),
                    &mut self.palette,
                    *palette,
                ) {
                    return Resolution::Command(command);
                }
                if !*palette && ui.button("Abrir paleta de comandos").clicked() {
                    return Resolution::Command(Command::Palette);
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    return Resolution::Close;
                }
                Resolution::Keep
            }
            Overlay::Settings => {
                let heading = if self.preferences_tab == preferences::Tab::Game {
                    "Controles"
                } else {
                    "Configuración"
                };
                if title(ui, heading) {
                    return Resolution::Close;
                }
                if let Some(remap) = self.remap {
                    self.show_remap(ui, remap);
                } else {
                    let mut settings = self.settings.clone();
                    let result =
                        preferences::show(ui, &mut settings, &mut self.preferences_tab, snap);
                    if result.changed {
                        self.apply_settings(ui.ctx(), settings);
                    }
                    if let Some(controller) = result.controller {
                        self.send(Request::SelectController(controller));
                    }
                    self.remap = result.remap;
                }
                Resolution::Keep
            }
            Overlay::Reset => {
                if title(ui, "¿Reiniciar el juego?") {
                    return Resolution::Close;
                }
                ui.label("La partida volverá al inicio. El progreso sin guardar se perderá.");
                confirm(ui, "Reiniciar", Request::Reset)
            }
            Overlay::Remove { id, title: game } => {
                if title(ui, "¿Quitar de la biblioteca?") {
                    return Resolution::Close;
                }
                ui.label(format!("Se quitará «{game}» del catálogo. El archivo original y sus partidas se conservarán."));
                confirm(ui, "Quitar juego", Request::Remove(id.clone()))
            }
            Overlay::Slots => {
                if title(ui, "Seleccionar ranura") {
                    return Resolution::Close;
                }
                ui.weak("F5 guarda en la ranura activa y F8 carga el estado de esa ranura.");
                let mut result = Resolution::Keep;
                ui.horizontal_wrapped(|ui| {
                    for slot in 1..=9 {
                        if ui
                            .selectable_label(snap.slot == slot, format!("Ranura {slot}"))
                            .clicked()
                        {
                            result = Resolution::Send(Request::Slot(slot));
                        }
                    }
                });
                result
            }
            Overlay::Updates => {
                if title(ui, "Actualizaciones") {
                    return Resolution::Close;
                }
                ui.label(concat!("Versión instalada ", env!("CARGO_PKG_VERSION")));
                if let Some(status) = &snap.update_status {
                    ui.weak(status);
                }
                if let Some(update) = &snap.update {
                    ui.label(format!("Versión disponible {}", update.version));
                    if let Some(size) = update.download_bytes {
                        ui.weak(format!(
                            "Tamaño de descarga {:.1} MB",
                            size as f64 / 1_000_000.0
                        ));
                    }
                    if !update.notes.is_empty() {
                        let height = (ui.ctx().content_rect().height() * 0.45).max(80.0);
                        ScrollArea::vertical().max_height(height).show(ui, |ui| {
                            ui.label(&update.notes);
                        });
                    }
                    if update.release_url.starts_with("https://github.com/") {
                        ui.hyperlink_to("Ver publicación en GitHub", &update.release_url);
                    }
                } else if snap.update_status.is_none() {
                    ui.weak("CrabMon consulta las publicaciones de GitHub en segundo plano.");
                }
                ui.add_space(5.0);
                match &snap.update_progress {
                    UpdateProgress::Unavailable if snap.update.is_some() => {
                        ui.weak("Descarga la actualización desde GitHub Releases.");
                    }
                    UpdateProgress::Idle | UpdateProgress::Failed(_) if snap.update.is_some() => {
                        let label = if let UpdateProgress::Failed(error) = &snap.update_progress {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                            "Reintentar descarga"
                        } else {
                            "Descargar actualización"
                        };
                        if style::primary(ui, true, label).clicked() {
                            self.send(Request::DownloadUpdate);
                        }
                    }
                    UpdateProgress::Downloading { received, total } => {
                        let progress = if *total == 0 {
                            egui::ProgressBar::new(0.0)
                                .animate(true)
                                .text("Verificando el manifiesto…")
                        } else {
                            let ratio = (*received as f64 / *total as f64).clamp(0.0, 1.0);
                            egui::ProgressBar::new(ratio as f32).show_percentage()
                        };
                        ui.add(progress);
                        if ui.button("Cancelar descarga").clicked() {
                            self.send(Request::CancelUpdate);
                        }
                    }
                    UpdateProgress::Ready => {
                        ui.label("Descarga verificada. CrabMon guardará la sesión antes de iniciar el instalador.");
                        if style::primary(ui, true, "Instalar y cerrar CrabMon").clicked() {
                            return Resolution::InstallUpdate;
                        }
                    }
                    _ => {}
                }
                if !matches!(
                    &snap.update_progress,
                    UpdateProgress::Downloading { .. } | UpdateProgress::Ready
                ) && ui.button("Volver a consultar").clicked()
                {
                    self.send(Request::CheckUpdates);
                }
                Resolution::Keep
            }
            Overlay::UpdateFailure(error) => {
                if title(ui, "No se pudo iniciar la actualización") {
                    return Resolution::Close;
                }
                ui.label(error);
                if self.services.is_shutdown() {
                    ui.label(
                        "La sesión se guardó. Cierra CrabMon y vuelve a abrirlo para continuar.",
                    );
                } else if ui.button("Volver a actualizaciones").clicked() {
                    return Resolution::ShowUpdates;
                }
                Resolution::Keep
            }
            Overlay::CloseError(error) => {
                if title(ui, "No se pudo guardar la partida") {
                    return Resolution::Close;
                }
                ui.label(error);
                if style::primary(ui, true, "Reintentar y salir").clicked() {
                    return Resolution::Command(Command::Quit);
                }
                Resolution::Keep
            }
        }
    }

    fn show_remap(&mut self, ui: &mut Ui, remap: Remap) {
        ui.label(RichText::new(remap.label()).strong());
        ui.label("Pulsa el nuevo atajo. Esc cancela.");
        if let Some(error) = &self.remap_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let mut chosen = None;
        if let Some(chord) = pressed_chords(ui.ctx()).into_iter().next() {
            consume(ui.ctx(), chord);
            if chord.key == Key::Escape {
                self.remap = None;
                self.remap_error = None;
                return;
            }
            chosen = Some(Some(chord));
        }
        ui.horizontal(|ui| {
            let alternative = match remap {
                Remap::Command(_) => "Quitar atajo",
                Remap::Game(_) => "Usar Shift derecho",
            };
            if ui.button(alternative).clicked() {
                chosen = Some(None);
            }
            if ui.button("Cancelar").clicked() {
                self.remap = None;
                self.remap_error = None;
            }
        });
        if let Some(chord) = chosen {
            let mut settings = self.settings.clone();
            match remap.apply(&mut settings, chord) {
                Ok(()) => {
                    self.remap = None;
                    self.remap_error = None;
                    self.apply_settings(ui.ctx(), settings);
                }
                Err(error) => self.remap_error = Some(error),
            }
        }
    }

    pub(super) fn show_notice(&self, ctx: &Context) -> Option<std::time::Duration> {
        let (message, end) = self.notices.back()?;
        egui::Area::new(egui::Id::new("app-message"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0))
            .show(ctx, |ui| {
                ui.set_max_width((ctx.content_rect().width() - 48.0).clamp(140.0, 570.0));
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(message);
                });
            });
        Some(end.saturating_duration_since(std::time::Instant::now()))
    }
}

enum Resolution {
    Keep,
    Close,
    Command(Command),
    Send(Request),
    InstallUpdate,
    ShowUpdates,
}

fn title(ui: &mut Ui, title: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(22.0).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button("Cerrar").on_hover_text("Esc").clicked()
        })
        .inner
    })
    .inner
}

fn confirm(ui: &mut Ui, label: &str, request: Request) -> Resolution {
    ui.add_space(6.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if style::primary(ui, true, label).clicked() {
            Resolution::Send(request)
        } else if ui.button("Cancelar").clicked() {
            Resolution::Close
        } else {
            Resolution::Keep
        }
    })
    .inner
}

fn show_commands(
    ui: &mut Ui,
    settings: &Settings,
    snap: &Snapshot,
    frame_count: usize,
    state: &mut PaletteState,
    palette: bool,
) -> Option<Command> {
    let mut chosen = None;
    let mut moved = false;
    let mut enter = false;
    if palette {
        let keyboard = pressed_chords(ui.ctx());
        for chord in keyboard.into_iter().filter(|chord| chord.mods.is_none()) {
            match chord.key {
                Key::ArrowDown => {
                    state.selected = state.selected.saturating_add(1);
                    moved = true;
                }
                Key::ArrowUp => {
                    state.selected = state.selected.saturating_sub(1);
                    moved = true;
                }
                Key::Enter => enter = true,
                _ => continue,
            }
            consume(ui.ctx(), chord);
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .id_salt("palette-search")
                .hint_text("Buscar un comando")
                .desired_width(f32::INFINITY),
        );
        if state.focus {
            response.request_focus();
            state.focus = false;
        }
        if response.changed() {
            state.selected = 0;
        }
    }

    let query = state.search.trim().to_lowercase();
    let exact = |spec: &&Spec| {
        if !palette {
            return spec.binding(settings).is_some();
        }
        query.is_empty()
            || spec.label.to_lowercase().contains(&query)
            || spec.description.to_lowercase().contains(&query)
            || spec.category.to_lowercase().contains(&query)
            || spec
                .binding(settings)
                .is_some_and(|chord| chord.storage().to_lowercase().contains(&query))
    };
    let mut matches: Vec<_> = SPECS.iter().filter(exact).collect();
    if palette {
        matches.sort_by_key(|spec| !spec.command.enabled(snap, frame_count));
    } else {
        matches.sort_by_key(|spec| spec.category);
    }
    if matches.is_empty() {
        ui.weak("No hay comandos que coincidan.");
        return None;
    }
    state.selected = state.selected.min(matches.len() - 1);
    if enter {
        let command = matches[state.selected].command;
        if command.enabled(snap, frame_count) {
            return Some(command);
        }
    }
    let available = (ui.ctx().content_rect().height() - 170.0).clamp(90.0, 430.0);
    ScrollArea::vertical()
        .id_salt(if palette {
            "palette-results"
        } else {
            "shortcut-table"
        })
        .max_height(available)
        .show(ui, |ui| {
            let mut category = "";
            for (index, spec) in matches.into_iter().enumerate() {
                if !palette && spec.category != category {
                    if !category.is_empty() {
                        ui.separator();
                    }
                    category = spec.category;
                    ui.label(RichText::new(category).strong());
                }
                let enabled = spec.command.enabled(snap, frame_count);
                let active = palette && state.selected == index;
                let response = ui
                    .horizontal(|ui| {
                        let response = ui
                            .add_enabled(enabled, egui::Button::selectable(active, spec.label))
                            .on_disabled_hover_text(
                                "Este comando no está disponible en la vista actual.",
                            )
                            .on_hover_text(spec.description);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = spec.binding(settings).map(Chord::label);
                            if let Some(label) = label {
                                ui.label(RichText::new(label).small().weak());
                            } else if !palette {
                                ui.weak("Sin atajo");
                            }
                        });
                        response
                    })
                    .inner;
                if response.clicked() {
                    chosen = Some(spec.command);
                }
                if moved && active {
                    response.scroll_to_me(Some(Align::Center));
                }
            }
        });
    chosen
}
