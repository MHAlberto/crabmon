use super::commands::{CONTROLS, Chord, Command, Control, GameKey, SPECS, spec};
use crate::services::{ArcadeSkin, ControllerStatus, Settings, Snapshot, Theme, UpdateProgress};
use eframe::egui::{self, Align, Key, Layout, RichText, ScrollArea, Slider, Ui};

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
    ui.horizontal(|ui| {
        ui.selectable_value(tab, Tab::General, "General");
        ui.selectable_value(tab, Tab::Game, "Controles");
        ui.selectable_value(tab, Tab::Commands, "Atajos");
    });
    ui.separator();
    let height = (ui.ctx().content_rect().height() - 176.0).max(96.0);
    ScrollArea::vertical()
        .id_salt("settings-page")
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
                ui.separator();
                ui.label(RichText::new("Teclado de juego").strong());
                for control in CONTROLS {
                    let label = control.binding(settings).label();
                    if binding_row(ui, control.label, label, true) {
                        change.remap = Some(Remap::Game(control));
                    }
                }
                if ui.button("Restablecer teclado").clicked() {
                    settings.game_keys.clear();
                    change.changed = true;
                }
            }
            Tab::Commands => {
                for spec in SPECS {
                    let label = spec
                        .binding(settings)
                        .map(Chord::label)
                        .unwrap_or_else(|| "Asignar…".to_owned());
                    if binding_row(ui, spec.label, &label, !spec.fixed) {
                        change.remap = Some(Remap::Command(spec.command));
                    }
                }
                if ui.button("Restablecer atajos").clicked() {
                    settings.command_keys.clear();
                    change.changed = true;
                }
            }
        });
    change
}

fn controller_panel(
    ui: &mut Ui,
    status: &ControllerStatus,
    settings: &mut Settings,
    change: &mut PreferenceChange,
) {
    ui.label(RichText::new("Mandos").strong());
    if let Some(message) = &status.unavailable {
        ui.weak(message);
    } else if status.devices.is_empty() {
        ui.label("Conecta un mando por USB o emparéjalo por Bluetooth en Windows.");
    } else {
        let selected = status
            .devices
            .iter()
            .find(|device| Some(device.id) == status.preferred);
        egui::ComboBox::from_id_salt("active-controller")
            .selected_text(selected.map_or("Automático", |device| device.name.as_str()))
            .show_ui(ui, |ui| {
                if ui.selectable_label(selected.is_none(), "Automático").clicked() {
                    change.controller = Some(None);
                }
                for device in &status.devices {
                    if ui.add_enabled(
                        device.mapped,
                        egui::Button::selectable(status.preferred == Some(device.id), &device.name),
                    ).on_disabled_hover_text("Windows detectó el mando. GilRs todavía no tiene un mapa para este dispositivo.").clicked() {
                        change.controller = Some(Some(device.id));
                    }
                }
            });
        if let Some(device) = status
            .devices
            .iter()
            .find(|device| Some(device.id) == status.active)
        {
            ui.weak(format!("Mando activo: {}", device.name));
            let input = status.input;
            ui.horizontal_wrapped(|ui| {
                for (label, pressed) in [
                    ("Arriba", input.up),
                    ("Abajo", input.down),
                    ("Izq.", input.left),
                    ("Der.", input.right),
                    ("A", input.a),
                    ("B", input.b),
                    ("L", input.l),
                    ("R", input.r),
                    ("Start", input.start),
                    ("Select", input.select),
                ] {
                    let text = RichText::new(label).monospace();
                    if pressed {
                        ui.colored_label(super::style::colors(ui).accent, text.strong());
                    } else {
                        ui.label(text.weak());
                    }
                }
            });
        } else {
            ui.weak("Hay mandos detectados sin una asignación reconocida.");
        }
    }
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
}

fn general(ui: &mut Ui, settings: &mut Settings, installer_available: bool) -> bool {
    let mut changed = false;
    ui.label(RichText::new("Apariencia").strong());
    ui.horizontal(|ui| {
        ui.label("Tema");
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
        ui.label("Escala de interfaz");
        changed |= ui
            .add(
                Slider::new(&mut settings.zoom, 0.8..=2.0)
                    .step_by(0.05)
                    .suffix("×"),
            )
            .changed();
    });
    ui.separator();
    ui.label(RichText::new("Reproductor").strong());
    ui.horizontal(|ui| {
        ui.label("Volumen");
        changed |= ui
            .add(Slider::new(&mut settings.volume, 0.0..=1.0).show_value(false))
            .changed();
        ui.weak(format!("{:.0} %", settings.volume * 100.0));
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
    ui.separator();
    ui.label(RichText::new("Modo arcade").strong());
    changed |= ui
        .checkbox(&mut settings.arcade_mode, "Usar marco arcade")
        .changed();
    changed |= ui
        .checkbox(
            &mut settings.show_arcade_controls,
            "Mostrar controles arcade",
        )
        .changed();
    ui.horizontal_wrapped(|ui| {
        ui.label("Skin");
        for skin in ArcadeSkin::ALL {
            changed |= ui
                .selectable_value(&mut settings.arcade_skin, skin, skin.label())
                .changed();
        }
    });
    if settings.arcade_skin == ArcadeSkin::Classic {
        ui.horizontal(|ui| {
            ui.label("Color del marco clásico");
            changed |= ui
                .color_edit_button_srgb(&mut settings.arcade_color)
                .changed();
        });
    }
    ui.separator();
    ui.label(RichText::new("Actualizaciones").strong());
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
    changed
}

fn binding_row(ui: &mut Ui, label: &str, chord: &str, enabled: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked = ui.add_enabled(enabled, egui::Button::new(chord)).clicked();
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
