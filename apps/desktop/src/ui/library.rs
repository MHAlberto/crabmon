use super::Action;
use super::commands::Command;
use super::covers::Covers;
use super::dialogs::Dialog;
use super::style;
use crate::services::{Entry, Request, Settings, Snapshot};
use crabmon_emulation::Console;
use eframe::egui::{
    self, Align, Align2, ComboBox, FontId, Frame, Layout, Rect, Response, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, vec2,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Shelf {
    #[default]
    All,
    Favorites,
    Recent,
}

#[derive(Default)]
pub(super) struct Library {
    search: String,
    console: Option<Console>,
    generation: Option<u8>,
    shelf: Shelf,
    logo: Option<egui::TextureHandle>,
}

impl Library {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        snap: &Snapshot,
        settings: &Settings,
        covers: &mut Covers,
    ) -> Option<Action> {
        let mut action = None;
        let palette = style::colors(ui);
        if self.logo.is_none() {
            self.logo = style::load_logo(ui.ctx());
        }
        Frame::new()
            .fill(palette.panel)
            .stroke(Stroke::new(1.0, palette.line))
            .inner_margin(egui::Margin::symmetric(18, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    style::wordmark(ui, self.logo.as_ref());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_label = if ui.visuals().dark_mode {
                            "Tema claro"
                        } else {
                            "Tema oscuro"
                        };
                        if ui
                            .button(theme_label)
                            .on_hover_text("Cambiar apariencia")
                            .clicked()
                        {
                            action = Some(Action::ToggleTheme);
                        }
                        for (label, command) in [
                            ("Actualizaciones", Command::Updates),
                            ("Configuración", Command::Settings),
                            ("Atajos", Command::Shortcuts),
                        ] {
                            if ui.button(label).clicked() {
                                action = Some(Action::Command(command));
                            }
                        }
                        if style::controller_button(ui, &snap.controllers).clicked() {
                            action = Some(Action::Command(Command::Controls));
                        }
                    });
                });
            });
        ui.spacing_mut().item_spacing.y = 0.0;
        if ui.available_height() < 180.0 {
            return action;
        }

        let count = snap.entries.len();
        egui::Panel::bottom("library-status")
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.line))
                    .inner_margin(egui::Margin::symmetric(18, 6)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Biblioteca local · Sin cuenta · Offline")
                            .small()
                            .color(palette.quiet),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let summary = if count == 1 {
                            format!("CrabMon {} · 1 cartucho", env!("CARGO_PKG_VERSION"))
                        } else {
                            format!("CrabMon {} · {count} cartuchos", env!("CARGO_PKG_VERSION"))
                        };
                        ui.label(RichText::new(summary).small().color(palette.quiet));
                    });
                });
            });

        Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 18))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.horizontal_wrapped(|ui| {
                    ui.heading("Tu biblioteca");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if style::primary(ui, !snap.busy, "Abrir ROM…").clicked() {
                            action = Some(Action::Command(Command::Open));
                        }
                        ui.add_enabled_ui(!snap.busy, |ui| {
                            ui.menu_button("Importar", |ui| {
                                if ui.button("Archivos…").clicked() {
                                    action = Some(Action::Command(Command::Import));
                                    ui.close();
                                }
                                if ui.button("Carpeta…").clicked() {
                                    action = Some(Action::Command(Command::Folder));
                                    ui.close();
                                }
                            });
                        });
                        if Command::Resume.enabled(snap, 0) && ui.button("Continuar").clicked() {
                            action = Some(Action::Command(Command::Resume));
                        }
                    });
                });
                ui.label(
                    RichText::new(
                        "Abre tus cartuchos de Game Boy, Game Boy Color y Game Boy Advance o continúa tu última partida.",
                    )
                    .color(palette.quiet),
                );

                if snap.entries.is_empty() {
                    let empty = self.empty(ui, snap.busy);
                    action = action.take().or(empty);
                    return;
                }

                ui.horizontal_wrapped(|ui| {
                    for (shelf, label) in [
                        (Shelf::All, "Todos"),
                        (Shelf::Favorites, "Favoritos"),
                        (Shelf::Recent, "Recientes"),
                    ] {
                        ui.selectable_value(&mut self.shelf, shelf, label);
                    }
                    ui.separator();
                    if ui
                        .selectable_label(settings.grid_view, "Cuadrícula")
                        .clicked()
                        && !settings.grid_view
                    {
                        action = Some(Action::Grid(true));
                    }
                    if ui.selectable_label(!settings.grid_view, "Lista").clicked()
                        && settings.grid_view
                    {
                        action = Some(Action::Grid(false));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id_salt("library-search")
                            .hint_text("Buscar un juego")
                            .desired_width(220.0),
                    );
                    ComboBox::from_id_salt("console-filter")
                        .selected_text(self.console.map_or_else(
                            || "Todas las consolas".to_owned(),
                            |console| console.to_string(),
                        ))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.console, None, "Todas las consolas");
                            for console in [Console::Gb, Console::Gbc, Console::Gba] {
                                ui.selectable_value(
                                    &mut self.console,
                                    Some(console),
                                    console.to_string(),
                                );
                            }
                        });
                    ComboBox::from_id_salt("generation-filter")
                        .selected_text(self.generation.map_or_else(
                            || "Todas las generaciones".to_owned(),
                            |generation| format!("Generación {generation}"),
                        ))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.generation,
                                None,
                                "Todas las generaciones",
                            );
                            for generation in 1..=3 {
                                ui.selectable_value(
                                    &mut self.generation,
                                    Some(generation),
                                    format!("Generación {generation}"),
                                );
                            }
                        });
                });

                let search = self.search.trim().to_lowercase();
                let mut entries: Vec<_> = snap
                    .entries
                    .iter()
                    .filter(|game| self.console.is_none_or(|console| game.console == console))
                    .filter(|game| {
                        self.generation
                            .is_none_or(|generation| game.generation == Some(generation))
                    })
                    .filter(|game| self.shelf != Shelf::Favorites || game.favorite)
                    .filter(|game| self.shelf != Shelf::Recent || game.last_played.is_some())
                    .filter(|game| search.is_empty() || game.title.to_lowercase().contains(&search))
                    .collect();
                if self.shelf == Shelf::Recent {
                    entries.sort_by_key(|game| std::cmp::Reverse(game.last_played));
                } else {
                    entries.sort_by_cached_key(|game| game.title.to_lowercase());
                }
                if entries.is_empty() {
                    ui.add_space(24.0);
                    let message = if !search.is_empty() {
                        "No hay juegos que coincidan con la búsqueda."
                    } else if self.shelf == Shelf::Favorites {
                        "Agrega favoritos desde el menú de cada juego."
                    } else if self.shelf == Shelf::Recent {
                        "Aquí aparecerán los juegos que abras."
                    } else {
                        "No hay juegos con estos filtros."
                    };
                    ui.weak(message);
                    return;
                }

                ui.add_space(5.0);
                if settings.grid_view {
                    let available = ui.available_width();
                    let gap = ui.spacing().item_spacing.x;
                    let columns = (((available + gap) / 196.0).floor() as usize).max(1);
                    let width = (available - (columns - 1) as f32 * gap) / columns as f32;
                    ScrollArea::vertical().id_salt("games-grid").show_rows(
                        ui,
                        164.0,
                        entries.len().div_ceil(columns),
                        |ui, rows| {
                            for row in rows {
                                ui.horizontal(|ui| {
                                    for entry in entries.iter().skip(row * columns).take(columns) {
                                        ui.push_id(&entry.id, |ui| {
                                            let cover = covers.get(
                                                ui.ctx(),
                                                entry.cover.as_deref(),
                                                entry.cover_revision,
                                            );
                                            let response = tile(ui, entry, width, cover);
                                            if let Some(next) =
                                                game_actions(ui, entry, &response, !snap.busy)
                                            {
                                                action = Some(next);
                                            }
                                        });
                                    }
                                });
                            }
                        },
                    );
                } else {
                    ScrollArea::vertical().id_salt("games-list").show_rows(
                        ui,
                        49.0,
                        entries.len(),
                        |ui, rows| {
                            for index in rows {
                                let entry = entries[index];
                                ui.push_id(&entry.id, |ui| {
                                    let mut button =
                                        egui::Button::new(RichText::new(&entry.title).strong())
                                            .truncate();
                                    if entry.favorite {
                                        button = button.selected(true);
                                    }
                                    ui.horizontal(|ui| {
                                        let title_width = (ui.available_width() * 0.48).max(100.0);
                                        let response = ui.add_sized([title_width, 49.0], button);
                                        if let Some(next) =
                                            game_actions(ui, entry, &response, !snap.busy)
                                        {
                                            action = Some(next);
                                        }
                                        ui.weak(entry.console.to_string());
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if entry.play_seconds > 0 {
                                                    ui.weak(duration(entry.play_seconds));
                                                }
                                                if ui.available_width() >= 96.0
                                                    && let Some(timestamp) = entry.last_played
                                                {
                                                    ui.weak(date(timestamp));
                                                }
                                            },
                                        );
                                    });
                                });
                            }
                        },
                    );
                }
            });
        action
    }

    fn empty(&self, ui: &mut Ui, busy: bool) -> Option<Action> {
        let mut action = None;
        ui.add_space((ui.available_height() * 0.16).clamp(8.0, 96.0));
        ui.vertical_centered(|ui| {
            let palette = style::colors(ui);
            if let Some(texture) = self.logo.as_ref() {
                let (rect, _) = ui.allocate_exact_size(vec2(104.0, 104.0), Sense::hover());
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                let (rect, _) = ui.allocate_exact_size(vec2(92.0, 74.0), Sense::hover());
                cartridge(ui, rect, None, palette.accent, palette);
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("Tu colección empieza aquí")
                    .size(22.0)
                    .strong(),
            );
            ui.weak("Abre una ROM o arrastra aquí tus archivos .gb, .gbc y .gba.");
            ui.add_space(8.0);
            if ui
                .add_enabled(!busy, egui::Button::new("Importar una carpeta"))
                .clicked()
            {
                action = Some(Action::Command(Command::Folder));
            }
        });
        action
    }
}

fn game_actions(ui: &mut Ui, entry: &Entry, response: &Response, enabled: bool) -> Option<Action> {
    let mut action = if enabled && response.clicked() {
        Some(Action::Request(Request::Play(entry.id.clone())))
    } else {
        None
    };
    response.context_menu(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            let favorite = if entry.favorite {
                "Quitar de favoritos"
            } else {
                "Marcar favorito"
            };
            if ui.button(favorite).clicked() {
                action = Some(Action::Request(Request::Favorite(entry.id.clone())));
                ui.close();
            }
            if ui.button("Cambiar portada…").clicked() {
                action = Some(Action::Dialog(Dialog::Cover(entry.id.clone())));
                ui.close();
            }
            if ui.button("Localizar ROM…").clicked() {
                action = Some(Action::Dialog(Dialog::Locate(entry.id.clone())));
                ui.close();
            }
            if ui.button("Quitar de la biblioteca…").clicked() {
                action = Some(Action::Remove(entry.id.clone(), entry.title.clone()));
                ui.close();
            }
        });
        ui.separator();
        ui.add(egui::Label::new(entry.path.to_string_lossy()).truncate());
        if let Some(timestamp) = entry.last_played {
            ui.weak(format!("Última partida el {}", date(timestamp)));
        }
        if entry.play_seconds > 0 {
            ui.weak(format!("Tiempo jugado {}", duration(entry.play_seconds)));
        }
    });
    if response.hovered() {
        let text = format!(
            "{}\n{}\nClic derecho para opciones",
            entry.title, entry.console
        );
        response.clone().on_hover_text(text);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    action
}

fn tile(ui: &mut Ui, entry: &Entry, width: f32, cover: Option<&egui::TextureHandle>) -> Response {
    let palette = style::colors(ui);
    let system_color = style::console_color(palette, entry.console);
    let system_tag = style::console_tag(entry.console);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 164.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), &entry.title));
    let selected = response.hovered() || response.has_focus();
    ui.painter().rect_filled(rect, 8, palette.panel);
    ui.painter().rect_stroke(
        rect,
        8,
        Stroke::new(
            if selected { 1.5 } else { 1.0 },
            if selected {
                palette.accent
            } else {
                palette.line
            },
        ),
        StrokeKind::Inside,
    );

    let artwork = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(rect.width() - 14.0, 96.0));
    ui.painter().rect_filled(artwork, 7, palette.well);
    if let Some(texture) = cover {
        let source = texture.size_vec2();
        let scale = (artwork.width() / source.x).min(artwork.height() / source.y);
        let dest = Rect::from_center_size(artwork.center(), source * scale);
        ui.painter().image(
            texture.id(),
            dest,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        let cart = Rect::from_center_size(artwork.center(), vec2(74.0, 56.0));
        cartridge(ui, cart, Some(system_tag), system_color, palette);
    }

    // Console pill badge in top-left corner of artwork
    let badge_w = if system_tag.len() >= 3 { 36.0 } else { 28.0 };
    let badge = Rect::from_min_size(artwork.min + vec2(7.0, 7.0), vec2(badge_w, 18.0));
    ui.painter().rect_filled(badge, 5, palette.panel);
    ui.painter()
        .rect_stroke(badge, 5, Stroke::new(1.0, system_color), StrokeKind::Inside);
    ui.painter().text(
        badge.center(),
        Align2::CENTER_CENTER,
        system_tag,
        FontId::monospace(10.5),
        system_color,
    );

    let title = Rect::from_min_max(
        rect.min + vec2(12.0, 109.0),
        rect.right_bottom() - vec2(10.0, 34.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(title), |ui| {
        ui.set_clip_rect(title);
        ui.add(egui::Label::new(RichText::new(&entry.title).strong()).truncate());
    });
    let system = match entry.generation {
        Some(generation) => format!("{} · Gen. {generation}", entry.console),
        None => entry.console.to_string(),
    };
    ui.painter_at(rect.shrink(7.0)).text(
        rect.left_bottom() + vec2(12.0, -17.0),
        Align2::LEFT_CENTER,
        system,
        FontId::proportional(12.0),
        palette.quiet,
    );
    if entry.favorite {
        ui.painter()
            .circle_filled(artwork.right_top() + vec2(-11.0, 11.0), 4.0, palette.crab);
    }
    response
}

fn cartridge(
    ui: &Ui,
    rect: Rect,
    system: Option<&str>,
    tint: egui::Color32,
    palette: style::Palette,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, 9, palette.surface);
    painter.rect_stroke(rect, 9, Stroke::new(1.0, palette.line), StrokeKind::Inside);
    let stripe = Rect::from_min_size(rect.min + vec2(10.0, 3.0), vec2(rect.width() - 20.0, 3.0));
    painter.rect_filled(stripe, 2, tint);
    let label = Rect::from_min_max(rect.min + vec2(8.0, 9.0), rect.max - vec2(8.0, 12.0));
    painter.rect_filled(label, 5, palette.well);
    match system {
        Some(system) => {
            painter.text(
                label.center(),
                Align2::CENTER_CENTER,
                system,
                FontId::monospace(13.5),
                tint,
            );
        }
        None => style::mark(
            painter,
            Rect::from_center_size(label.center(), vec2(30.0, 30.0)),
            tint,
        ),
    }
    for index in 0..5 {
        let pin = rect.center_bottom() + vec2((index as f32 - 2.0) * 5.5, -5.0);
        painter.rect_filled(
            Rect::from_center_size(pin, vec2(2.5, 2.5)),
            1,
            palette.quiet,
        );
    }
}

fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    if minutes == 0 {
        format!("{seconds} s")
    } else if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

fn date(timestamp: u64) -> String {
    // Unix days to Gregorian calendar, split into 400-year cycles.
    let day_count = (timestamp / 86_400).min(2_932_896) as i64 + 719_468;
    let era = day_count / 146_097;
    let day_of_era = day_count % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = era * 400 + year_of_era + i64::from(month <= 2);
    format!("{day:02}/{month:02}/{year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_dates_handle_the_epoch_and_leap_days() {
        assert_eq!(date(0), "01/01/1970");
        assert_eq!(date(1_709_164_800), "29/02/2024");
    }
}
