use std::collections::HashMap;
use std::sync::LazyLock;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, pos2,
    vec2,
};

const CSS: &str = include_str!("../../../web/plugins/media/src/style.css");
const ICONS: &str = include_str!("../../../web/plugins/media/src/Icon.tsx");

pub const THEMES: [&str; 7] = [
    "Cinema", "Ocean", "Plum", "Ember", "Forest", "Noir", "Indigo",
];

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub accent: Color32,
}

impl Palette {
    pub fn theme(index: usize) -> Self {
        static PALETTES: LazyLock<Vec<Palette>> = LazyLock::new(|| {
            THEMES
                .iter()
                .map(|name| {
                    let selector = if *name == "Cinema" {
                        ".md-app, .mc-theme-preview".to_owned()
                    } else {
                        format!("[data-media-theme-preview=\"{}\"]", name.to_lowercase())
                    };
                    let block = CSS
                        .split_once(&selector)
                        .unwrap()
                        .1
                        .split_once('}')
                        .unwrap()
                        .0;
                    let color = |name: &str| {
                        let hex = &block.split_once(name).unwrap().1[..6];
                        let rgb = u32::from_str_radix(hex, 16).unwrap();
                        Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
                    };
                    Palette {
                        bg: color("--md-bg: #"),
                        card: color("--md-card: #"),
                        fg: color("--md-fg: #"),
                        muted: color("--md-muted: #"),
                        accent: color("--md-accent: #"),
                    }
                })
                .collect()
        });
        PALETTES[index]
    }

    pub fn apply(self, ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(self.fg);
        visuals.panel_fill = self.bg;
        visuals.window_fill = mix(self.bg, self.card, 0.35);
        visuals.extreme_bg_color = mix(self.bg, Color32::WHITE, 0.07);
        visuals.selection.bg_fill = self.accent;
        visuals.widgets.inactive.bg_fill = self.card;
        visuals.widgets.inactive.weak_bg_fill = white(25);
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.weak_bg_fill = white(41);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        ctx.set_visuals(visuals);
    }

    pub fn background(self, painter: &Painter, rect: Rect) {
        gradient(painter, rect, |x, y| {
            // CSS ellipse at 70% 0%, with the radius ending at the farthest corner.
            let distance = (((x - 0.70) / 0.70).powi(2) + y * y).sqrt() / 2.0_f32.sqrt();
            if distance <= 0.55 {
                mix(mix(self.card, self.accent, 0.20), self.bg, distance / 0.55)
            } else {
                mix(
                    self.bg,
                    mix(self.bg, Color32::BLACK, 0.35),
                    (distance - 0.55) / 0.45,
                )
            }
        });
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular = egui::FontFamily::Proportional;
    let light = egui::FontFamily::Name("light".into());
    let thin = egui::FontFamily::Name("thin".into());
    let strong = egui::FontFamily::Name("strong".into());
    let bold = egui::FontFamily::Name("bold".into());
    let fallback = fonts.families[&regular].clone();
    fonts.families.insert(light.clone(), fallback.clone());
    fonts.families.insert(thin.clone(), fallback.clone());
    fonts.families.insert(strong.clone(), fallback.clone());
    fonts.families.insert(bold.clone(), fallback);
    let mut add = |family: egui::FontFamily, name: &str, data: egui::FontData| {
        fonts.font_data.insert(name.into(), data.into());
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    };
    // Use the same system font selection as the web gallery, when installed.
    let inter = [
        "/usr/share/fonts/inter/Inter.ttc",
        "/usr/share/fonts/opentype/inter/Inter.ttc",
    ]
    .into_iter()
    .find_map(|path| std::fs::read(path).ok());
    if let Some(inter) = inter {
        let blob: egui::epaint::text::Blob = std::sync::Arc::new(inter);
        for (family, name, index) in [
            (regular, "stilla-inter", 0),
            (light, "stilla-inter-light", 6),
            (thin, "stilla-inter-thin", 8),
            (strong, "stilla-inter-semibold", 12),
            (bold, "stilla-inter-bold", 14),
        ] {
            add(family, name, egui::FontData::from_blob(blob.clone(), index));
        }
    } else {
        for (family, style) in [
            (regular, "Regular"),
            (light, "Light"),
            (thin, "ExtraLight"),
            (strong, "SemiBold"),
            (bold, "Bold"),
        ] {
            if let Some(bytes) = ["/usr/share/fonts/noto", "/usr/share/fonts/truetype/noto"]
                .into_iter()
                .find_map(|root| std::fs::read(format!("{root}/NotoSans-{style}.ttf")).ok())
            {
                add(family, style, egui::FontData::from_owned(bytes));
            }
        }
    }
    ctx.set_fonts(fonts);
}

pub fn font(size: f32, weight: &'static str) -> FontId {
    FontId::new(size, egui::FontFamily::Name(weight.into()))
}

pub fn rounded_gradient(painter: &Painter, rect: Rect, radius: f32, a: Color32, b: Color32) {
    let mut mesh = egui::Mesh::default();
    let direction = vec2(0.5, 0.866);
    let distance = direction.dot(rect.size());
    mesh.colored_vertex(rect.center(), mix(a, b, 0.5));
    for (corner, center) in [
        rect.right_bottom() - vec2(radius, radius),
        rect.left_bottom() + vec2(radius, -radius),
        rect.left_top() + vec2(radius, radius),
        rect.right_top() + vec2(-radius, radius),
    ]
    .into_iter()
    .enumerate()
    {
        for step in 0..=6 {
            let angle = (corner as f32 + step as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
            let point = center + egui::Vec2::angled(angle) * radius;
            let t = 0.5 + (point - rect.center()).dot(direction) / distance;
            mesh.colored_vertex(point, mix(a, b, t));
        }
    }
    for index in 1..28 {
        mesh.add_triangle(0, index, index + 1);
    }
    mesh.add_triangle(0, 28, 1);
    painter.add(mesh);
}

pub fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel =
        |a: u8, b: u8| egui::lerp(f32::from(a)..=f32::from(b), t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

pub fn gradient(painter: &Painter, rect: Rect, color: impl Fn(f32, f32) -> Color32) {
    const STEPS: u32 = 12;
    let mut mesh = egui::Mesh::default();
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let x = column as f32 / STEPS as f32;
            let y = row as f32 / STEPS as f32;
            mesh.colored_vertex(rect.lerp_inside(vec2(x, y)), color(x, y));
            if row < STEPS && column < STEPS {
                let idx = row * (STEPS + 1) + column;
                mesh.add_triangle(idx, idx + 1, idx + STEPS + 1);
                mesh.add_triangle(idx + 1, idx + STEPS + 2, idx + STEPS + 1);
            }
        }
    }
    painter.add(mesh);
}

pub fn icon(painter: &Painter, center: Pos2, name: &str, size: f32, color: Color32) {
    type Paths = HashMap<&'static str, Vec<Vec<Pos2>>>;
    static PATHS: LazyLock<Paths> = LazyLock::new(|| {
        ICONS
            .lines()
            .filter_map(|line| {
                let (name, rest) = line.trim().split_once(": \"")?;
                let (path, _) = rest.split_once('"')?;
                let path = kurbo::BezPath::from_svg(path).ok()?;
                let mut parts = Vec::new();
                let mut points = Vec::new();
                kurbo::flatten(path.iter(), 0.16, |element| match element {
                    kurbo::PathEl::MoveTo(p) => {
                        if !points.is_empty() {
                            parts.push(std::mem::take(&mut points));
                        }
                        points.push(pos2(p.x as f32, p.y as f32));
                    }
                    kurbo::PathEl::LineTo(p) => points.push(pos2(p.x as f32, p.y as f32)),
                    kurbo::PathEl::ClosePath => {
                        if let Some(first) = points.first().copied() {
                            points.push(first);
                        }
                    }
                    _ => {}
                });
                if !points.is_empty() {
                    parts.push(points);
                }
                Some((name, parts))
            })
            .collect()
    });
    let Some(parts) = PATHS.get(name) else { return };
    let scale = size / 24.0;
    let stroke = Stroke::new(1.6 * scale, color);
    for points in parts {
        let points: Vec<_> = points
            .iter()
            .map(|point| center + (*point - pos2(12.0, 12.0)) * scale)
            .collect();
        if points.len() > 1 {
            painter.add(Shape::line(points.clone(), stroke));
        }
        for point in points {
            painter.circle_filled(point, 0.8 * scale, color);
        }
    }
}

pub fn text(painter: &Painter, at: Pos2, align: Align2, label: &str, size: f32, color: Color32) {
    painter.text(at, align, label, FontId::proportional(size), color);
}

pub fn label(ui: &mut Ui, label: &str, size: f32, color: Color32) {
    ui.label(egui::RichText::new(label).size(size).color(color));
}

pub fn button(ui: &mut Ui, size: egui::Vec2, label: &str) -> Response {
    let (id, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

pub fn icon_button(
    ui: &mut Ui,
    name: &str,
    description: &str,
    palette: Palette,
    accent: bool,
) -> Response {
    let response = button(ui, vec2(44.0, 44.0), description);
    let painter = ui.painter();
    let enabled = ui.is_enabled();
    let active = enabled && (response.hovered() || response.has_focus());
    painter.circle_filled(
        response.rect.center(),
        22.0,
        if active {
            palette.accent
        } else if accent {
            palette
                .accent
                .gamma_multiply(if enabled { 0.11 } else { 0.05 })
        } else {
            white(if enabled { 20 } else { 8 })
        },
    );
    if accent && !active {
        painter.circle_stroke(
            response.rect.center(),
            21.5,
            Stroke::new(1.0, palette.accent.gamma_multiply(0.32)),
        );
    }
    icon(
        painter,
        response.rect.center(),
        name,
        23.0,
        if active {
            palette.bg
        } else if !enabled {
            palette.muted
        } else if accent {
            palette.accent
        } else {
            palette.fg
        },
    );
    response.on_hover_text(description)
}

pub fn action(ui: &mut Ui, name: &str, title: &str, palette: Palette) -> Response {
    let response = button(ui, vec2(70.0, 58.0), title);
    let center = response.rect.center();
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(response.rect, 10.0, palette.accent.gamma_multiply(0.18));
    }
    icon(
        ui.painter(),
        pos2(center.x, response.rect.top() + 17.0),
        name,
        24.0,
        palette.fg,
    );
    text(
        ui.painter(),
        pos2(center.x, response.rect.bottom() - 17.0),
        Align2::CENTER_CENTER,
        title,
        12.0,
        palette.muted,
    );
    response
}

pub fn node(
    ui: &mut Ui,
    name: &str,
    title: &str,
    palette: Palette,
    selected: bool,
    compact: bool,
) -> Response {
    let (width, height, size) = if compact {
        let title_width = ui
            .painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(14.0), palette.fg)
            .size()
            .x;
        (title_width + 48.0, 44.0, 14.0)
    } else {
        (168.0, 112.0, 17.0)
    };
    let response = button(ui, vec2(width, height), title);
    let p = ui.painter();
    let rect = response.rect;
    p.rect_filled(
        rect,
        12.0,
        if selected {
            palette.accent
        } else if response.hovered() || response.has_focus() {
            white(31)
        } else {
            white(12)
        },
    );
    if selected {
        p.rect_stroke(
            rect,
            12.0,
            Stroke::new(1.0, white(36)),
            egui::StrokeKind::Inside,
        );
    }
    if compact {
        icon(
            p,
            rect.left_center() + vec2(21.0, 0.0),
            name,
            18.0,
            palette.fg,
        );
        text(
            p,
            rect.left_center() + vec2(37.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            size,
            palette.fg,
        );
    } else {
        icon(p, rect.center() - vec2(0.0, 18.0), name, 38.0, palette.fg);
        text(
            p,
            rect.center() + vec2(0.0, 22.0),
            Align2::CENTER_CENTER,
            title,
            size,
            palette.fg,
        );
    }
    response
}

pub fn time(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
