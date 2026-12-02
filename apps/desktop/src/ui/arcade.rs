use crate::services::{ArcadeSkin, Settings};
use eframe::egui::{Color32, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

pub(super) struct Cabinet {
    pub body: Color32,
    pub bezel: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

impl Cabinet {
    pub fn new(settings: &Settings) -> Self {
        let (body, bezel, border, accent) = match settings.arcade_skin {
            // Studio dark (CrabPDF-inspired slate matte frame)
            ArcadeSkin::Classic => (
                [25, 28, 33],
                [34, 38, 44],
                [54, 60, 69],
                settings.arcade_color,
            ),
            // Paper / Light studio frame
            ArcadeSkin::Ivory => (
                [234, 236, 239],
                [248, 249, 251],
                [210, 215, 222],
                [53, 93, 157],
            ),
            // Midnight / OLED frame with subtle crab coral LED
            ArcadeSkin::Graphite => ([16, 18, 22], [24, 27, 33], [46, 51, 60], [240, 106, 60]),
        };
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let luminance = 0.299 * f32::from(accent[0])
            + 0.587 * f32::from(accent[1])
            + 0.114 * f32::from(accent[2]);
        let on_accent = if luminance < 145.0 {
            Color32::WHITE
        } else {
            Color32::from_rgb(19, 24, 32)
        };
        Self {
            body: rgb(body),
            bezel: rgb(bezel),
            border: rgb(border),
            accent: rgb(accent),
            on_accent,
        }
    }

    pub fn mount(&self, ui: &Ui, rect: Rect) -> Rect {
        let pad_x = (rect.width() * 0.024).clamp(10.0, 26.0);
        let pad_y = (rect.height() * 0.022).clamp(8.0, 20.0);
        let frame = rect.shrink2(vec2(pad_x, pad_y));
        if frame.width() < 48.0 || frame.height() < 40.0 {
            return rect;
        }
        let painter = ui.painter();
        painter.rect_filled(frame, 10, self.bezel);
        painter.rect_stroke(frame, 10, Stroke::new(1.0, self.border), StrokeKind::Inside);

        let well = frame.shrink2(vec2(9.0, 9.0));
        painter.rect_filled(well, 6, Color32::from_rgb(12, 14, 18));
        painter.rect_stroke(
            well,
            6,
            Stroke::new(1.0, Color32::from_black_alpha(120)),
            StrokeKind::Inside,
        );

        // Minimal power status dot centered on the bottom bezel
        painter.circle_filled(
            pos2(frame.center().x, frame.bottom() - 4.5),
            2.2,
            self.accent,
        );
        well.shrink(2.0)
    }
}
