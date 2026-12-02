//! Тема Hallmark «Studio» для egui: токены OKLCH переведены в sRGB,
//! шрифты Lora (заголовки) + Inter (текст), точечная сетка и метки реза.

use eframe::egui::{
    self, pos2, vec2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect,
    Rounding, Stroke, TextStyle,
};
use std::collections::BTreeMap;

// oklch(97.2% 0.006 215) и далее — значения из tokens.css темы Studio.
pub const PAPER: Color32 = Color32::from_rgb(241, 247, 248);
pub const PAPER_2: Color32 = Color32::from_rgb(229, 237, 239);
pub const PAPER_3: Color32 = Color32::from_rgb(216, 226, 228);
pub const PAPER_HI: Color32 = Color32::from_rgb(249, 252, 253);
pub const INK: Color32 = Color32::from_rgb(3, 14, 26);
pub const INK_2: Color32 = Color32::from_rgb(47, 57, 67);
pub const MUTED: Color32 = Color32::from_rgb(88, 98, 106);
pub const RULE: Color32 = Color32::from_rgb(196, 204, 207);
pub const ACCENT: Color32 = Color32::from_rgb(233, 114, 25);
pub const FOCUS: Color32 = Color32::from_rgb(170, 70, 0);
pub const ERROR: Color32 = Color32::from_rgb(190, 35, 35);
pub const SUCCESS: Color32 = Color32::from_rgb(33, 118, 60);
pub const DOT: Color32 = Color32::from_rgb(193, 200, 204);
pub const MARK: Color32 = Color32::from_rgb(70, 79, 88);

pub const RADIUS: f32 = 3.0;

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals();
    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 7.0);
    style.spacing.interact_size.y = 30.0;

    let mut styles: BTreeMap<TextStyle, FontId> = BTreeMap::new();
    styles.insert(TextStyle::Heading, display(26.0));
    styles.insert(TextStyle::Body, body(14.0));
    styles.insert(TextStyle::Button, medium(13.5));
    styles.insert(TextStyle::Small, body(12.0));
    styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    style.text_styles = styles;

    ctx.set_style(style);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.otf")),
    );
    fonts.font_data.insert(
        "InterMedium".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Medium.otf")),
    );
    fonts.font_data.insert(
        "Lora".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/Lora-Regular.ttf")),
    );

    // Inter первым в обычном семействе; встроенные шрифты egui остаются запасными (символы, эмодзи).
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".to_owned());
    fonts.families.insert(
        FontFamily::Name("display".into()),
        vec!["Lora".to_owned(), "Inter".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("medium".into()),
        vec!["InterMedium".to_owned(), "Inter".to_owned()],
    );
    ctx.set_fonts(fonts);
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    let r = Rounding::same(RADIUS);

    v.override_text_color = Some(INK);
    v.panel_fill = PAPER;
    v.window_fill = PAPER_HI;
    v.extreme_bg_color = PAPER_HI;
    v.faint_bg_color = PAPER_2;
    v.code_bg_color = PAPER_2;
    v.window_stroke = Stroke::new(1.0_f32, RULE);
    v.window_rounding = r;
    v.menu_rounding = r;
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.hyperlink_color = FOCUS;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(233, 114, 25, 70);
    v.selection.stroke = Stroke::new(1.0_f32, FOCUS);

    v.widgets.noninteractive.bg_fill = PAPER;
    v.widgets.noninteractive.weak_bg_fill = PAPER;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, RULE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, INK_2);
    v.widgets.noninteractive.rounding = r;

    v.widgets.inactive.bg_fill = PAPER_2;
    v.widgets.inactive.weak_bg_fill = PAPER_HI;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, MARK);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.inactive.rounding = r;

    v.widgets.hovered.bg_fill = PAPER_2;
    v.widgets.hovered.weak_bg_fill = PAPER_2;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.hovered.rounding = r;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = PAPER_3;
    v.widgets.active.weak_bg_fill = PAPER_3;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.active.rounding = r;
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = PAPER_3;
    v.widgets.open.weak_bg_fill = PAPER_3;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.open.rounding = r;
    v
}

/// Точечная сетка — «стол», на котором лежат листы.
pub fn paint_dot_grid(painter: &Painter, rect: Rect) {
    let step = 24.0;
    let mut y = (rect.top() / step).floor() * step + 1.0;
    while y < rect.bottom() {
        let mut x = (rect.left() / step).floor() * step + 1.0;
        while x < rect.right() {
            painter.circle_filled(pos2(x, y), 0.9, DOT);
            x += step;
        }
        y += step;
    }
}

/// Метки реза по углам обложки: короткие уголки снаружи рамки.
pub fn paint_crop_marks(painter: &Painter, r: Rect, color: Color32) {
    let gap = 4.0;
    let len = 8.0;
    let s = Stroke::new(1.0_f32, color);
    let o = r.expand(gap);
    for (cx, dx) in [(o.left(), 1.0), (o.right(), -1.0)] {
        for (cy, dy) in [(o.top(), 1.0), (o.bottom(), -1.0)] {
            painter.line_segment([pos2(cx, cy), pos2(cx + dx * len, cy)], s);
            painter.line_segment([pos2(cx, cy), pos2(cx, cy + dy * len)], s);
        }
    }
}
