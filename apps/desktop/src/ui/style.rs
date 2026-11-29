use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Stroke, TextStyle, Ui,
    Vec2,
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
    pub well: Color32,
}

const DARK: Palette = Palette {
    canvas: Color32::from_rgb(24, 22, 32),
    panel: Color32::from_rgb(30, 27, 41),
    surface: Color32::from_rgb(39, 35, 52),
    line: Color32::from_rgb(65, 57, 81),
    ink: Color32::from_rgb(247, 241, 255),
    quiet: Color32::from_rgb(183, 174, 198),
    accent: Color32::from_rgb(202, 184, 255),
    on_accent: Color32::from_rgb(34, 26, 58),
    well: Color32::from_rgb(17, 15, 24),
};

const LIGHT: Palette = Palette {
    canvas: Color32::from_rgb(247, 245, 242),
    panel: Color32::from_rgb(252, 250, 247),
    surface: Color32::from_rgb(237, 232, 242),
    line: Color32::from_rgb(220, 210, 229),
    ink: Color32::from_rgb(39, 30, 53),
    quiet: Color32::from_rgb(99, 86, 112),
    accent: Color32::from_rgb(82, 52, 145),
    on_accent: Color32::WHITE,
    well: Color32::from_rgb(233, 227, 236),
};

pub(super) fn colors(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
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
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(8);
        v.faint_bg_color = palette.panel;
        v.extreme_bg_color = palette.well;
        v.text_edit_bg_color = Some(palette.panel);
        v.code_bg_color = palette.surface;
        v.hyperlink_color = palette.accent;
        v.selection.bg_fill = palette.surface;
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
        style.spacing.item_spacing = Vec2::new(9.0, 8.0);
        style.spacing.button_padding = Vec2::new(10.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(27.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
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
            .min_size(egui::vec2(0.0, 34.0)),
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

pub(super) fn wordmark(ui: &mut Ui, logo: Option<&egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(27.0), egui::Sense::hover());
    if let Some(texture) = logo {
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        mark(ui.painter(), rect, colors(ui).accent);
    }
    ui.label(RichText::new("CrabMon").size(19.0).strong());
}
