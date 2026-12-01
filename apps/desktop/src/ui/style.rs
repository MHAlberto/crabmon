use crabmon_emulation::Console;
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
    pub crab: Color32,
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

pub(super) fn wordmark(ui: &mut Ui, logo: Option<&egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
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
    ui.label(RichText::new("CrabMon").size(17.0).strong());
}
