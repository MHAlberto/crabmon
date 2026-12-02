use super::commands::{Chord, Command, SPECS, Spec};
use super::preferences::{self, Remap};
use super::{Desktop, Overlay, consume, pressed_chords, style};
use crate::services::{Request, Settings, Snapshot, UpdateProgress};
use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, Frame, Key, Layout, Margin, Modal,
    RichText, ScrollArea, Stroke, Ui, ViewportCommand, vec2,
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
            let max_width = match overlay {
                Overlay::Settings => 760.0,
                Overlay::Commands { .. } => 640.0,
                _ => 560.0,
            };
            let min_width = match overlay {
                Overlay::Settings => 360.0,
                _ => 260.0,
            };
            let width = (ctx.content_rect().width() - 60.0).clamp(min_width, max_width);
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
        let palette_colors = style::colors(ui);
        match overlay {
            Overlay::Commands { palette } => {
                let ctx = ui.ctx().clone();
                let (label, subtitle) = if *palette {
                    (
                        "Paleta de comandos",
                        "Busca y ejecuta cualquier acción rápida de CrabMon.",
                    )
                } else {
                    (
                        "Atajos de teclado",
                        "Referencia de atajos activos para biblioteca, ventana y partida.",
                    )
                };
                if title(ui, label, Some(subtitle)) {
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
                if !*palette {
                    ui.add_space(6.0);
                    if ui
                        .with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.button("Abrir paleta de comandos").clicked()
                        })
                        .inner
                    {
                        return Resolution::Command(Command::Palette);
                    }
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    return Resolution::Close;
                }
                Resolution::Keep
            }
            Overlay::Settings => {
                let (heading, subtitle) = if self.preferences_tab == preferences::Tab::Game {
                    (
                        "Controles",
                        "Configura mandos USB o Bluetooth y teclas de juego.",
                    )
                } else {
                    (
                        "Configuración",
                        "Apariencia, audio, marco de estudio y actualizaciones.",
                    )
                };
                if title(ui, heading, Some(subtitle)) {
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
                if title(ui, "¿Reiniciar el juego?", None) {
                    return Resolution::Close;
                }
                ui.label(
                    RichText::new(
                        "La partida volverá al inicio. El progreso sin guardar se perderá.",
                    )
                    .color(palette_colors.quiet),
                );
                confirm(ui, "Reiniciar", Request::Reset)
            }
            Overlay::Remove { id, title: game } => {
                if title(ui, "¿Quitar de la biblioteca?", None) {
                    return Resolution::Close;
                }
                ui.label(
                    RichText::new(format!(
                        "Se quitará «{game}» del catálogo. El archivo original y sus partidas se conservarán."
                    ))
                    .color(palette_colors.quiet),
                );
                confirm(ui, "Quitar juego", Request::Remove(id.clone()))
            }
            Overlay::Slots => {
                if title(
                    ui,
                    "Ranuras de estado",
                    Some("F5 guarda en la ranura activa · F8 carga el estado guardado."),
                ) {
                    return Resolution::Close;
                }
                let mut result = Resolution::Keep;
                let tile_width = ((ui.available_width() - 16.0) / 3.0).max(56.0);
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for col in 0..3 {
                            let slot = (row * 3 + col + 1) as u8;
                            let active = snap.slot == slot;
                            let (fill, stroke, text) = if active {
                                (
                                    palette_colors.accent.gamma_multiply(0.18),
                                    Stroke::new(1.5, palette_colors.accent),
                                    RichText::new(format!("Ranura {slot}\nActiva"))
                                        .strong()
                                        .color(palette_colors.ink),
                                )
                            } else {
                                (
                                    palette_colors.surface,
                                    Stroke::new(1.0, palette_colors.line),
                                    RichText::new(format!("Ranura {slot}\nF5 / F8"))
                                        .color(palette_colors.quiet),
                                )
                            };
                            let button = egui::Button::new(text)
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(tile_width, 52.0));
                            if ui.add(button).clicked() {
                                result = Resolution::Send(Request::Slot(slot));
                            }
                        }
                    });
                    if row < 2 {
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Ranura seleccionada:")
                            .small()
                            .color(palette_colors.quiet),
                    );
                    pill_badge(
                        ui,
                        palette_colors,
                        &format!("Ranura {}", snap.slot),
                        palette_colors.accent,
                    );
                });
                result
            }
            Overlay::Updates => {
                if title(
                    ui,
                    "Actualizaciones",
                    Some("Comprueba e instala nuevas versiones publicadas en GitHub."),
                ) {
                    return Resolution::Close;
                }
                Frame::new()
                    .fill(palette_colors.surface)
                    .stroke(Stroke::new(1.0, palette_colors.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Versión instalada")
                                    .color(palette_colors.quiet),
                            );
                            pill_badge(
                                ui,
                                palette_colors,
                                concat!("v", env!("CARGO_PKG_VERSION")),
                                palette_colors.line,
                            );
                        });
                        if let Some(status) = &snap.update_status {
                            ui.label(RichText::new(status).small().color(palette_colors.quiet));
                        }
                        if let Some(update) = &snap.update {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Versión disponible")
                                        .strong()
                                        .color(palette_colors.ink),
                                );
                                pill_badge(
                                    ui,
                                    palette_colors,
                                    &update.version,
                                    palette_colors.accent,
                                );
                                if let Some(size) = update.download_bytes {
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.1} MB",
                                            size as f64 / 1_000_000.0
                                        ))
                                        .small()
                                        .color(palette_colors.quiet),
                                    );
                                }
                            });
                            if !update.notes.is_empty() {
                                ui.add_space(4.0);
                                Frame::new()
                                    .fill(palette_colors.well)
                                    .stroke(Stroke::new(1.0, palette_colors.line))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        let height =
                                            (ui.ctx().content_rect().height() * 0.36).max(80.0);
                                        ScrollArea::vertical().max_height(height).show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&update.notes)
                                                    .small()
                                                    .color(palette_colors.ink),
                                            );
                                        });
                                    });
                            }
                            if update.release_url.starts_with("https://github.com/") {
                                ui.add_space(2.0);
                                ui.hyperlink_to("Ver publicación en GitHub", &update.release_url);
                            }
                        } else if snap.update_status.is_none() {
                            ui.label(
                                RichText::new(
                                    "CrabMon consulta las publicaciones de GitHub en segundo plano.",
                                )
                                .small()
                                .color(palette_colors.quiet),
                            );
                        }
                    });

                ui.add_space(8.0);
                if let Some(info) = &snap.update {
                    match &snap.update_progress {
                        UpdateProgress::Idle | UpdateProgress::Failed(_) => {
                            let label = if let UpdateProgress::Failed(error) = &snap.update_progress
                            {
                                ui.colored_label(ui.visuals().error_fg_color, error);
                                "Reintentar descarga"
                            } else {
                                "Descargar e instalar"
                            };
                            if style::primary(ui, true, label).clicked() {
                                self.send(Request::DownloadUpdate);
                            }
                        }
                        UpdateProgress::Unavailable => {
                            if info.release_url.starts_with("https://github.com/")
                                && style::primary(ui, true, "Descargar e instalar desde GitHub")
                                    .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&info.release_url));
                            }
                        }
                        UpdateProgress::Downloading { received, total } => {
                            const MB: f64 = 1024.0 * 1024.0;
                            let progress = if *total == 0 {
                                let text = if *received == 0 {
                                    "Preparando descarga…".to_owned()
                                } else {
                                    format!("Descargando… {:.1} MB", *received as f64 / MB)
                                };
                                egui::ProgressBar::new(0.0).animate(true).text(text)
                            } else {
                                let ratio = (*received as f64 / *total as f64).clamp(0.0, 1.0);
                                egui::ProgressBar::new(ratio as f32).text(format!(
                                    "{:.1} / {:.1} MB ({:.0}%)",
                                    *received as f64 / MB,
                                    *total as f64 / MB,
                                    ratio * 100.0
                                ))
                            };
                            ui.add(progress);
                            if ui.button("Cancelar descarga").clicked() {
                                self.send(Request::CancelUpdate);
                            }
                        }
                        UpdateProgress::Ready => {
                            ui.label(
                                RichText::new(
                                    "Descarga verificada. CrabMon guardará la sesión antes de iniciar el instalador.",
                                )
                                .small()
                                .color(palette_colors.quiet),
                            );
                            if style::primary(ui, true, "Instalar ahora").clicked() {
                                return Resolution::InstallUpdate;
                            }
                        }
                    }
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
                if title(ui, "No se pudo iniciar la actualización", None) {
                    return Resolution::Close;
                }
                ui.label(error);
                if self.services.is_shutdown() {
                    ui.label(
                        RichText::new(
                            "La sesión se guardó. Cierra CrabMon y vuelve a abrirlo para continuar.",
                        )
                        .color(palette_colors.quiet),
                    );
                } else if ui.button("Volver a actualizaciones").clicked() {
                    return Resolution::ShowUpdates;
                }
                Resolution::Keep
            }
            Overlay::CloseError(error) => {
                if title(ui, "No se pudo guardar la partida", None) {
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
        let palette = style::colors(ui);
        let mut chosen = None;
        Frame::new()
            .fill(palette.surface)
            .stroke(Stroke::new(1.0, palette.line))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(remap.label()).strong().color(palette.ink));
                ui.label(
                    RichText::new("Pulsa el nuevo atajo. Esc cancela.")
                        .small()
                        .color(palette.quiet),
                );
                if let Some(error) = &self.remap_error {
                    ui.add_space(4.0);
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if let Some(chord) = pressed_chords(ui.ctx()).into_iter().next() {
                    consume(ui.ctx(), chord);
                    if chord.key == Key::Escape {
                        self.remap = None;
                        self.remap_error = None;
                        return;
                    }
                    chosen = Some(Some(chord));
                }
                ui.add_space(8.0);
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
                let palette = style::colors(ui);
                ui.set_max_width((ctx.content_rect().width() - 48.0).clamp(140.0, 570.0));
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(message).color(palette.ink));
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

fn title(ui: &mut Ui, heading: &str, subtitle: Option<&str>) -> bool {
    let palette = style::colors(ui);
    let closed = ui
        .horizontal(|ui| {
            ui.label(
                RichText::new(heading)
                    .size(19.0)
                    .strong()
                    .color(palette.ink),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::Button::new(RichText::new("Cerrar").small().color(palette.quiet))
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.line))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(0.0, 26.0)),
                )
                .on_hover_text("Esc")
                .clicked()
            })
            .inner
        })
        .inner;
    if let Some(subtitle) = subtitle {
        ui.label(RichText::new(subtitle).small().color(palette.quiet));
    }
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(6.0);
    closed
}

fn pill_badge(ui: &mut Ui, palette: style::Palette, text: &str, tint: Color32) {
    let fill = if tint == palette.line {
        palette.well
    } else {
        tint.gamma_multiply(0.18)
    };
    let stroke = if tint == palette.line {
        Stroke::new(1.0, palette.line)
    } else {
        Stroke::new(1.0, tint.gamma_multiply(0.75))
    };
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(palette.ink));
        });
}

fn confirm(ui: &mut Ui, label: &str, request: Request) -> Resolution {
    ui.add_space(10.0);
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
    let colors = style::colors(ui);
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
        Frame::new()
            .fill(colors.well)
            .stroke(Stroke::new(1.0, colors.line))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .id_salt("palette-search")
                        .frame(Frame::NONE)
                        .hint_text("Buscar un comando…")
                        .desired_width(f32::INFINITY),
                );
                if state.focus {
                    response.request_focus();
                    state.focus = false;
                }
                if response.changed() {
                    state.selected = 0;
                }
            });
        ui.label(
            RichText::new("↑↓ navegar · Enter ejecutar · Esc cerrar")
                .small()
                .color(colors.quiet),
        );
        ui.add_space(4.0);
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
        Frame::new()
            .fill(colors.surface)
            .stroke(Stroke::new(1.0, colors.line))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("No hay comandos que coincidan.")
                        .small()
                        .color(colors.quiet),
                );
            });
        return None;
    }
    state.selected = state.selected.min(matches.len() - 1);
    if enter {
        let command = matches[state.selected].command;
        if command.enabled(snap, frame_count) {
            return Some(command);
        }
    }
    let available = (ui.ctx().content_rect().height() - 196.0).clamp(110.0, 420.0);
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
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }
                    category = spec.category;
                    ui.label(RichText::new(category).small().strong().color(colors.quiet));
                }
                let enabled = spec.command.enabled(snap, frame_count);
                let active = palette && state.selected == index;
                let (row_fill, row_stroke) = if active {
                    (
                        colors.accent.gamma_multiply(0.18),
                        Stroke::new(1.0, colors.accent),
                    )
                } else {
                    (Color32::TRANSPARENT, Stroke::NONE)
                };
                let response = Frame::new()
                    .fill(row_fill)
                    .stroke(row_stroke)
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let label_text = if active {
                                RichText::new(spec.label).strong().color(colors.ink)
                            } else if enabled {
                                RichText::new(spec.label).color(colors.ink)
                            } else {
                                RichText::new(spec.label).color(colors.quiet)
                            };
                            let response = ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(label_text)
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE)
                                        .min_size(vec2(0.0, 24.0)),
                                )
                                .on_disabled_hover_text(
                                    "Este comando no está disponible en la vista actual.",
                                )
                                .on_hover_text(spec.description);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = spec.binding(settings).map(Chord::label);
                                if let Some(label) = label {
                                    Frame::new()
                                        .fill(colors.surface)
                                        .stroke(Stroke::new(1.0, colors.line))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(label).monospace().small().color(
                                                    if active { colors.ink } else { colors.quiet },
                                                ),
                                            );
                                        });
                                } else if !palette {
                                    ui.label(
                                        RichText::new("Sin atajo").small().color(colors.quiet),
                                    );
                                }
                            });
                            response
                        })
                        .inner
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
