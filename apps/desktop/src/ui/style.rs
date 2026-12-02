use crate::services::{ControllerFamily, ControllerStatus};
use crabmon_emulation::Console;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, PointerButton, Pos2, Rect,
    ResizeDirection, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, ViewportCommand,
    WidgetInfo, WidgetType, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub canvas: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub quiet: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub crab: Color32,
    pub connected: Color32,
    pub well: Color32,
    pub gb: Color32,
    pub gbc: Color32,
    pub gba: Color32,
}

const DARK: Palette = Palette {
    canvas: Color32::from_rgb(25, 28, 33),
    panel: Color32::from_rgb(34, 38, 44),
    surface: Color32::from_rgb(43, 48, 56),
    line: Color32::from_rgb(54, 60, 69),
    ink: Color32::from_rgb(241, 244, 249),
    quiet: Color32::from_rgb(160, 168, 181),
    accent: Color32::from_rgb(151, 184, 233),
    on_accent: Color32::from_rgb(19, 24, 32),
    crab: Color32::from_rgb(240, 106, 60),
    connected: Color32::from_rgb(74, 214, 128),
    well: Color32::from_rgb(20, 23, 28),
    gb: Color32::from_rgb(138, 201, 126),
    gbc: Color32::from_rgb(92, 198, 224),
    gba: Color32::from_rgb(151, 184, 233),
};

const LIGHT: Palette = Palette {
    canvas: Color32::from_rgb(234, 236, 239),
    panel: Color32::from_rgb(250, 250, 251),
    surface: Color32::from_rgb(240, 242, 245),
    line: Color32::from_rgb(218, 222, 227),
    ink: Color32::from_rgb(31, 36, 45),
    quiet: Color32::from_rgb(109, 117, 130),
    accent: Color32::from_rgb(53, 93, 157),
    on_accent: Color32::WHITE,
    crab: Color32::from_rgb(214, 77, 32),
    connected: Color32::from_rgb(30, 142, 62),
    well: Color32::from_rgb(228, 231, 236),
    gb: Color32::from_rgb(46, 125, 50),
    gbc: Color32::from_rgb(14, 116, 144),
    gba: Color32::from_rgb(53, 93, 157),
};

pub(super) fn colors(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub(super) fn console_color(palette: Palette, console: Console) -> Color32 {
    match console {
        Console::Gb => palette.gb,
        Console::Gbc => palette.gbc,
        Console::Gba => palette.gba,
        _ => palette.accent,
    }
}

pub(super) fn console_tag(console: Console) -> &'static str {
    match console {
        Console::Gb => "GB",
        Console::Gbc => "GBC",
        Console::Gba => "GBA",
        _ => "ROM",
    }
}

pub(super) fn install(ctx: &egui::Context) {
    for (theme, palette) in [(egui::Theme::Dark, DARK), (egui::Theme::Light, LIGHT)] {
        let mut style = (*ctx.style_of(theme)).clone();
        let v = &mut style.visuals;
        v.override_text_color = Some(palette.ink);
        v.weak_text_color = Some(palette.quiet);
        v.panel_fill = palette.canvas;
        v.window_fill = palette.panel;
        v.window_stroke = Stroke::new(1.0, palette.line);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.faint_bg_color = palette.panel;
        v.extreme_bg_color = palette.well;
        v.text_edit_bg_color = Some(palette.panel);
        v.code_bg_color = palette.surface;
        v.hyperlink_color = palette.accent;
        v.selection.bg_fill = palette.accent.gamma_multiply(0.22);
        v.selection.stroke = Stroke::new(1.0, palette.accent);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.quiet);
        for (widget, fill, border) in [
            (&mut v.widgets.inactive, palette.surface, palette.line),
            (&mut v.widgets.hovered, palette.panel, palette.accent),
            (&mut v.widgets.active, palette.surface, palette.accent),
            (&mut v.widgets.open, palette.surface, palette.accent),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.fg_stroke = Stroke::new(1.0, palette.ink);
            widget.corner_radius = CornerRadius::same(6);
            widget.expansion = 0.0;
        }
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.5);
        style.spacing.interact_size.y = 30.0;
        style.spacing.scroll.fade.strength = 0.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(24.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        ctx.set_style_of(theme, style);
    }
}

pub(super) fn primary(ui: &mut Ui, enabled: bool, label: &str) -> egui::Response {
    let palette = colors(ui);
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).strong().color(palette.on_accent))
            .fill(palette.accent)
            .stroke(Stroke::new(1.0, palette.accent))
            .corner_radius(CornerRadius::same(6))
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

pub(super) fn mark(painter: &egui::Painter, square: Rect, color: Color32) {
    let cell = square.width() / 9.0;
    for (row, bits) in [
        0b110000011_u16,
        0b110000011,
        0b011000110,
        0b001101100,
        0b001111100,
        0b001010100,
        0b000111000,
        0b001000100,
    ]
    .into_iter()
    .enumerate()
    {
        for column in 0..9 {
            if bits & (1 << column) != 0 {
                let origin = square.min + Vec2::new(column as f32, row as f32 + 0.5) * cell;
                let rect = Rect::from_min_size(Pos2::new(origin.x, origin.y), Vec2::splat(cell));
                painter.rect_filled(rect, 0, color);
            }
        }
    }
}

pub(super) fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let png = include_bytes!("../../../../assets/branding/crabmon.png");
    let logo = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [logo.width() as usize, logo.height() as usize],
        logo.as_raw(),
    );
    Some(ctx.load_texture("CrabMon logo", image, egui::TextureOptions::LINEAR))
}

pub(super) const TITLEBAR_HEIGHT: f32 = 38.0;
pub(super) const CAPTION_BUTTONS_WIDTH: f32 = 46.0 * 3.0;

pub(super) fn wordmark(ui: &mut Ui, logo: Option<&egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
    if let Some(texture) = logo {
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        mark(ui.painter(), rect, colors(ui).crab);
    }
    ui.label(RichText::new("CrabMon").size(15.0).strong());
}

pub(super) fn controller_button(ui: &mut Ui, status: &ControllerStatus) -> egui::Response {
    let palette = colors(ui);
    let active_device = status
        .active
        .and_then(|id| status.devices.iter().find(|dev| dev.id == id))
        .or_else(|| status.devices.first());

    if let Some(device) = active_device {
        let lower = device.name.to_ascii_lowercase();
        let short = match device.family {
            ControllerFamily::PlayStation => {
                if lower.contains("dualsense") || lower.contains("ps5") {
                    "PS5 conectado"
                } else {
                    "PS4 conectado"
                }
            }
            ControllerFamily::Xbox => "Xbox conectado",
            ControllerFamily::Nintendo => "Switch Pro conectado",
            ControllerFamily::Generic => "Mando conectado",
        };
        let font = ui
            .style()
            .text_styles
            .get(&TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| FontId::proportional(13.5));
        let galley = ui
            .painter()
            .layout_no_wrap(short.to_owned(), font, palette.connected);
        let height = ui.spacing().interact_size.y.max(26.0);
        let pad_left = 9.0;
        let icon_w = 16.0;
        let icon_gap = 6.0;
        let dot_r = 3.0;
        let dot_gap = 5.0;
        let pad_right = 10.0;
        let total_w =
            pad_left + icon_w + icon_gap + (dot_r * 2.0) + dot_gap + galley.size().x + pad_right;

        let (rect, response) = ui.allocate_exact_size(vec2(total_w, height), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), short));

        let hovered = response.hovered();
        let fill = palette
            .connected
            .gamma_multiply(if hovered { 0.24 } else { 0.16 });
        let stroke = Stroke::new(
            1.0,
            palette
                .connected
                .gamma_multiply(if hovered { 0.90 } else { 0.65 }),
        );
        let radius = CornerRadius::same((height * 0.5).round() as u8);
        let painter = ui.painter();
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);

        let cy = rect.center().y;
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + pad_left + icon_w * 0.5, cy),
            vec2(icon_w, 11.0),
        );
        draw_gamepad_icon(painter, icon_rect, palette.connected, palette.panel);

        let dot_x = rect.left() + pad_left + icon_w + icon_gap + dot_r;
        painter.circle_filled(pos2(dot_x, cy), dot_r, palette.connected);

        let text_x = dot_x + dot_r + dot_gap;
        painter.galley(
            pos2(text_x, cy - galley.size().y * 0.5),
            galley,
            palette.connected,
        );

        let count_note = if status.devices.len() > 1 {
            format!(" ({} mandos activos)", status.devices.len())
        } else {
            String::new()
        };
        response.on_hover_text(format!(
            "{}{count_note}\nClic para probar botones y configurar",
            device.name
        ))
    } else {
        ui.button("Controles").on_hover_text(
            "Enciende un mando Bluetooth (PS5, PS4, Xbox o Switch Pro) o pulsa para configurar",
        )
    }
}

fn draw_gamepad_icon(painter: &egui::Painter, rect: Rect, color: Color32, cutout: Color32) {
    let c = rect.center();
    // Ergonomic grips + upper body silhouette
    painter.circle_filled(pos2(c.x - 4.6, c.y + 1.6), 3.3, color);
    painter.circle_filled(pos2(c.x + 4.6, c.y + 1.6), 3.3, color);
    painter.rect_filled(
        Rect::from_center_size(pos2(c.x, c.y - 1.0), vec2(12.4, 6.2)),
        CornerRadius::same(3),
        color,
    );
    // Bottom center arch cutout
    painter.circle_filled(pos2(c.x, c.y + 4.5), 2.7, cutout);
    // D-pad on the left
    let dpad_stroke = Stroke::new(1.25, cutout);
    painter.line_segment(
        [pos2(c.x - 4.8, c.y - 0.9), pos2(c.x - 2.0, c.y - 0.9)],
        dpad_stroke,
    );
    painter.line_segment(
        [pos2(c.x - 3.4, c.y - 2.3), pos2(c.x - 3.4, c.y + 0.5)],
        dpad_stroke,
    );
    // Face buttons on the right
    painter.circle_filled(pos2(c.x + 2.6, c.y - 0.2), 0.9, cutout);
    painter.circle_filled(pos2(c.x + 4.5, c.y - 1.6), 0.9, cutout);
}

pub(super) fn titlebar_drag_area(ui: &mut Ui, rect: Rect) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let ctx = ui.ctx();
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let drag_resp = ui.interact(rect, ui.id().with("titlebar-drag"), Sense::click_and_drag());
    if drag_resp.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag_resp.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
    }
}

pub(super) fn titlebar_separator(ui: &mut Ui) {
    let palette = colors(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 20.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        (rect.top() + 1.0)..=(rect.bottom() - 1.0),
        Stroke::new(1.0, palette.line),
    );
}

pub(super) fn window_caption_buttons(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let palette = colors(ui);

    ui.allocate_ui_with_layout(
        vec2(CAPTION_BUTTONS_WIDTH, TITLEBAR_HEIGHT),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if window_caption_button(ui, palette, CaptionKind::Close, false)
                .on_hover_text("Cerrar")
                .clicked()
            {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            let max_tip = if is_maximized {
                "Restaurar"
            } else {
                "Maximizar"
            };
            if window_caption_button(ui, palette, CaptionKind::Maximize, is_maximized)
                .on_hover_text(max_tip)
                .clicked()
            {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
            }
            if window_caption_button(ui, palette, CaptionKind::Minimize, false)
                .on_hover_text("Minimizar")
                .clicked()
            {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        },
    );
}

#[derive(Clone, Copy)]
enum CaptionKind {
    Minimize,
    Maximize,
    Close,
}

fn window_caption_button(
    ui: &mut Ui,
    palette: Palette,
    kind: CaptionKind,
    is_maximized: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, TITLEBAR_HEIGHT), Sense::click());
    let hovered = response.hovered();
    let bg = match (kind, hovered) {
        (CaptionKind::Close, true) => Color32::from_rgb(196, 43, 28),
        (_, true) => palette.surface,
        (_, false) => Color32::TRANSPARENT,
    };
    let fg = match (kind, hovered) {
        (CaptionKind::Close, true) => Color32::WHITE,
        (_, true) => palette.ink,
        (_, false) => palette.quiet,
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, 0, bg);
    }
    let c = rect.center();
    let stroke = Stroke::new(1.25, fg);
    match kind {
        CaptionKind::Minimize => {
            painter.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], stroke);
        }
        CaptionKind::Maximize => {
            if is_maximized {
                let back = Rect::from_center_size(pos2(c.x + 1.5, c.y - 1.5), vec2(8.0, 8.0));
                let front = Rect::from_center_size(pos2(c.x - 1.5, c.y + 1.5), vec2(8.0, 8.0));
                painter.rect_stroke(back, 1.0, stroke, StrokeKind::Inside);
                painter.rect_filled(front, 1.0, if hovered { bg } else { palette.panel });
                painter.rect_stroke(front, 1.0, stroke, StrokeKind::Inside);
            } else {
                let box_rect = Rect::from_center_size(c, vec2(9.5, 9.5));
                painter.rect_stroke(box_rect, 1.0, stroke, StrokeKind::Inside);
            }
        }
        CaptionKind::Close => {
            let d = 4.5;
            painter.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], stroke);
            painter.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], stroke);
        }
    }
    response
}

pub(super) fn window_resize_handles(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    if maximized || fullscreen {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let rect = ctx.content_rect();
    let edge = 5.0;
    let left = pos.x <= rect.left() + edge;
    let right = pos.x >= rect.right() - edge;
    let top = pos.y <= rect.top() + edge;
    let bottom = pos.y >= rect.bottom() - edge;
    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((ResizeDirection::West, egui::CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((ResizeDirection::East, egui::CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, egui::CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, egui::CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((direction, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}
