use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::f32::consts::TAU;

pub fn paint_back(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.7, color);
    painter.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(s, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(-s * 0.15, -s * 0.85)], stroke);
    painter.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(-s * 0.15, s * 0.85)], stroke);
}

pub fn paint_forward(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.7, color);
    painter.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(s, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(s, 0.0), c + Vec2::new(s * 0.15, -s * 0.85)], stroke);
    painter.line_segment([c + Vec2::new(s, 0.0), c + Vec2::new(s * 0.15, s * 0.85)], stroke);
}

pub fn paint_reload(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.7, color);
    let steps = 18;
    let start = -0.35_f32;
    let end = TAU * 0.78;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + (end - start) * (i as f32 / steps as f32);
        pts.push(c + Vec2::new(a.cos() * r, a.sin() * r));
    }
    painter.add(egui::Shape::line(pts, stroke));
    let tip = c + Vec2::new(start.cos() * r, start.sin() * r);
    painter.line_segment([tip, tip + Vec2::new(-4.0, -1.5)], stroke);
    painter.line_segment([tip, tip + Vec2::new(0.5, -4.5)], stroke);
}

pub fn paint_home(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.6, color);
    let roof_top = c + Vec2::new(0.0, -s * 0.95);
    let roof_l = c + Vec2::new(-s, -s * 0.05);
    let roof_r = c + Vec2::new(s, -s * 0.05);
    painter.line_segment([roof_l, roof_top], stroke);
    painter.line_segment([roof_top, roof_r], stroke);
    painter.line_segment([c + Vec2::new(-s * 0.72, 0.0), c + Vec2::new(-s * 0.72, s * 0.9)], stroke);
    painter.line_segment([c + Vec2::new(s * 0.72, 0.0), c + Vec2::new(s * 0.72, s * 0.9)], stroke);
    painter.line_segment([c + Vec2::new(-s * 0.72, s * 0.9), c + Vec2::new(s * 0.72, s * 0.9)], stroke);
}

pub fn paint_plus(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.26;
    let stroke = Stroke::new(1.7, color);
    painter.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(s, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(0.0, -s), c + Vec2::new(0.0, s)], stroke);
}

pub fn paint_close(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.22;
    let stroke = Stroke::new(1.5, color);
    painter.line_segment([c + Vec2::new(-s, -s), c + Vec2::new(s, s)], stroke);
    painter.line_segment([c + Vec2::new(-s, s), c + Vec2::new(s, -s)], stroke);
}

pub fn paint_minimize(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = 5.0;
    painter.line_segment(
        [c + Vec2::new(-s, 0.0), c + Vec2::new(s, 0.0)],
        Stroke::new(1.3, color),
    );
}

pub fn paint_maximize(painter: &egui::Painter, rect: Rect, color: Color32) {
    let r = Rect::from_center_size(rect.center(), Vec2::splat(9.5));
    painter.rect_stroke(r, 1.0, Stroke::new(1.3, color));
}

pub fn paint_search(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center() + Vec2::new(-1.5, -1.5);
    let r = 4.5;
    let stroke = Stroke::new(1.5, color);
    painter.circle_stroke(c, r, stroke);
    painter.line_segment([c + Vec2::new(3.2, 3.2), c + Vec2::new(6.8, 6.8)], stroke);
}

pub fn paint_lock(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.4, color);
    let body = Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(9.0, 7.0));
    painter.rect_stroke(body, 1.5, stroke);
    painter.arc_stroke_or_fallback(c + Vec2::new(0.0, -1.5), 2.8, stroke);
}

trait ArcFallback {
    fn arc_stroke_or_fallback(&self, center: Pos2, radius: f32, stroke: Stroke);
}

impl ArcFallback for egui::Painter {
    fn arc_stroke_or_fallback(&self, center: Pos2, radius: f32, stroke: Stroke) {
        let mut pts = Vec::with_capacity(9);
        for i in 0..=8 {
            let a = std::f32::consts::PI + (std::f32::consts::PI * i as f32 / 8.0);
            pts.push(center + Vec2::new(a.cos() * radius, a.sin() * radius));
        }
        self.add(egui::Shape::line(pts, stroke));
    }
}

pub fn paint_star(painter: &egui::Painter, rect: Rect, color: Color32, filled: bool) {
    let c = rect.center();
    let outer = rect.width().min(rect.height()) * 0.30;
    let inner = outer * 0.44;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 * std::f32::consts::PI / 5.0);
        pts.push(c + Vec2::new(a.cos() * r, a.sin() * r));
    }
    if filled {
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    } else {
        pts.push(pts[0]);
        painter.add(egui::Shape::line(pts, Stroke::new(1.4, color)));
    }
}

pub fn paint_download(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.26;
    let stroke = Stroke::new(1.6, color);
    painter.line_segment([c + Vec2::new(0.0, -s), c + Vec2::new(0.0, s * 0.45)], stroke);
    painter.line_segment([c + Vec2::new(-s * 0.55, -s * 0.05), c + Vec2::new(0.0, s * 0.5)], stroke);
    painter.line_segment([c + Vec2::new(s * 0.55, -s * 0.05), c + Vec2::new(0.0, s * 0.5)], stroke);
    painter.line_segment([c + Vec2::new(-s * 0.85, s * 0.85), c + Vec2::new(s * 0.85, s * 0.85)], stroke);
}

pub fn paint_dots_vertical(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    for dy in [-4.5_f32, 0.0, 4.5] {
        painter.circle_filled(c + Vec2::new(0.0, dy), 1.4, color);
    }
}

pub fn paint_wallet(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let body = Rect::from_center_size(c, Vec2::new(13.0, 10.0));
    painter.rect_stroke(body, 2.0, Stroke::new(1.5, color));
    painter.circle_filled(c + Vec2::new(3.2, 0.0), 1.4, color);
}

pub fn paint_globe(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.2, color);
    painter.circle_stroke(c, r, stroke);
    painter.line_segment([c + Vec2::new(-r, 0.0), c + Vec2::new(r, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(0.0, -r), c + Vec2::new(0.0, r)], stroke);
}

pub fn paint_sparrow_logo(painter: &egui::Painter, center: Pos2, radius: f32, accent: Color32) {
    painter.circle_filled(center, radius, accent);
    let pts = vec![
        center + Vec2::new(-radius * 0.45, radius * 0.15),
        center + Vec2::new(0.0, -radius * 0.48),
        center + Vec2::new(radius * 0.48, radius * 0.10),
        center + Vec2::new(0.0, radius * 0.42),
    ];
    painter.add(egui::Shape::convex_polygon(pts, Color32::WHITE, Stroke::NONE));
}
