use super::commands::{CONTROLS, Chord, Command, Control, GameKey, SPECS, spec};
use super::style::{self, Palette};
use crate::services::{
    ArcadeSkin, ControllerFamily, ControllerStatus, Settings, Snapshot, Theme, UpdateProgress,
};
use crabmon_emulation::Input;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(super) enum Remap {
    Command(Command),
    Game(&'static Control),
}

impl Remap {
    pub fn label(self) -> &'static str {
        match self {
            Self::Command(command) => spec(command).label,
            Self::Game(control) => control.label,
        }
    }

    pub fn apply(self, settings: &mut Settings, chord: Option<Chord>) -> Result<(), String> {
        match self {
            Self::Command(command) => {
                let target = spec(command);
                if target.fixed {
                    return Err("Este atajo está reservado.".to_owned());
                }
                if let Some(chord) = chord {
                    if matches!(chord.key, Key::F10 | Key::Escape) {
                        return Err(
                            "F10 recupera la interfaz y Esc cierra los diálogos.".to_owned()
                        );
                    }
                    if let Some(other) = SPECS.iter().find(|other| {
                        other.command != command && other.binding(settings) == Some(chord)
                    }) {
                        return Err(format!("Ese atajo corresponde a «{}».", other.label));
                    }
                    if chord.mods.is_none()
                        && let Some(other) = CONTROLS
                            .iter()
                            .find(|other| other.binding(settings) == GameKey::Key(chord.key))
                    {
                        return Err(format!(
                            "Esa tecla controla {} durante la partida.",
                            other.label
                        ));
                    }
                    settings
                        .command_keys
                        .insert(target.id.to_owned(), chord.storage());
                } else {
                    settings
                        .command_keys
                        .insert(target.id.to_owned(), String::new());
                }
            }
            Self::Game(control) => {
                let key = match chord {
                    None => GameKey::RightShift,
                    Some(chord) if matches!(chord.key, Key::Escape | Key::F10) => {
                        return Err("F10 y Esc están reservados para la interfaz.".to_owned());
                    }
                    Some(chord) if !chord.mods.is_none() => {
                        return Err("Pulsa una sola tecla para este control.".to_owned());
                    }
                    Some(chord) => GameKey::Key(chord.key),
                };
                if let Some(other) = CONTROLS
                    .iter()
                    .find(|other| other.id != control.id && other.binding(settings) == key)
                {
                    return Err(format!("Esa tecla ya controla {}.", other.label));
                }
                if let GameKey::Key(key) = key
                    && let Some(other) = SPECS.iter().find(|other| {
                        other
                            .binding(settings)
                            .is_some_and(|chord| chord.key == key && chord.mods.is_none())
                    })
                {
                    return Err(format!("Esa tecla corresponde a «{}».", other.label));
                }
                settings
                    .game_keys
                    .insert(control.id.to_owned(), key.storage().to_owned());
            }
        }
        Ok(())
    }
}

#[derive(Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    General,
    Game,
    Commands,
}

pub(super) struct PreferenceChange {
    pub changed: bool,
    pub remap: Option<Remap>,
    pub controller: Option<Option<usize>>,
}

pub(super) fn show(
    ui: &mut Ui,
    settings: &mut Settings,
    tab: &mut Tab,
    snapshot: &Snapshot,
) -> PreferenceChange {
    let mut change = PreferenceChange {
        changed: false,
        remap: None,
        controller: None,
    };
    let palette = style::colors(ui);

    Frame::new()
        .fill(palette.well)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(4, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                tab_pill(ui, palette, tab, Tab::General, "General");
                tab_pill(ui, palette, tab, Tab::Game, "Controles");
                tab_pill(ui, palette, tab, Tab::Commands, "Atajos");
            });
        });

    ui.add_space(6.0);
    let height = (ui.ctx().content_rect().height() - 155.0).clamp(300.0, 660.0);
    ScrollArea::vertical()
        .id_salt("settings-page")
        .min_scrolled_height(height.min(440.0))
        .max_height(height)
        .show(ui, |ui| match tab {
            Tab::General => {
                change.changed |= general(
                    ui,
                    settings,
                    snapshot.update_progress != UpdateProgress::Unavailable,
                );
            }
            Tab::Game => {
                controller_panel(ui, &snapshot.controllers, settings, &mut change);
                ui.add_space(8.0);
                section_card(
                    ui,
                    palette,
                    "Teclado de juego",
                    Some("Haz clic en una tecla para reasignarla durante la partida."),
                    |ui| {
                        for control in CONTROLS {
                            let label = control.binding(settings).label();
                            if binding_row(ui, palette, control.label, label, true) {
                                change.remap = Some(Remap::Game(control));
                            }
                        }
                        ui.add_space(4.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Restablecer teclado").clicked() {
                                settings.game_keys.clear();
                                change.changed = true;
                            }
                        });
                    },
                );
            }
            Tab::Commands => {
                section_card(
                    ui,
                    palette,
                    "Atajos de aplicación",
                    Some("Personaliza los comandos globales de ventana, biblioteca y partida."),
                    |ui| {
                        for spec in SPECS {
                            let label = spec
                                .binding(settings)
                                .map(Chord::label)
                                .unwrap_or_else(|| "Asignar…".to_owned());
                            if binding_row(ui, palette, spec.label, &label, !spec.fixed) {
                                change.remap = Some(Remap::Command(spec.command));
                            }
                        }
                        ui.add_space(4.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Restablecer atajos").clicked() {
                                settings.command_keys.clear();
                                change.changed = true;
                            }
                        });
                    },
                );
            }
        });
    change
}

fn tab_pill(ui: &mut Ui, palette: Palette, current: &mut Tab, value: Tab, label: &str) {
    let selected = *current == value;
    let fill = if selected {
        palette.accent.gamma_multiply(0.20)
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if selected {
        Stroke::new(1.0, palette.accent)
    } else {
        Stroke::NONE
    };
    let text = if selected {
        RichText::new(label).strong().color(palette.ink)
    } else {
        RichText::new(label).color(palette.quiet)
    };
    let response = ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(6))
            .min_size(vec2(0.0, 28.0)),
    );
    if response.clicked() {
        *current = value;
    }
}

fn section_card(
    ui: &mut Ui,
    palette: Palette,
    heading: &str,
    subtitle: Option<&str>,
    body: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(heading).strong().color(palette.ink));
            if let Some(subtitle) = subtitle {
                ui.label(RichText::new(subtitle).small().color(palette.quiet));
            }
            ui.add_space(4.0);
            body(ui);
        });
}

#[derive(Clone, Copy)]
struct ControllerLabels {
    family_tag: &'static str,
    a: &'static str,
    b: &'static str,
    l: &'static str,
    r: &'static str,
    turbo: &'static str,
    start: &'static str,
    select: &'static str,
}

fn controller_labels(family: ControllerFamily, swapped: bool) -> ControllerLabels {
    let mut labels = match family {
        ControllerFamily::PlayStation => ControllerLabels {
            family_tag: "PlayStation",
            a: "✕",
            b: "○",
            l: "L1",
            r: "R1",
            turbo: "R2 Turbo",
            start: "Options",
            select: "Share",
        },
        ControllerFamily::Xbox => ControllerLabels {
            family_tag: "Xbox",
            a: "A",
            b: "B",
            l: "LB",
            r: "RB",
            turbo: "RT Turbo",
            start: "Menu",
            select: "View",
        },
        ControllerFamily::Nintendo => ControllerLabels {
            family_tag: "Nintendo",
            a: "B",
            b: "A",
            l: "L",
            r: "R",
            turbo: "ZR Turbo",
            start: "+",
            select: "-",
        },
        ControllerFamily::Generic => ControllerLabels {
            family_tag: "Estándar",
            a: "A",
            b: "B",
            l: "L",
            r: "R",
            turbo: "R2 Turbo",
            start: "Start",
            select: "Select",
        },
    };
    if swapped {
        std::mem::swap(&mut labels.a, &mut labels.b);
    }
    labels
}

fn controller_panel(
    ui: &mut Ui,
    status: &ControllerStatus,
    settings: &mut Settings,
    change: &mut PreferenceChange,
) {
    let palette = style::colors(ui);
    section_card(
        ui,
        palette,
        "Mandos",
        Some(
            "Enciende tu mando por Bluetooth en Windows y CrabMon lo detectará automáticamente; soporta hasta 4 mandos y R2/RT acelera 2×.",
        ),
        |ui| {
            let active_device = status
                .devices
                .iter()
                .find(|device| Some(device.id) == status.active);

            if let Some(message) = &status.unavailable {
                ui.label(RichText::new(message).small().color(palette.quiet));
            } else {
                if status.devices.is_empty() {
                    Frame::new()
                        .fill(palette.well)
                        .stroke(Stroke::new(1.0, palette.line))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(
                                    "Sin mandos detectados. Compatible con PS5 DualSense, PS4 DualShock 4, Xbox One y Nintendo Switch Pro por USB o Bluetooth.",
                                )
                                .small()
                                .color(palette.quiet),
                            );
                        });
                } else {
                    let selected = status
                        .devices
                        .iter()
                        .find(|device| Some(device.id) == status.preferred);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Dispositivo").color(palette.quiet));
                        egui::ComboBox::from_id_salt("active-controller")
                            .selected_text(
                                selected.map_or("Automático", |device| device.name.as_str()),
                            )
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(selected.is_none(), "Automático").clicked() {
                                    change.controller = Some(None);
                                }
                                for device in &status.devices {
                                    if ui
                                        .add_enabled(
                                            device.mapped,
                                            egui::Button::selectable(
                                                status.preferred == Some(device.id),
                                                &device.name,
                                            ),
                                        )
                                        .on_disabled_hover_text(
                                            "Windows detectó el mando. GilRs todavía no tiene un mapa para este dispositivo.",
                                        )
                                        .clicked()
                                    {
                                        change.controller = Some(Some(device.id));
                                    }
                                }
                            });

                        if let Some(device) = active_device {
                            let labels =
                                controller_labels(device.family, settings.swap_controller_ab);
                            status_badge(ui, palette, labels.family_tag, palette.accent);
                        }
                    });

                    if let Some(device) = active_device {
                        ui.label(
                            RichText::new(format!("Mando activo: {}", device.name))
                                .small()
                                .color(palette.quiet),
                        );
                    } else {
                        ui.label(
                            RichText::new("Hay mandos detectados sin una asignación reconocida.")
                                .small()
                                .color(palette.quiet),
                        );
                    }
                }

                ui.add_space(4.0);
                let family = active_device
                    .map(|device| device.family)
                    .unwrap_or(ControllerFamily::Generic);
                let labels = controller_labels(family, settings.swap_controller_ab);
                draw_controller_visualizer(
                    ui,
                    palette,
                    status.input,
                    status.turbo,
                    labels,
                    active_device.is_some(),
                );
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "PlayStation: Cruceta / Stick · ✕ = A · ○/□ = B · △/Options = Start · Create = Select · L1/R1 · R2 = Turbo 2×",
                )
                .small()
                .color(palette.quiet),
            );
            ui.add_space(4.0);
            change.changed |= ui
                .checkbox(
                    &mut settings.swap_controller_ab,
                    "Intercambiar A y B del mando",
                )
                .changed();
            change.changed |= ui
                .add_enabled(
                    !settings.pause_unfocused,
                    egui::Checkbox::new(
                        &mut settings.background_controller,
                        "Usar el mando en segundo plano",
                    ),
                )
                .on_hover_text(
                    "Usa Windows para cambiar de ventana. El teclado se libera al perder el foco.",
                )
                .changed();
        },
    );
}

fn status_badge(ui: &mut Ui, palette: Palette, text: &str, tint: Color32) {
    Frame::new()
        .fill(tint.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, tint.gamma_multiply(0.65)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(palette.ink));
        });
}

fn draw_controller_visualizer(
    ui: &mut Ui,
    palette: Palette,
    input: Input,
    turbo: bool,
    labels: ControllerLabels,
    connected: bool,
) {
    let width = ui.available_width().max(1.0);
    let pad_w = (width - 16.0).clamp(120.0, 340.0).min(width);
    let scale = (pad_w / 300.0).clamp(0.55, 1.0);
    let pad_h = (104.0 * scale).clamp(76.0, 104.0);
    let bumper_h = (20.0 * scale).clamp(16.0, 20.0);
    let height = pad_h + bumper_h + 36.0;
    let (canvas, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(canvas);

    painter.rect(
        canvas,
        CornerRadius::same(8),
        palette.well,
        Stroke::new(1.0, palette.line),
        StrokeKind::Inside,
    );

    let body = Rect::from_center_size(
        pos2(canvas.center().x, canvas.center().y + bumper_h * 0.6),
        vec2(pad_w, pad_h),
    );

    // Shoulder bumpers (L / R) and R2/RT Turbo 2x badge above the body.
    let bumper_margin = (pad_w * 0.05).clamp(6.0, 18.0);
    let bumper_w = (pad_w * 0.20).clamp(30.0, 68.0);
    let shoulder_y = body.top() - bumper_h - 6.0;
    let pill_font = (10.5 * scale).clamp(8.5, 10.5);
    let l_rect = Rect::from_min_size(
        pos2(body.left() + bumper_margin, shoulder_y),
        vec2(bumper_w, bumper_h),
    );
    let r_rect = Rect::from_min_size(
        pos2(body.right() - bumper_margin - bumper_w, shoulder_y),
        vec2(bumper_w, bumper_h),
    );

    draw_pill_button(
        &painter,
        palette,
        l_rect,
        labels.l,
        input.l,
        palette.accent,
        pill_font,
    );
    draw_pill_button(
        &painter,
        palette,
        r_rect,
        labels.r,
        input.r,
        palette.accent,
        pill_font,
    );

    // Turbo 2x trigger indicator centered between shoulders.
    let turbo_label = if turbo {
        format!("{} · 2×", labels.turbo)
    } else {
        format!("{} 2×", labels.turbo)
    };
    let turbo_space = (pad_w - 2.0 * (bumper_margin + bumper_w) - 8.0).max(48.0);
    let turbo_w = turbo_space.min(118.0);
    let turbo_rect = Rect::from_center_size(
        pos2(body.center().x, shoulder_y + bumper_h * 0.5),
        vec2(turbo_w, bumper_h),
    );
    draw_pill_button(
        &painter,
        palette,
        turbo_rect,
        &turbo_label,
        turbo,
        palette.crab,
        pill_font,
    );

    // Gamepad silhouette body.
    let body_stroke = if connected {
        Stroke::new(1.0, palette.line)
    } else {
        Stroke::new(1.0, palette.line.gamma_multiply(0.75))
    };
    let body_radius = (24.0 * scale).round() as u8;
    painter.rect(
        body,
        CornerRadius::same(body_radius),
        palette.panel,
        body_stroke,
        StrokeKind::Inside,
    );

    // Left cluster: D-Pad cross.
    let dpad_center = pos2(body.left() + pad_w * 0.19, body.center().y);
    let arm = (21.0 * scale).clamp(12.0, 21.0);
    let thick = (20.0 * scale).clamp(12.0, 20.0);
    let overlap = 2.0 * scale;
    let hub = Rect::from_center_size(dpad_center, vec2(thick, thick));
    painter.rect_filled(hub, CornerRadius::same(3), palette.surface);

    let offset = (thick + arm) * 0.5 - overlap;
    let up_rect = Rect::from_center_size(
        pos2(dpad_center.x, dpad_center.y - offset),
        vec2(thick, arm),
    );
    let down_rect = Rect::from_center_size(
        pos2(dpad_center.x, dpad_center.y + offset),
        vec2(thick, arm),
    );
    let left_rect = Rect::from_center_size(
        pos2(dpad_center.x - offset, dpad_center.y),
        vec2(arm, thick),
    );
    let right_rect = Rect::from_center_size(
        pos2(dpad_center.x + offset, dpad_center.y),
        vec2(arm, thick),
    );

    let dpad_font = (9.5 * scale).clamp(7.5, 9.5);
    draw_dpad_arm(&painter, palette, up_rect, "▲", input.up, dpad_font);
    draw_dpad_arm(&painter, palette, down_rect, "▼", input.down, dpad_font);
    draw_dpad_arm(&painter, palette, left_rect, "◀", input.left, dpad_font);
    draw_dpad_arm(&painter, palette, right_rect, "▶", input.right, dpad_font);

    // Center cluster: Select & Start pills.
    let meta_w = (pad_w * 0.16).clamp(26.0, 54.0);
    let meta_h = (18.0 * scale).clamp(14.0, 18.0);
    let meta_gap = (pad_w * 0.025).clamp(4.0, 8.0);
    let meta_y = body.center().y + 16.0 * scale;
    let select_rect = Rect::from_center_size(
        pos2(body.center().x - (meta_w + meta_gap) * 0.5, meta_y),
        vec2(meta_w, meta_h),
    );
    let start_rect = Rect::from_center_size(
        pos2(body.center().x + (meta_w + meta_gap) * 0.5, meta_y),
        vec2(meta_w, meta_h),
    );
    draw_pill_button(
        &painter,
        palette,
        select_rect,
        labels.select,
        input.select,
        palette.accent,
        pill_font,
    );
    draw_pill_button(
        &painter,
        palette,
        start_rect,
        labels.start,
        input.start,
        palette.accent,
        pill_font,
    );

    // Subtle status label above Select/Start.
    let status_text = if !connected {
        "En espera"
    } else if turbo {
        "Turbo 2× activo"
    } else {
        labels.family_tag
    };
    let status_color = if turbo { palette.crab } else { palette.quiet };
    painter.text(
        pos2(body.center().x, body.center().y - 16.0 * scale),
        Align2::CENTER_CENTER,
        status_text,
        FontId::proportional((11.0 * scale).clamp(9.0, 11.0)),
        status_color,
    );

    // Right cluster: Face buttons B and A.
    let face_center = pos2(body.right() - pad_w * 0.19, body.center().y);
    let radius = (16.0 * scale).clamp(10.0, 16.0);
    let face_dx = (19.0 * scale).clamp(11.5, 19.0);
    let face_dy = (8.0 * scale).clamp(5.0, 8.0);
    let b_pos = pos2(face_center.x - face_dx, face_center.y + face_dy);
    let a_pos = pos2(face_center.x + face_dx, face_center.y - face_dy);

    draw_face_button(
        &painter, palette, b_pos, radius, labels.b, "B", input.b, scale,
    );
    draw_face_button(
        &painter, palette, a_pos, radius, labels.a, "A", input.a, scale,
    );
}

fn draw_pill_button(
    painter: &egui::Painter,
    palette: Palette,
    rect: Rect,
    label: &str,
    pressed: bool,
    active_tint: Color32,
    font_size: f32,
) {
    let (fill, stroke, text_color) = if pressed {
        (
            active_tint,
            Stroke::new(1.0, active_tint),
            palette.on_accent,
        )
    } else {
        (
            palette.surface,
            Stroke::new(1.0, palette.line),
            palette.quiet,
        )
    };
    painter.rect(
        rect,
        CornerRadius::same(6),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        text_color,
    );
}

fn draw_dpad_arm(
    painter: &egui::Painter,
    palette: Palette,
    rect: Rect,
    glyph: &str,
    pressed: bool,
    font_size: f32,
) {
    let (fill, stroke, text_color) = if pressed {
        (
            palette.accent,
            Stroke::new(1.0, palette.accent),
            palette.on_accent,
        )
    } else {
        (
            palette.surface,
            Stroke::new(1.0, palette.line),
            palette.quiet,
        )
    };
    painter.rect(
        rect,
        CornerRadius::same(4),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(font_size),
        text_color,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_face_button(
    painter: &egui::Painter,
    palette: Palette,
    center: Pos2,
    radius: f32,
    label: &str,
    gba_hint: &str,
    pressed: bool,
    scale: f32,
) {
    let (fill, stroke, text_color) = if pressed {
        (
            palette.accent,
            Stroke::new(1.5, palette.accent),
            palette.on_accent,
        )
    } else {
        (palette.surface, Stroke::new(1.0, palette.line), palette.ink)
    };
    painter.circle(center, radius, fill, stroke);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional((13.0 * scale).clamp(9.5, 13.0)),
        text_color,
    );
    if label != gba_hint {
        painter.text(
            center + Vec2::new(0.0, radius + (9.0 * scale).clamp(6.0, 9.0)),
            Align2::CENTER_CENTER,
            gba_hint,
            FontId::proportional((9.5 * scale).clamp(7.5, 9.5)),
            palette.quiet,
        );
    }
}

fn studio_skin_label(skin: ArcadeSkin) -> &'static str {
    match skin {
        ArcadeSkin::Classic => "Estudio oscuro",
        ArcadeSkin::Ivory => "Papel claro",
        ArcadeSkin::Graphite => "Noche OLED",
    }
}

fn general(ui: &mut Ui, settings: &mut Settings, installer_available: bool) -> bool {
    let mut changed = false;
    let palette = style::colors(ui);

    section_card(ui, palette, "Apariencia", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tema").color(palette.quiet));
            changed |= ui
                .selectable_value(&mut settings.theme, Theme::System, "Sistema")
                .changed();
            changed |= ui
                .selectable_value(&mut settings.theme, Theme::Light, "Claro")
                .changed();
            changed |= ui
                .selectable_value(&mut settings.theme, Theme::Dark, "Oscuro")
                .changed();
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Escala de interfaz").color(palette.quiet));
            changed |= ui
                .add(
                    Slider::new(&mut settings.zoom, 0.8..=2.0)
                        .step_by(0.05)
                        .suffix("×"),
                )
                .changed();
        });
    });

    ui.add_space(8.0);
    section_card(ui, palette, "Reproductor", None, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Volumen").color(palette.quiet));
            changed |= ui
                .add(Slider::new(&mut settings.volume, 0.0..=1.0).show_value(false))
                .changed();
            ui.label(
                RichText::new(format!("{:.0} %", settings.volume * 100.0))
                    .small()
                    .color(palette.quiet),
            );
            if ui.button("Silenciar").clicked() {
                settings.volume = 0.0;
                changed = true;
            }
        });
        let mut play_in_background = !settings.pause_unfocused;
        if ui
            .checkbox(
                &mut play_in_background,
                "Mantener juego y audio en segundo plano",
            )
            .changed()
        {
            settings.pause_unfocused = !play_in_background;
            changed = true;
        }
        changed |= ui
            .checkbox(&mut settings.integer_scale, "Escalado entero de píxeles")
            .changed();
        changed |= ui
            .checkbox(&mut settings.bilinear, "Filtro bilineal")
            .changed();
        changed |= ui.checkbox(&mut settings.show_fps, "Mostrar FPS").changed();
        changed |= ui
            .checkbox(
                &mut settings.always_on_top,
                "Mantener ventana siempre encima",
            )
            .changed();
    });

    ui.add_space(8.0);
    section_card(
        ui,
        palette,
        "Marco de estudio",
        Some("Bisel minimalista y controles en pantalla para el reproductor."),
        |ui| {
            changed |= ui
                .checkbox(&mut settings.arcade_mode, "Mostrar marco de estudio")
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.show_arcade_controls,
                    "Mostrar controles en pantalla",
                )
                .changed();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Estilo").color(palette.quiet));
                for skin in ArcadeSkin::ALL {
                    changed |= ui
                        .selectable_value(&mut settings.arcade_skin, skin, studio_skin_label(skin))
                        .changed();
                }
            });
            if settings.arcade_skin == ArcadeSkin::Classic {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Acento del marco").color(palette.quiet));
                    changed |= ui
                        .color_edit_button_srgb(&mut settings.arcade_color)
                        .changed();
                });
            }
        },
    );

    ui.add_space(8.0);
    section_card(ui, palette, "Actualizaciones", None, |ui| {
        if ui
            .checkbox(
                &mut settings.automatic_update_check,
                "Consultar automáticamente en GitHub",
            )
            .changed()
        {
            settings.automatic_update_download &= settings.automatic_update_check;
            changed = true;
        }
        if installer_available {
            changed |= ui
                .add_enabled(
                    settings.automatic_update_check,
                    egui::Checkbox::new(
                        &mut settings.automatic_update_download,
                        "Descargar e instalar al cerrar CrabMon",
                    ),
                )
                .changed();
        }
    });

    changed
}

fn binding_row(ui: &mut Ui, palette: Palette, label: &str, chord: &str, enabled: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(if enabled { palette.ink } else { palette.quiet }));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = egui::Button::new(RichText::new(chord).monospace().small())
                .fill(palette.panel)
                .stroke(Stroke::new(1.0, palette.line))
                .corner_radius(CornerRadius::same(5))
                .min_size(vec2(64.0, 24.0));
            clicked = ui.add_enabled(enabled, button).clicked();
        });
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflicts_with_default_game_key_are_rejected() {
        let mut settings = Settings::default();
        let bind = Chord::parse("Z").unwrap();
        assert!(
            Remap::Command(Command::Open)
                .apply(&mut settings, Some(bind))
                .is_err()
        );
        assert!(!settings.command_keys.contains_key("open"));
    }

    #[test]
    fn application_chord_can_share_the_game_key_with_a_modifier() {
        let mut settings = Settings::default();
        let bind = Chord::parse("Ctrl+Z").unwrap();
        Remap::Command(Command::Open)
            .apply(&mut settings, Some(bind))
            .unwrap();
        assert_eq!(spec(Command::Open).binding(&settings), Some(bind));
    }
}
