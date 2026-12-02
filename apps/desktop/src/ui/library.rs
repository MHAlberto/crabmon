use super::Action;
use super::commands::Command;
use super::covers::Covers;
use super::dialogs::Dialog;
use super::style;
use crate::services::{Entry, Request, Settings, Snapshot};
use crabmon_emulation::Console;
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, FontId, Frame, Layout, Rect, Response, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, pos2, vec2,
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
        egui::Panel::top("library-header")
            .exact_size(style::TITLEBAR_HEIGHT)
            .resizable(false)
            .frame(Frame::new().fill(palette.panel).inner_margin(egui::Margin {
                left: 14,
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

                ui.spacing_mut().button_padding = vec2(10.0, 4.0);
                ui.spacing_mut().interact_size.y = 26.0;
                ui.horizontal(|ui| {
                    ui.set_height(style::TITLEBAR_HEIGHT);
                    style::wordmark(ui, self.logo.as_ref());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        style::window_caption_buttons(ui);
                        style::titlebar_separator(ui);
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
                        let updates_resp = ui.button("Actualizaciones");
                        if snap.update.is_some() {
                            ui.painter().circle_filled(
                                updates_resp.rect.right_top() + vec2(-4.0, 4.0),
                                3.5,
                                palette.crab,
                            );
                        }
                        if updates_resp.clicked() {
                            action = Some(Action::Command(Command::Updates));
                        }
                        if ui.button("Configuración").clicked() {
                            action = Some(Action::Command(Command::Settings));
                        }
                        if ui.button("Atajos").clicked() {
                            action = Some(Action::Command(Command::Shortcuts));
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
                    if !self.search.is_empty()
                        && ui
                            .button("×")
                            .on_hover_text("Limpiar búsqueda")
                            .clicked()
                    {
                        self.search.clear();
                    }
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
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                let (rect, _) = ui.allocate_exact_size(vec2(76.0, 76.0), Sense::hover());
                style::mark(ui.painter(), rect, palette.crab);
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
        let uv = aspect_fill_uv(texture.size_vec2(), artwork.size());
        egui::Image::new((texture.id(), artwork.size()))
            .uv(uv)
            .corner_radius(7.0)
            .paint_at(ui, artwork);
        ui.painter().rect_stroke(
            artwork,
            7,
            Stroke::new(1.0, Color32::from_white_alpha(24)),
            StrokeKind::Inside,
        );
    } else {
        paint_thematic_cover(ui, artwork, &entry.title, entry.console, palette);
    }

    // Console pill badge in top-left corner of artwork
    let badge_w = if system_tag.len() >= 3 { 36.0 } else { 28.0 };
    let badge = Rect::from_min_size(artwork.min + vec2(7.0, 7.0), vec2(badge_w, 18.0));
    ui.painter()
        .rect_filled(badge, 5, Color32::from_rgba_unmultiplied(16, 20, 26, 205));
    ui.painter().rect_stroke(
        badge,
        5,
        Stroke::new(1.0, system_color.gamma_multiply(0.85)),
        StrokeKind::Inside,
    );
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
    let subtitle = Rect::from_min_max(
        rect.min + vec2(12.0, 134.0),
        rect.right_bottom() - vec2(10.0, 8.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(subtitle), |ui| {
        ui.set_clip_rect(subtitle);
        ui.add(egui::Label::new(RichText::new(system).small().color(palette.quiet)).truncate());
    });
    if entry.favorite {
        let fav_center = artwork.right_top() + vec2(-12.0, 12.0);
        ui.painter().circle_filled(
            fav_center,
            6.5,
            Color32::from_rgba_unmultiplied(16, 20, 26, 185),
        );
        ui.painter().circle_filled(fav_center, 3.8, palette.crab);
    }
    response
}

fn aspect_fill_uv(source: egui::Vec2, dest: egui::Vec2) -> Rect {
    if source.x <= 0.0 || source.y <= 0.0 || dest.x <= 0.0 || dest.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let source_aspect = source.x / source.y;
    let dest_aspect = dest.x / dest.y;
    if source_aspect > dest_aspect {
        let visible_u = dest_aspect / source_aspect;
        let margin = (1.0 - visible_u) * 0.5;
        Rect::from_min_max(pos2(margin, 0.0), pos2(1.0 - margin, 1.0))
    } else {
        let visible_v = source_aspect / dest_aspect;
        let margin = (1.0 - visible_v) * 0.5;
        Rect::from_min_max(pos2(0.0, margin), pos2(1.0, 1.0 - margin))
    }
}

#[derive(Clone, Copy)]
struct CoverTheme {
    base: Color32,
    mid: Color32,
    highlight: Color32,
}

fn cover_theme(title: &str, console: Console) -> CoverTheme {
    let lower = title.to_lowercase();
    if lower.contains("emerald") || lower.contains("esmeralda") {
        return CoverTheme {
            base: Color32::from_rgb(10, 58, 44),
            mid: Color32::from_rgb(18, 128, 82),
            highlight: Color32::from_rgb(122, 238, 178),
        };
    }
    if lower.contains("ruby")
        || lower.contains("rubi")
        || lower.contains("rubí")
        || lower.contains("crimson")
        || lower.contains("fire")
        || lower.contains("fuego")
        || lower.contains("red")
        || lower.contains("rojo")
    {
        return CoverTheme {
            base: Color32::from_rgb(82, 18, 30),
            mid: Color32::from_rgb(176, 38, 54),
            highlight: Color32::from_rgb(252, 165, 165),
        };
    }
    if lower.contains("sapphire")
        || lower.contains("zafiro")
        || lower.contains("blue")
        || lower.contains("azul")
        || lower.contains("aqua")
    {
        return CoverTheme {
            base: Color32::from_rgb(16, 38, 92),
            mid: Color32::from_rgb(32, 88, 184),
            highlight: Color32::from_rgb(147, 197, 253),
        };
    }
    if lower.contains("leaf")
        || lower.contains("hoja")
        || lower.contains("green")
        || lower.contains("verde")
    {
        return CoverTheme {
            base: Color32::from_rgb(20, 68, 36),
            mid: Color32::from_rgb(44, 142, 68),
            highlight: Color32::from_rgb(134, 239, 172),
        };
    }
    if lower.contains("gold")
        || lower.contains("oro")
        || lower.contains("yellow")
        || lower.contains("amarillo")
        || lower.contains("sun")
    {
        return CoverTheme {
            base: Color32::from_rgb(86, 52, 14),
            mid: Color32::from_rgb(184, 122, 26),
            highlight: Color32::from_rgb(253, 224, 96),
        };
    }
    if lower.contains("silver")
        || lower.contains("plata")
        || lower.contains("platinum")
        || lower.contains("platino")
    {
        return CoverTheme {
            base: Color32::from_rgb(40, 48, 64),
            mid: Color32::from_rgb(92, 108, 134),
            highlight: Color32::from_rgb(212, 222, 236),
        };
    }
    if lower.contains("crystal")
        || lower.contains("cristal")
        || lower.contains("diamond")
        || lower.contains("diamante")
    {
        return CoverTheme {
            base: Color32::from_rgb(14, 58, 82),
            mid: Color32::from_rgb(26, 132, 160),
            highlight: Color32::from_rgb(134, 222, 252),
        };
    }
    if lower.contains("violet")
        || lower.contains("violeta")
        || lower.contains("purple")
        || lower.contains("pearl")
        || lower.contains("perla")
        || lower.contains("shadow")
    {
        return CoverTheme {
            base: Color32::from_rgb(52, 24, 90),
            mid: Color32::from_rgb(112, 54, 174),
            highlight: Color32::from_rgb(216, 180, 254),
        };
    }

    const FALLBACKS: [CoverTheme; 8] = [
        CoverTheme {
            base: Color32::from_rgb(24, 46, 86),
            mid: Color32::from_rgb(46, 102, 176),
            highlight: Color32::from_rgb(156, 204, 252),
        },
        CoverTheme {
            base: Color32::from_rgb(18, 64, 62),
            mid: Color32::from_rgb(32, 136, 126),
            highlight: Color32::from_rgb(126, 236, 222),
        },
        CoverTheme {
            base: Color32::from_rgb(76, 30, 52),
            mid: Color32::from_rgb(162, 56, 98),
            highlight: Color32::from_rgb(248, 168, 200),
        },
        CoverTheme {
            base: Color32::from_rgb(80, 44, 22),
            mid: Color32::from_rgb(174, 88, 38),
            highlight: Color32::from_rgb(252, 194, 132),
        },
        CoverTheme {
            base: Color32::from_rgb(44, 34, 88),
            mid: Color32::from_rgb(92, 74, 172),
            highlight: Color32::from_rgb(196, 182, 252),
        },
        CoverTheme {
            base: Color32::from_rgb(28, 64, 34),
            mid: Color32::from_rgb(66, 134, 62),
            highlight: Color32::from_rgb(174, 238, 154),
        },
        CoverTheme {
            base: Color32::from_rgb(22, 54, 72),
            mid: Color32::from_rgb(44, 118, 152),
            highlight: Color32::from_rgb(148, 218, 246),
        },
        CoverTheme {
            base: Color32::from_rgb(72, 34, 28),
            mid: Color32::from_rgb(156, 68, 52),
            highlight: Color32::from_rgb(248, 176, 156),
        },
    ];
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in lower.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let console_salt = match console {
        Console::Gb => 0,
        Console::Gbc => 3,
        Console::Gba => 5,
        _ => 7,
    };
    FALLBACKS[((hash as usize).wrapping_add(console_salt)) % FALLBACKS.len()]
}

fn title_monogram(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return "CM".to_owned();
    }
    let filtered: Vec<&str> = if words.len() > 1 {
        let rest: Vec<&str> = words
            .iter()
            .copied()
            .filter(|w| {
                let lw = w.to_lowercase();
                !matches!(
                    lw.as_str(),
                    "pokemon" | "pokémon" | "version" | "edition" | "the"
                )
            })
            .collect();
        if rest.is_empty() { words } else { rest }
    } else {
        words
    };
    if filtered.len() == 1 {
        filtered[0]
            .chars()
            .take(3)
            .collect::<String>()
            .to_uppercase()
    } else {
        filtered
            .iter()
            .take(3)
            .filter_map(|w| w.chars().next())
            .collect::<String>()
            .to_uppercase()
    }
}

fn paint_thematic_cover(
    ui: &Ui,
    artwork: Rect,
    title: &str,
    console: Console,
    palette: style::Palette,
) {
    let theme = cover_theme(title, console);
    let painter = ui.painter_at(artwork);

    // Rich deep base
    painter.rect_filled(artwork, 7, theme.base);

    // Layered geometric diagonal band & soft radial glows
    let diagonal = vec![
        pos2(artwork.left() + artwork.width() * 0.22, artwork.top()),
        artwork.right_top(),
        artwork.right_bottom(),
        pos2(artwork.left() - artwork.width() * 0.12, artwork.bottom()),
    ];
    painter.add(egui::Shape::convex_polygon(
        diagonal,
        theme.mid.gamma_multiply(0.55),
        Stroke::NONE,
    ));
    painter.circle_filled(
        pos2(
            artwork.right() - artwork.width() * 0.18,
            artwork.top() + artwork.height() * 0.22,
        ),
        artwork.height() * 0.62,
        theme.mid.gamma_multiply(0.50),
    );
    painter.circle_filled(
        pos2(
            artwork.left() + artwork.width() * 0.14,
            artwork.bottom() - artwork.height() * 0.10,
        ),
        artwork.height() * 0.42,
        theme.highlight.gamma_multiply(0.14),
    );

    // Subtle geometric crest ring behind the monogram
    let center = artwork.center();
    let ring_r = 26.0;
    let ring_stroke = Stroke::new(1.5, theme.highlight.gamma_multiply(0.22));
    painter.circle_stroke(center, ring_r, ring_stroke);
    painter.line_segment(
        [
            pos2(center.x - ring_r, center.y),
            pos2(center.x + ring_r, center.y),
        ],
        Stroke::new(1.0, theme.highlight.gamma_multiply(0.16)),
    );

    // Frosted dark emblem medallion + crisp monogram
    let medallion_r = 20.0;
    painter.circle_filled(
        center,
        medallion_r,
        Color32::from_rgba_unmultiplied(12, 16, 22, 145),
    );
    painter.circle_stroke(
        center,
        medallion_r,
        Stroke::new(1.25, theme.highlight.gamma_multiply(0.65)),
    );
    let monogram = title_monogram(title);
    let font_size = if monogram.chars().count() >= 3 {
        13.5
    } else {
        16.0
    };
    painter.text(
        center,
        Align2::CENTER_CENTER,
        monogram,
        FontId::proportional(font_size),
        Color32::WHITE,
    );

    // Clean rounded corner mask so clipped backdrop respects 7px radius
    ui.painter().rect_stroke(
        artwork.expand(4.0),
        11,
        Stroke::new(4.0, palette.panel),
        StrokeKind::Inside,
    );
    ui.painter().rect_stroke(
        artwork,
        7,
        Stroke::new(1.0, theme.highlight.gamma_multiply(0.28)),
        StrokeKind::Inside,
    );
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
