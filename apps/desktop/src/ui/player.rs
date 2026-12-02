use super::commands::Command;
use super::{Action, arcade::Cabinet, style};
use crate::services::{Request, Settings, Snapshot};
use crabmon_emulation::{Input, VideoFrame};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, Frame, Layout, Rect, RichText, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use std::sync::Arc;

struct Screen {
    texture: TextureHandle,
    image: Arc<ColorImage>,
}

#[derive(Default)]
pub(super) struct Player {
    screens: Vec<Screen>,
    show_first: usize,
    filter_linear: bool,
    pub zen: bool,
    pub fullscreen: bool,
}

impl Player {
    pub fn immersive(&self) -> bool {
        self.zen || self.fullscreen
    }

    pub fn clear(&mut self) {
        self.screens.clear();
        self.show_first = 0;
    }

    pub fn screen_count(&self) -> usize {
        self.screens.len()
    }

    pub fn next_screen(&mut self) {
        if !self.screens.is_empty() {
            self.show_first = (self.show_first + 1) % self.screens.len();
        }
    }

    pub fn submit(&mut self, ctx: &egui::Context, frames: &[VideoFrame], linear: bool) {
        self.filter_linear = linear;
        let options = texture_options(linear);
        self.screens.truncate(frames.len());
        for (index, frame) in frames.iter().enumerate() {
            if frame.width == 0
                || frame.height == 0
                || frame
                    .width
                    .checked_mul(frame.height)
                    .and_then(|area| area.checked_mul(4))
                    != Some(frame.rgba.len())
            {
                self.clear();
                return;
            }
            let image = Arc::new(ColorImage::from_rgba_unmultiplied(
                [frame.width, frame.height],
                &frame.rgba,
            ));
            if let Some(screen) = self.screens.get_mut(index) {
                screen.texture.set(Arc::clone(&image), options);
                screen.image = image;
            } else {
                let texture = ctx.load_texture(
                    format!("Emulation screen {index}"),
                    Arc::clone(&image),
                    options,
                );
                self.screens.push(Screen { texture, image });
            }
        }
        if self.show_first >= self.screens.len() {
            self.show_first = 0;
        }
    }

    pub fn update_filter(&mut self, linear: bool) {
        if self.filter_linear != linear {
            self.filter_linear = linear;
            for screen in &mut self.screens {
                screen
                    .texture
                    .set(Arc::clone(&screen.image), texture_options(linear));
            }
        }
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        snap: &Snapshot,
        settings: &Settings,
    ) -> (Option<Action>, Input) {
        let mut action = None;
        let immersive = self.immersive();
        let arcade = settings.arcade_mode && !immersive;
        let palette = style::colors(ui);
        let mut controls = Input::default();
        if !immersive {
            egui::Panel::top("player-toolbar")
                .exact_size(style::TITLEBAR_HEIGHT)
                .resizable(false)
                .frame(Frame::new().fill(palette.panel).inner_margin(egui::Margin {
                    left: 12,
                    right: 0,
                    top: 0,
                    bottom: 0,
                }))
                .show(ui, |ui| {
                    let full_rect = ui.max_rect();
                    ui.painter().hline(
                        full_rect.x_range(),
                        full_rect.bottom(),
                        Stroke::new(1.0, palette.line),
                    );
                    let drag_rect = Rect::from_min_max(
                        full_rect.min,
                        pos2(
                            (full_rect.max.x - style::CAPTION_BUTTONS_WIDTH).max(full_rect.min.x),
                            full_rect.max.y,
                        ),
                    );
                    style::titlebar_drag_area(ui, drag_rect);

                    ui.spacing_mut().button_padding = vec2(9.0, 4.0);
                    ui.spacing_mut().interact_size.y = 26.0;
                    ui.horizontal(|ui| {
                        ui.set_height(style::TITLEBAR_HEIGHT);
                        if ui.button("Biblioteca").on_hover_text("Ctrl+L").clicked() {
                            action = Some(Action::Command(Command::Library));
                        }
                        if let Some(game) = &snap.playing {
                            let width = (ui.available_width() * 0.18).clamp(72.0, 140.0);
                            let name = game.path.file_name().unwrap_or_default().to_string_lossy();
                            let tag_color = style::console_color(palette, game.console);
                            ui.add_sized(
                                [width, 26.0],
                                egui::Label::new(RichText::new(&game.title).strong()).truncate(),
                            )
                            .on_hover_text(format!("{}\n{} · {name}", game.title, game.console));
                            ui.label(
                                RichText::new(style::console_tag(game.console))
                                    .monospace()
                                    .strong()
                                    .size(12.0)
                                    .color(tag_color),
                            );
                        }
                        if settings.show_fps {
                            let label = if snap.paused || snap.fps <= 0.0 {
                                "— FPS".to_owned()
                            } else {
                                format!("{:.0} FPS", snap.fps)
                            };
                            ui.label(RichText::new(label).monospace().weak())
                                .on_hover_text("Fotogramas emulados por segundo");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            style::window_caption_buttons(ui);
                            style::titlebar_separator(ui);
                            if ui
                                .add_enabled(
                                    Command::Fullscreen.enabled(snap, 0),
                                    egui::Button::new("Pantalla completa"),
                                )
                                .clicked()
                            {
                                action = Some(Action::Command(Command::Fullscreen));
                            }
                            let studio_button = if arcade {
                                egui::Button::new(
                                    RichText::new("Estudio").strong().color(palette.ink),
                                )
                                .fill(palette.accent.gamma_multiply(0.20))
                                .stroke(Stroke::new(1.0, palette.accent))
                            } else {
                                egui::Button::new("Estudio")
                            };
                            if ui
                                .add_enabled(Command::View.enabled(snap, 0), studio_button)
                                .on_hover_text("F2")
                                .clicked()
                            {
                                action = Some(Action::Command(Command::View));
                            }
                            if ui
                                .add_enabled(
                                    Command::Shortcuts.enabled(snap, 0),
                                    egui::Button::new("Atajos"),
                                )
                                .clicked()
                            {
                                action = Some(Action::Command(Command::Shortcuts));
                            }
                            if ui
                                .add_enabled_ui(Command::Controls.enabled(snap, 0), |ui| {
                                    style::controller_button(ui, &snap.controllers)
                                })
                                .inner
                                .clicked()
                            {
                                action = Some(Action::Command(Command::Controls));
                            }
                            if ui
                                .add_enabled(
                                    Command::Pause.enabled(snap, 0),
                                    egui::Button::new(if snap.paused {
                                        "Reanudar"
                                    } else {
                                        "Pausa"
                                    }),
                                )
                                .clicked()
                            {
                                action = Some(Action::Command(Command::Pause));
                            }
                            egui::ComboBox::from_id_salt("player-speed")
                                .selected_text(format!("Velocidad {}", speed_label(snap.speed)))
                                .show_ui(ui, |ui| {
                                    for speed in [1, 2, 4, 8, 0] {
                                        if ui
                                            .selectable_label(
                                                snap.speed == speed,
                                                speed_label(speed),
                                            )
                                            .clicked()
                                        {
                                            action = Some(Action::Request(Request::Speed(speed)));
                                        }
                                    }
                                    ui.separator();
                                    let mut show_fps = settings.show_fps;
                                    if ui.checkbox(&mut show_fps, "Mostrar FPS").changed() {
                                        action = Some(Action::ShowFps(show_fps));
                                    }
                                });
                        });
                    });
                });
        }

        let cabinet = Cabinet::new(settings);
        if arcade && settings.show_arcade_controls {
            egui::Panel::bottom("arcade-control-pad")
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.0, palette.line))
                        .inner_margin(egui::Margin::symmetric(16, 8)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        directional_pad(ui, &mut controls);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            controls.r = held(ui, "R", 34.0);
                            controls.a = arcade_button(ui, "A", &cabinet);
                            controls.b = arcade_button(ui, "B", &cabinet);
                            controls.l = held(ui, "L", 34.0);
                            controls.start = held(ui, "Start", 42.0);
                            controls.select = held(ui, "Select", 46.0);
                        });
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(if immersive {
                Color32::BLACK
            } else if arcade {
                cabinet.body
            } else {
                palette.well
            }))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let display = if arcade {
                    cabinet.mount(ui, rect)
                } else if immersive {
                    rect
                } else {
                    rect.shrink(8.0)
                };
                self.paint(ui, display, settings.integer_scale);
                if self.zen && !self.fullscreen {
                    resize_edges(ui, rect);
                }
            });
        (action, controls)
    }

    fn paint(&self, ui: &Ui, display: Rect, integer: bool) {
        if self.screens.is_empty() {
            if !self.immersive() {
                ui.painter().text(
                    display.center(),
                    Align2::CENTER_CENTER,
                    "Abriendo juego…",
                    egui::FontId::proportional(15.0),
                    style::colors(ui).quiet,
                );
            }
            return;
        }
        if display.width() <= 0.0 || display.height() <= 0.0 {
            return;
        }

        let gap = if self.screens.len() > 1 { 5.0 } else { 0.0 };
        let texture_width = self
            .screens
            .iter()
            .map(|screen| screen.texture.size()[0])
            .max()
            .unwrap_or(1);
        let texture_height: usize = self
            .screens
            .iter()
            .map(|screen| screen.texture.size()[1])
            .sum();
        let ppp = ui.ctx().pixels_per_point();
        let gaps = gap * self.screens.len().saturating_sub(1) as f32;
        let limit = (display.width() * ppp / texture_width as f32)
            .min((display.height() - gaps) * ppp / texture_height as f32);
        let ratio = if integer && limit >= 1.0 {
            limit.floor()
        } else {
            limit
        } / ppp;
        if ratio <= 0.0 {
            return;
        }
        let occupied = texture_height as f32 * ratio + gaps;
        let mut top = display.center().y - occupied / 2.0;
        for offset in 0..self.screens.len() {
            let screen = &self.screens[(self.show_first + offset) % self.screens.len()];
            let size = screen.texture.size_vec2() * ratio;
            let position = pos2(
                pixel_align(display.center().x - size.x / 2.0, ppp),
                pixel_align(top, ppp),
            );
            let dest = Rect::from_min_size(position, size);
            ui.painter_at(display).image(
                screen.texture.id(),
                dest,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            top += size.y + gap;
        }
    }
}

fn texture_options(linear: bool) -> TextureOptions {
    if linear {
        TextureOptions::LINEAR
    } else {
        TextureOptions::NEAREST
    }
}

fn pixel_align(coordinate: f32, ppp: f32) -> f32 {
    (coordinate * ppp).round() / ppp
}

fn speed_label(speed: u8) -> &'static str {
    match speed {
        0 => "Sin límite",
        2 => "2×",
        4 => "4×",
        8 => "8×",
        _ => "1×",
    }
}

fn directional_pad(ui: &mut Ui, input: &mut Input) {
    egui::Grid::new("arcade-direction-pad").show(ui, |ui| {
        ui.label("");
        input.up = held(ui, "▲", 24.0);
        ui.end_row();
        input.left = held(ui, "◀", 24.0);
        input.down = held(ui, "▼", 24.0);
        input.right = held(ui, "▶", 24.0);
        ui.end_row();
    });
}

fn held(ui: &mut Ui, label: &str, width: f32) -> bool {
    ui.add(egui::Button::new(label).min_size(vec2(width, 22.0)))
        .is_pointer_button_down_on()
}

fn arcade_button(ui: &mut Ui, label: &str, cabinet: &Cabinet) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(cabinet.on_accent))
            .fill(cabinet.accent)
            .stroke(Stroke::new(1.0, cabinet.border))
            .corner_radius(18)
            .min_size(vec2(36.0, 36.0)),
    )
    .is_pointer_button_down_on()
}

fn resize_edges(ui: &Ui, rect: Rect) {
    use egui::ResizeDirection::{
        East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West,
    };
    let edge = 5.0;
    let corner = Vec2::splat(11.0);
    let zones = [
        (NorthWest, Rect::from_min_size(rect.min, corner)),
        (
            NorthEast,
            Rect::from_min_size(rect.right_top() - vec2(corner.x, 0.0), corner),
        ),
        (
            SouthWest,
            Rect::from_min_size(rect.left_bottom() - vec2(0.0, corner.y), corner),
        ),
        (SouthEast, Rect::from_min_size(rect.max - corner, corner)),
        (
            North,
            Rect::from_min_max(
                rect.min + vec2(corner.x, 0.0),
                rect.right_top() + vec2(-corner.x, edge),
            ),
        ),
        (
            South,
            Rect::from_min_max(
                rect.left_bottom() + vec2(corner.x, -edge),
                rect.max - vec2(corner.x, 0.0),
            ),
        ),
        (
            West,
            Rect::from_min_max(
                rect.min + vec2(0.0, corner.y),
                rect.left_bottom() + vec2(edge, -corner.y),
            ),
        ),
        (
            East,
            Rect::from_min_max(
                rect.right_top() + vec2(-edge, corner.y),
                rect.max - vec2(0.0, corner.y),
            ),
        ),
    ];
    for (direction, zone) in zones {
        if ui
            .interact(
                zone,
                ui.id().with(format!("zen-resize-{direction:?}")),
                Sense::drag(),
            )
            .drag_started()
        {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}
