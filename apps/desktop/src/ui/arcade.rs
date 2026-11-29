use crate::services::{ArcadeSkin, Settings};
use eframe::egui::{Color32, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

pub(super) struct Cabinet {
    pub body: Color32,
    pub trim: Color32,
    pub accent: Color32,
}

impl Cabinet {
    pub fn new(settings: &Settings) -> Self {
        let (body, trim, accent) = match settings.arcade_skin {
            ArcadeSkin::Classic => (settings.arcade_color, [41, 32, 59], [203, 183, 239]),
            ArcadeSkin::Ivory => ([224, 214, 188], [84, 67, 55], [222, 128, 93]),
            ArcadeSkin::Graphite => ([32, 42, 49], [18, 29, 34], [122, 205, 191]),
        };
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        Self {
            body: rgb(body),
            trim: rgb(trim),
            accent: rgb(accent),
        }
    }

    pub fn mount(&self, ui: &Ui, rect: Rect) -> Rect {
        let side = (rect.width() * 0.036).clamp(12.0, 32.0);
        let frame = rect.shrink2(vec2(side, 9.0));
        if frame.width() < 36.0 || frame.height() < 32.0 {
            return rect;
        }
        let painter = ui.painter();
        painter.rect_filled(frame, 13, self.trim);
        painter.rect_stroke(
            frame,
            13,
            Stroke::new(1.0, Color32::from_black_alpha(90)),
            StrokeKind::Inside,
        );
        let well = frame.shrink2(vec2(8.0, 7.0));
        painter.rect_filled(well, 8, Color32::from_rgb(13, 13, 17));

        for x in [frame.left() - side * 0.48, frame.right() + side * 0.48] {
            let start = frame.center().y - 12.0;
            for row in 0..4 {
                let y = start + 7.0 * row as f32;
                painter.rect_filled(
                    Rect::from_center_size(pos2(x, y), vec2(5.0, 2.0)),
                    1,
                    self.trim,
                );
            }
        }
        painter.rect_filled(
            Rect::from_center_size(
                pos2(frame.center().x, frame.bottom() - 3.5),
                vec2(28.0, 2.0),
            ),
            1,
            self.accent,
        );
        well.shrink(2.0)
    }
}
