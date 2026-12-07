//! Stage drawing: a 2.5D perspective preview with light beams, and a
//! top-down plan where fixtures are placed by dragging.

use crate::engine::FxState;
use crate::i18n::ts;
use crate::gobo::Gobos;
use crate::model::*;
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};

pub fn beam_dir(st: &FxState, hanging: bool) -> [f32; 3] {
    beam_vector(st.pan, st.tilt, hanging)
}

/// What was clicked on the 2.5D stage.
pub enum StageClick {
    Fixture(u32),
    /// A point to aim at: (x, depth, height).
    Point([f32; 3]),
}

struct Cam {
    cx: f32,
    horizon: f32,
    f: f32,
    dist: f32,
    h: f32,
}

impl Cam {
    fn depth(&self, y: f32) -> f32 {
        (y + self.dist).max(0.3)
    }
    fn p(&self, x: f32, y: f32, z: f32) -> Pos2 {
        let s = self.f / self.depth(y);
        pos2(self.cx + x * s, self.horizon - (z - self.h) * s)
    }
    fn scale_at(&self, y: f32) -> f32 {
        self.f / self.depth(y)
    }
}

fn rgba(c: [f32; 3], a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (a.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn ellipse(center: Pos2, rx: f32, ry: f32, fill: Color32) -> Shape {
    let pts: Vec<Pos2> = (0..28)
        .map(|i| {
            let a = i as f32 / 28.0 * std::f32::consts::TAU;
            pos2(center.x + rx * a.cos(), center.y + ry * a.sin())
        })
        .collect();
    Shape::convex_polygon(pts, fill, Stroke::NONE)
}

/// How a beam is drawn in the 2.5D preview.
#[derive(Clone, Copy, PartialEq)]
enum BeamLook {
    /// Wash: wide and soft, no edges, a pool fading out on the floor.
    Wash,
    /// Spot (or any light with a gobo in): sharp edges; the gobo shows as rays in the beam.
    Spot,
    /// PARs, beams and the rest: a cone with a brighter core.
    Plain,
}

/// A beam seen from the side: a strip from the lens (`s0`, half width `w0`) to the far end
/// (`s1`, half width `w1`). Its opacity across the width follows `across` (values at evenly
/// spaced points from one edge to the other) and fades from `a0` to `a1` along the beam.
#[allow(clippy::too_many_arguments)]
fn beam_strip(mesh: &mut egui::Mesh, s0: Pos2, s1: Pos2, perp: egui::Vec2, w0: f32, w1: f32, across: &[f32], rgb: [f32; 3], a0: f32, a1: f32) {
    let n = across.len();
    if n < 2 {
        return;
    }
    let base = mesh.vertices.len() as u32;
    for (i, v) in across.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
        mesh.colored_vertex(s0 + perp * (w0 * t), rgba(rgb, a0 * v));
        mesh.colored_vertex(s1 + perp * (w1 * t), rgba(rgb, a1 * v));
    }
    for i in 0..n as u32 - 1 {
        let k = base + 2 * i;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
}

/// A pool of light with soft edges: opacity `a` in the middle, fading out to the rim.
fn soft_pool(center: Pos2, rx: f32, ry: f32, rgb: [f32; 3], a: f32) -> Shape {
    const SEG: u32 = 28;
    let rings = [(0.35f32, 0.85f32), (0.65, 0.45), (1.0, 0.0)];
    let mut m = egui::Mesh::default();
    m.colored_vertex(center, rgba(rgb, a));
    for (r, v) in rings {
        for i in 0..SEG {
            let ang = i as f32 / SEG as f32 * std::f32::consts::TAU;
            m.colored_vertex(pos2(center.x + rx * r * ang.cos(), center.y + ry * r * ang.sin()), rgba(rgb, a * v));
        }
    }
    for i in 0..SEG {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % SEG);
    }
    for ring in 0..rings.len() as u32 - 1 {
        let (inner, outer) = (1 + ring * SEG, 1 + (ring + 1) * SEG);
        for i in 0..SEG {
            let j = (i + 1) % SEG;
            m.add_triangle(inner + i, outer + i, outer + j);
            m.add_triangle(inner + i, outer + j, inner + j);
        }
    }
    Shape::mesh(m)
}

/// Visible intensity after strobe flicker.
pub fn visible_dim(st: &FxState, time: f64) -> f32 {
    if st.strobe > 0.0 {
        let hz = 4.0 + 16.0 * st.strobe as f64;
        if (time * hz).fract() < 0.3 {
            st.dim
        } else {
            0.0
        }
    } else {
        st.dim
    }
}

/// Draw the 2.5D stage. Returns what was clicked: a fixture, or — with
/// `pick` (height of the aimed point above the floor) — a point on stage.
/// `marks` are aimed points to show.
#[allow(clippy::too_many_arguments)]
pub fn draw_perspective(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    project: &Project,
    catalog: &[FixtureDef],
    states: &[FxState],
    selected: Option<u32>,
    time: f64,
    pick: Option<f32>,
    marks: &[[f32; 3]],
    gobos: &mut Gobos,
) -> Option<StageClick> {
    let (resp, painter) = ui.allocate_painter(size, Sense::click());
    let rect = resp.rect;
    let st = &project.stage;
    let ctx = ui.ctx().clone();
    let w = st.width.max(2.0);
    let d = st.depth.max(1.0);
    let zmax = st.truss_front.max(st.truss_back).max(3.0) + 0.6;
    let dist = 9.0f32;
    let cam_h = 1.7f32;
    let scale = (rect.width() * 0.9 / w).min((rect.height() - 34.0) / (zmax + 0.2));
    let cam = Cam {
        cx: rect.center().x,
        horizon: rect.top() + 10.0 + (zmax - cam_h) * scale,
        f: scale * dist,
        dist,
        h: cam_h,
    };

    painter.rect_filled(rect, 4.0, Color32::from_rgb(7, 7, 12));
    // back wall & floor
    let hw = w / 2.0;
    let wall_h = zmax + 1.0;
    painter.add(Shape::convex_polygon(
        vec![cam.p(-hw, d, 0.0), cam.p(hw, d, 0.0), cam.p(hw, d, wall_h), cam.p(-hw, d, wall_h)],
        Color32::from_rgb(13, 13, 20),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![cam.p(-hw, 0.0, 0.0), cam.p(hw, 0.0, 0.0), cam.p(hw, d, 0.0), cam.p(-hw, d, 0.0)],
        Color32::from_rgb(24, 24, 32),
        Stroke::new(1.0_f32, Color32::from_rgb(50, 50, 64)),
    ));
    let grid = Stroke::new(0.5_f32, Color32::from_rgb(34, 34, 44));
    let mut x = -hw.floor();
    while x <= hw {
        painter.line_segment([cam.p(x, 0.0, 0.0), cam.p(x, d, 0.0)], grid);
        x += 1.0;
    }
    let mut y = 1.0;
    while y < d {
        painter.line_segment([cam.p(-hw, y, 0.0), cam.p(hw, y, 0.0)], grid);
        y += 1.0;
    }
    // stage front face
    painter.add(Shape::convex_polygon(
        vec![cam.p(-hw, 0.0, 0.0), cam.p(hw, 0.0, 0.0), cam.p(hw, -0.01, -0.8), cam.p(-hw, -0.01, -0.8)],
        Color32::from_rgb(16, 16, 22),
        Stroke::NONE,
    ));

    // drum riser + simple band silhouettes, lit by the front wash
    let front_light: [f32; 3] = {
        let mut c = [0.0f32; 3];
        let mut n = 0.0;
        for (f, s) in project.fixtures.iter().zip(states) {
            if project.group_kind(f.group) == GroupKind::FrontWash {
                let v = visible_dim(s, time);
                for (acc, v_rgb) in c.iter_mut().zip(s.rgb) {
                    *acc += v_rgb * v;
                }
                n += 1.0;
            }
        }
        if n > 0.0 {
            [c[0] / n, c[1] / n, c[2] / n]
        } else {
            [0.0; 3]
        }
    };
    let body = |k: f32| {
        Color32::from_rgb(
            (18.0 + front_light[0] * 120.0 * k) as u8,
            (18.0 + front_light[1] * 120.0 * k) as u8,
            (22.0 + front_light[2] * 120.0 * k) as u8,
        )
    };
    let ry = d * 0.62;
    painter.add(Shape::convex_polygon(
        vec![cam.p(-1.3, ry - 0.9, 0.5), cam.p(1.3, ry - 0.9, 0.5), cam.p(1.3, ry - 0.9, 0.0), cam.p(-1.3, ry - 0.9, 0.0)],
        body(0.4),
        Stroke::NONE,
    ));
    for (bx, by, h) in [(0.0f32, ry - 0.2, 1.75f32), (-2.6, d * 0.32, 1.8), (2.6, d * 0.32, 1.85), (0.0, d * 0.18, 1.8)] {
        let z0 = if (by - (ry - 0.2)).abs() < 0.01 { 0.5 } else { 0.0 };
        let s = cam.scale_at(by);
        let foot = cam.p(bx, by, z0);
        let head = cam.p(bx, by, z0 + h - 0.15);
        painter.rect_filled(Rect::from_min_max(pos2(foot.x - 0.2 * s, head.y + 0.12 * s), pos2(foot.x + 0.2 * s, foot.y)), 3.0, body(0.8));
        painter.circle_filled(head, 0.13 * s, body(0.9));
    }

    // trusses
    let truss = Stroke::new(2.0_f32, Color32::from_rgb(90, 90, 100));
    for (ty, tz) in [(0.4f32, st.truss_front), (d - 0.5, st.truss_back)] {
        painter.line_segment([cam.p(-hw - 0.3, ty, tz), cam.p(hw + 0.3, ty, tz)], truss);
        painter.line_segment([cam.p(-hw - 0.3, ty, tz + 0.3), cam.p(hw + 0.3, ty, tz + 0.3)], Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 80)));
        for sx in [-hw - 0.3, hw + 0.3] {
            painter.line_segment([cam.p(sx, ty, 0.0), cam.p(sx, ty, tz + 0.3)], truss);
        }
    }

    // beams, from back to front
    let mut order: Vec<usize> = (0..project.fixtures.len()).collect();
    order.sort_by(|a, b| project.fixtures[*b].y.total_cmp(&project.fixtures[*a].y));
    for &i in &order {
        let f = &project.fixtures[i];
        let Some(s) = states.get(i) else { continue };
        let def = project.def(catalog, &f.def_id);
        let dim = visible_dim(s, time);
        if dim < 0.02 {
            continue;
        }
        let kind = def.map(|d| d.kind).unwrap_or(FixtureKind::Par);
        let angle = def.map(|d| d.beam_angle).unwrap_or(25.0).clamp(2.0, 70.0);
        let dir = beam_dir(s, f.hanging);
        let max_len = if kind.is_moving() { 14.0 } else { 6.0 };
        let mut len = max_len;
        let mut hits_floor = false;
        if dir[2] < -0.05 {
            let l = f.z / -dir[2];
            if l < len {
                len = l;
                hits_floor = true;
            }
        }
        let start = [f.x, f.y, f.z];
        let end = [start[0] + dir[0] * len, start[1] + dir[1] * len, start[2] + dir[2] * len];
        if end[1] < -2.5 {
            // towards the audience: shorten so it stays in the picture
            let k = (start[1] + 2.5) / (start[1] - end[1]).max(0.01);
            len *= k.clamp(0.1, 1.0);
        }
        let end = [start[0] + dir[0] * len, start[1] + dir[1] * len, start[2] + dir[2] * len];
        let s0 = cam.p(start[0], start[1], start[2]);
        if (cam.p(end[0], end[1], end[2]) - s0).length() < 1.0 {
            continue;
        }
        let half = (angle * 0.5).to_radians().tan();
        let w0 = 0.08 * cam.scale_at(start[1]);
        // the gobo of the fixture (from the wheel slot its channel selects): an image of the
        // library, or a made-up pattern when the library does not have it
        let gobo = s.gobo.and_then(|at| Some((at, def?.wheels.get(at.0 as usize)?.slots.get(at.1 as usize)?))).filter(|(_, sl)| sl.typ == "Gobo").map(|(at, sl)| gobos.image(&ctx, sl, at));
        let spin = if s.gobo_shake { (time * 22.0).sin() as f32 * 0.22 } else { 0.0 };
        let look = match kind {
            _ if gobo.is_some() => BeamLook::Spot,
            FixtureKind::MovingBeam => BeamLook::Plain,
            _ if angle < 12.0 => BeamLook::Plain,
            FixtureKind::MovingWash => BeamLook::Wash,
            FixtureKind::MovingSpot => BeamLook::Spot,
            _ => BeamLook::Plain,
        };
        // a prism splits the beam in three, turning with the prism
        let ends: Vec<[f32; 3]> = if s.prism {
            let r = (len * half).max(0.08) * 1.4;
            let ph = time as f32 * s.prism_rot * 5.0;
            (0..3).map(|k| ph + k as f32 * std::f32::consts::TAU / 3.0).map(|a| [end[0] + a.cos() * r, end[1] + a.sin() * r * 0.6, end[2]]).collect()
        } else {
            vec![end]
        };
        let (dim, narrow_k) = if s.prism { (dim * 0.6, 0.6) } else { (dim, 1.0) };
        for end in ends {
            let s1 = cam.p(end[0], end[1], end[2]);
            let dv = s1 - s0;
            let perp = vec2(-dv.y, dv.x).normalized();
            let w1 = (len * half * narrow_k).max(0.08) * cam.scale_at(end[1]);
            let r_floor = (len * half * narrow_k).max(0.1);
            let mut mesh = egui::Mesh::default();
            match look {
                BeamLook::Wash => {
                    // soft and wide: no edges, the light fades towards the sides and along the beam
                    let a = 0.17 * dim;
                    let soft = |k: f32| (0..17).map(|i| (-k * (i as f32 / 8.0 - 1.0).powi(2)).exp()).collect::<Vec<_>>();
                    beam_strip(&mut mesh, s0, s1, perp, w0 * 2.2, w1 * 1.8, &soft(1.6), s.rgb, a * 0.35, a * 0.03);
                    beam_strip(&mut mesh, s0, s1, perp, w0 * 1.4, w1 * 1.15, &soft(3.0), s.rgb, a, a * 0.08);
                }
                BeamLook::Spot => {
                    // a sharp cone that carries far; through a gobo the haze shows its openings as rays
                    let a = 0.22 * dim;
                    let across: Vec<f32> = match gobo {
                        Some(g) => g.profile(spin, 40).iter().map(|v| 0.1 + 0.9 * v).collect(),
                        None => (0..17).map(|i| 0.72 + 0.28 * (1.0 - (i as f32 / 8.0 - 1.0).powi(2))).collect(),
                    };
                    beam_strip(&mut mesh, s0, s1, perp, w0, w1, &across, s.rgb, a, a * 0.28);
                    let edge = (0.9 * a).min(0.6);
                    for side in [1.0f32, -1.0] {
                        beam_strip(&mut mesh, s0 + perp * (w0 * side), s1 + perp * (w1 * side), perp, 0.5, 0.8, &[1.0, 1.0], s.rgb, edge, edge * 0.25);
                    }
                }
                BeamLook::Plain => {
                    let narrow = angle < 12.0;
                    let base_a = if narrow { 0.42 } else if kind == FixtureKind::Blinder { 0.12 } else { 0.2 } * dim;
                    beam_strip(&mut mesh, s0, s1, perp, w0, w1, &[1.0, 1.0], s.rgb, base_a, base_a * 0.08);
                    // brighter core
                    beam_strip(&mut mesh, s0, s1, perp, w0 * 0.5, w1 * 0.35, &[1.0, 1.0], s.rgb, (base_a * 1.4).min(0.9), base_a * 0.15);
                }
            }
            painter.add(Shape::mesh(mesh));
            if hits_floor {
                let r = r_floor;
                let c = cam.p(end[0], end[1], 0.0);
                let sc = cam.scale_at(end[1]);
                match (look, gobo) {
                    (_, Some(g)) => {
                        // faint halo, and the pattern: a square image squashed into the ellipse of the spot
                        painter.add(ellipse(c, r * sc, r * sc * 0.28, rgba(s.rgb, 0.06 * dim)));
                        let (sn, cs) = spin.sin_cos();
                        let corner = |x: f32, y: f32| pos2(c.x + (x * cs - y * sn) * r * sc, c.y + (x * sn + y * cs) * r * sc * 0.28);
                        let col = rgba(s.rgb, 0.8 * dim);
                        let mut m = egui::Mesh::with_texture(g.tex.id());
                        for (x, y, u, v) in [(-1.0, -1.0, 0.0, 0.0), (1.0, -1.0, 1.0, 0.0), (1.0, 1.0, 1.0, 1.0), (-1.0, 1.0, 0.0, 1.0)] {
                            m.vertices.push(egui::epaint::Vertex { pos: corner(x, y), uv: pos2(u, v), color: col });
                        }
                        m.add_triangle(0, 1, 2);
                        m.add_triangle(0, 2, 3);
                        painter.add(Shape::mesh(m));
                    }
                    (BeamLook::Wash, None) => {
                        // a wide pool, bright in the middle and fading out
                        painter.add(soft_pool(c, r * 1.5 * sc, r * 1.5 * sc * 0.28, s.rgb, 0.42 * dim));
                    }
                    (BeamLook::Spot, None) => {
                        // a disc with a sharp edge
                        painter.add(ellipse(c, r * sc, r * sc * 0.28, rgba(s.rgb, 0.4 * dim)));
                        painter.add(Shape::ellipse_stroke(c, vec2(r * sc, r * sc * 0.28), Stroke::new(1.2_f32, rgba(s.rgb, 0.7 * dim))));
                    }
                    (BeamLook::Plain, None) => {
                        painter.add(ellipse(c, r * sc, r * sc * 0.28, rgba(s.rgb, 0.35 * dim)));
                    }
                }
            }
        }
    }

    // fixture bodies
    let mut clicked = None;
    let pointer = resp.interact_pointer_pos();
    let mut best_d = f32::MAX;
    let mut near_fixture = false;
    for &i in &order {
        let f = &project.fixtures[i];
        let s = states.get(i).copied().unwrap_or_default();
        let def = project.def(catalog, &f.def_id);
        let kind = def.map(|d| d.kind).unwrap_or(FixtureKind::Other);
        let p = cam.p(f.x, f.y, f.z);
        let sc = cam.scale_at(f.y);
        let dim = visible_dim(&s, time);
        let lit = rgba([s.rgb[0] * 0.3 + s.rgb[0] * 0.7 * dim, s.rgb[1] * 0.3 + s.rgb[1] * 0.7 * dim, s.rgb[2] * 0.3 + s.rgb[2] * 0.7 * dim], 1.0);
        let lens = if dim > 0.02 { lit } else { Color32::from_rgb(40, 40, 46) };
        let case = Color32::from_rgb(30, 30, 36);
        let edge = Stroke::new(1.0_f32, Color32::from_rgb(85, 85, 95));
        if dim > 0.05 {
            painter.circle_filled(p, 0.45 * sc, rgba(s.rgb, 0.18 * dim));
        }
        match kind {
            FixtureKind::Blinder => {
                let r = Rect::from_center_size(p, vec2(0.6 * sc, 0.6 * sc));
                painter.rect_filled(r, 2.0, case);
                for dx in [-0.15f32, 0.15] {
                    for dy in [-0.15f32, 0.15] {
                        painter.circle_filled(p + vec2(dx * sc, dy * sc), 0.11 * sc, lens);
                    }
                }
                painter.rect_stroke(r, 2.0, edge, StrokeKind::Inside);
            }
            FixtureKind::Strobe => {
                let r = Rect::from_center_size(p, vec2(0.7 * sc, 0.25 * sc));
                painter.rect_filled(r, 2.0, lens);
                painter.rect_stroke(r, 2.0, edge, StrokeKind::Inside);
            }
            FixtureKind::LedBar => {
                let r = Rect::from_center_size(p, vec2(1.0 * sc, 0.12 * sc));
                painter.rect_filled(r, 1.0, lens);
                painter.rect_stroke(r, 1.0, edge, StrokeKind::Inside);
            }
            k if k.is_moving() => {
                let base_y = if f.hanging { -0.15 } else { 0.15 };
                let base = Rect::from_center_size(p + vec2(0.0, base_y * sc), vec2(0.4 * sc, 0.12 * sc));
                painter.rect_filled(base, 2.0, case);
                painter.circle_filled(p - vec2(0.0, base_y * sc), 0.17 * sc, case);
                painter.circle_filled(p - vec2(0.0, base_y * sc), 0.1 * sc, lens);
                painter.circle_stroke(p - vec2(0.0, base_y * sc), 0.17 * sc, edge);
            }
            _ => {
                painter.circle_filled(p, 0.17 * sc, case);
                painter.circle_filled(p, 0.12 * sc, lens);
                painter.circle_stroke(p, 0.17 * sc, edge);
            }
        }
        if Some(f.id) == selected {
            painter.circle_stroke(p, 0.4 * sc, Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 0)));
        }
        if let Some(pp) = pointer {
            let dd = pp.distance(p);
            if dd < (0.45 * sc).max(10.0) && dd < best_d {
                best_d = dd;
                clicked = Some(f.id);
            }
        }
        if let Some(h) = resp.hover_pos() {
            if h.distance(p) < (0.35 * sc).max(8.0) {
                near_fixture = true;
                painter.text(p + vec2(0.0, 0.45 * sc), egui::Align2::CENTER_TOP, &f.name, egui::FontId::proportional(11.0), Color32::WHITE);
            }
        }
    }
    painter.text(
        pos2(rect.center().x, rect.bottom() - 6.0),
        egui::Align2::CENTER_BOTTOM,
        ts("▼  PUBBLICO  ▼"),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(110, 110, 125),
    );
    // aimed points: a ring on the floor and a cross at the aimed height
    let mark = Color32::from_rgb(255, 220, 60);
    for m in marks {
        let floor = cam.p(m[0], m[1], 0.0);
        let at = cam.p(m[0], m[1], m[2]);
        let sc = cam.scale_at(m[1]);
        painter.add(Shape::ellipse_stroke(floor, vec2(0.3 * sc, 0.09 * sc), Stroke::new(1.5_f32, mark)));
        painter.line_segment([floor, at], Stroke::new(1.0_f32, mark.gamma_multiply(0.6)));
        let r = (0.12 * sc).max(5.0);
        painter.line_segment([at - vec2(r, 0.0), at + vec2(r, 0.0)], Stroke::new(2.0_f32, mark));
        painter.line_segment([at - vec2(0.0, r), at + vec2(0.0, r)], Stroke::new(2.0_f32, mark));
    }
    // a point on the floor (at the asked height), or on the back wall above it
    let to_point = |sp: Pos2, h: f32| -> [f32; 3] {
        let x_at = |y: f32| (sp.x - cam.cx) / cam.scale_at(y);
        if sp.y > cam.horizon + 1.0 {
            let y = cam.f * cam.h / (sp.y - cam.horizon) - cam.dist;
            if y <= d {
                let y = y.max(-1.0);
                return [x_at(y), y, h];
            }
        }
        let z = cam.h - (sp.y - cam.horizon) / cam.scale_at(d);
        [x_at(d), d, z.max(0.0)]
    };
    if pick.is_some() && resp.hovered() && !near_fixture {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if !resp.clicked() {
        return None;
    }
    match (clicked, pick, pointer) {
        (Some(id), _, _) => Some(StageClick::Fixture(id)),
        (None, Some(h), Some(p)) => Some(StageClick::Point(to_point(p, h))),
        _ => None,
    }
}

/// Where saved positions point, on the top-down plan.
pub struct PlanMark {
    /// Point on stage (x, depth, height).
    pub at: [f32; 3],
    /// Names of the positions pointing there.
    pub names: Vec<String>,
    /// Of the position being edited: brighter, with a line from each of its heads.
    pub selected: bool,
    /// Heads pointing there (x, depth).
    pub from: Vec<[f32; 2]>,
}

pub enum PlanDrag {
    Move { last: (f32, f32), moved: bool },
    Rect { start: Pos2 },
}

/// Top-down plan. Fixtures can be selected (Ctrl/Shift = add, drag on empty
/// space = box selection) and dragged together. `marks`: where the saved positions point.
/// Returns true if something moved.
#[allow(clippy::too_many_arguments)]
pub fn draw_plan(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    project: &mut Project,
    catalog: &[FixtureDef],
    states: &[FxState],
    selected: &mut Option<u32>,
    selset: &mut std::collections::BTreeSet<u32>,
    drag: &mut Option<PlanDrag>,
    marks: &[PlanMark],
) -> bool {
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let rect = resp.rect;
    let w = project.stage.width.max(2.0);
    let d = project.stage.depth.max(1.0);
    let sc = ((rect.width() - 20.0) / (w + 2.0)).min((rect.height() - 20.0) / (d + 2.2));
    let cx = rect.center().x;
    let top = rect.top() + 10.0 + (rect.height() - 20.0 - (d + 2.2) * sc) / 2.0;
    let to_s = |x: f32, y: f32| pos2(cx + x * sc, top + (d + 0.5 - y) * sc);
    let from_s = |p: Pos2| ((p.x - cx) / sc, d + 0.5 - (p.y - top) / sc);

    painter.rect_filled(rect, 4.0, Color32::from_rgb(12, 12, 18));
    let hw = w / 2.0;
    let stage = Rect::from_two_pos(to_s(-hw, 0.0), to_s(hw, d));
    painter.rect_filled(stage, 2.0, Color32::from_rgb(28, 28, 38));
    painter.rect_stroke(stage, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 90)), StrokeKind::Inside);
    let grid = Stroke::new(0.5_f32, Color32::from_rgb(40, 40, 52));
    let mut x = -hw.floor();
    while x <= hw {
        painter.line_segment([to_s(x, 0.0), to_s(x, d)], grid);
        x += 1.0;
    }
    let mut y = 1.0;
    while y < d {
        painter.line_segment([to_s(-hw, y), to_s(hw, y)], grid);
        y += 1.0;
    }
    let truss = Stroke::new(3.0_f32, Color32::from_rgb(85, 85, 95));
    painter.line_segment([to_s(-hw - 0.3, 0.4), to_s(hw + 0.3, 0.4)], truss);
    painter.line_segment([to_s(-hw - 0.3, d - 0.5), to_s(hw + 0.3, d - 0.5)], truss);
    let small = egui::FontId::proportional(11.0);
    let gray = Color32::from_rgb(120, 120, 135);
    painter.text(to_s(hw + 0.35, 0.4), egui::Align2::LEFT_CENTER, ts("americana\nfronte"), small.clone(), gray);
    painter.text(to_s(hw + 0.35, d - 0.5), egui::Align2::LEFT_CENTER, ts("americana\nfondo"), small.clone(), gray);
    painter.text(to_s(0.0, -0.9), egui::Align2::CENTER_CENTER, ts("▼  PUBBLICO  ▼"), small.clone(), gray);
    painter.text(to_s(0.0, d + 0.25), egui::Align2::CENTER_CENTER, ts("fondale"), small.clone(), gray);

    // saved positions: a cross where they point (the one being edited on top, with its heads)
    for m in marks.iter().filter(|m| !m.selected).chain(marks.iter().filter(|m| m.selected)) {
        let col = if m.selected { Color32::from_rgb(255, 220, 60) } else { Color32::from_rgb(150, 150, 175) };
        let p = to_s(m.at[0], m.at[1]);
        if m.selected {
            for h in &m.from {
                painter.add(Shape::dashed_line(&[to_s(h[0], h[1]), p], Stroke::new(1.0_f32, col.gamma_multiply(0.7)), 5.0, 4.0));
            }
        }
        let r = if m.selected { 6.0 } else { 4.5 };
        let w = if m.selected { 2.0_f32 } else { 1.5_f32 };
        painter.line_segment([p - vec2(r, r), p + vec2(r, r)], Stroke::new(w, col));
        painter.line_segment([p - vec2(r, -r), p + vec2(r, -r)], Stroke::new(w, col));
        let label = if m.at[2] > 0.05 { crate::i18n::t(&format!("{} ↑{:.1}m", m.names.join(", "), m.at[2])) } else { m.names.join(", ") };
        painter.text(p + vec2(r + 3.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(if m.selected { 11.0 } else { 9.5 }), col);
    }

    // hit testing
    let pick = |p: Pos2, project: &Project| -> Option<u32> {
        let mut best = (f32::MAX, None);
        for f in &project.fixtures {
            let dd = to_s(f.x, f.y).distance(p);
            if dd < 14.0 && dd < best.0 {
                best = (dd, Some(f.id));
            }
        }
        best.1
    };
    let mut changed = false;
    let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift);
    let pressed = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if pressed {
        if let Some(p) = resp.interact_pointer_pos() {
            match pick(p, project) {
                Some(id) => {
                    if additive {
                        if !selset.remove(&id) {
                            selset.insert(id);
                        }
                    } else if !selset.contains(&id) {
                        selset.clear();
                        selset.insert(id);
                    }
                    *selected = if selset.contains(&id) { Some(id) } else { selset.iter().next().copied() };
                    let (x, y) = from_s(p);
                    *drag = Some(PlanDrag::Move { last: (x, y), moved: false });
                }
                None => {
                    if !additive {
                        selset.clear();
                        *selected = None;
                    }
                    *drag = Some(PlanDrag::Rect { start: p });
                }
            }
        }
    }
    if let (Some(dr), Some(p)) = (drag.as_mut(), resp.interact_pointer_pos()) {
        match dr {
            PlanDrag::Move { last, moved } => {
                if resp.dragged() {
                    let (x, y) = from_s(p);
                    let (dx, dy) = (x - last.0, y - last.1);
                    if dx != 0.0 || dy != 0.0 {
                        for f in project.fixtures.iter_mut().filter(|f| selset.contains(&f.id)) {
                            f.x = (f.x + dx).clamp(-hw - 0.5, hw + 0.5);
                            f.y = (f.y + dy).clamp(-0.5, d + 0.3);
                        }
                        *last = (x, y);
                        *moved = true;
                        changed = true;
                    }
                }
            }
            PlanDrag::Rect { start } => {
                let r = Rect::from_two_pos(*start, p);
                painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 200, 80, 25));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_rgb(255, 200, 80)), StrokeKind::Inside);
            }
        }
    }
    let released = drag.is_some() && !ui.input(|i| i.pointer.primary_down());
    if resp.drag_stopped() || released {
        match drag.take() {
            Some(PlanDrag::Move { moved: true, .. }) => {
                let snap = |v: f32| (v * 20.0).round() / 20.0;
                for f in project.fixtures.iter_mut().filter(|f| selset.contains(&f.id)) {
                    f.x = snap(f.x);
                    f.y = snap(f.y);
                }
                changed = true;
            }
            Some(PlanDrag::Move { moved: false, .. }) => {
                // simple click on an already selected fixture: select only that one
                if !additive {
                    if let Some(p) = resp.interact_pointer_pos().or(resp.hover_pos()) {
                        if let Some(id) = pick(p, project) {
                            selset.clear();
                            selset.insert(id);
                            *selected = Some(id);
                        }
                    }
                }
            }
            Some(PlanDrag::Rect { start }) => {
                if let Some(p) = resp.interact_pointer_pos().or(resp.hover_pos()) {
                    let r = Rect::from_two_pos(start, p);
                    if r.width() > 3.0 || r.height() > 3.0 {
                        for f in &project.fixtures {
                            if r.contains(to_s(f.x, f.y)) {
                                selset.insert(f.id);
                            }
                        }
                        if selected.is_none() {
                            *selected = selset.iter().next().copied();
                        }
                    }
                }
            }
            None => {}
        }
    }

    for (i, f) in project.fixtures.iter().enumerate() {
        let s = states.get(i).copied().unwrap_or_default();
        let def = project.def(catalog, &f.def_id);
        let kind = def.map(|d| d.kind).unwrap_or(FixtureKind::Other);
        let p = to_s(f.x, f.y);
        let col = if s.dim > 0.02 {
            rgba([s.rgb[0] * (0.3 + 0.7 * s.dim), s.rgb[1] * (0.3 + 0.7 * s.dim), s.rgb[2] * (0.3 + 0.7 * s.dim)], 1.0)
        } else {
            Color32::from_rgb(55, 55, 62)
        };
        let edge = if Some(f.id) == *selected {
            Stroke::new(2.5_f32, Color32::from_rgb(255, 210, 0))
        } else if selset.contains(&f.id) {
            Stroke::new(2.0_f32, Color32::from_rgb(255, 160, 40))
        } else {
            Stroke::new(1.5_f32, Color32::from_rgb(150, 150, 160))
        };
        match kind {
            FixtureKind::Blinder => {
                let r = Rect::from_center_size(p, vec2(16.0, 16.0));
                painter.rect_filled(r, 2.0, col);
                painter.rect_stroke(r, 2.0, edge, StrokeKind::Outside);
            }
            FixtureKind::Strobe | FixtureKind::LedBar => {
                let r = Rect::from_center_size(p, vec2(22.0, 8.0));
                painter.rect_filled(r, 2.0, col);
                painter.rect_stroke(r, 2.0, edge, StrokeKind::Outside);
            }
            k if k.is_moving() => {
                painter.circle_filled(p, 9.0, col);
                painter.circle_stroke(p, 9.0, edge);
                let dir = beam_dir(&s, f.hanging);
                let tip = p + vec2(dir[0], -dir[1]) * 18.0 * (dir[0].hypot(dir[1])).max(0.2) / (dir[0].hypot(dir[1])).max(0.2);
                painter.line_segment([p, tip], Stroke::new(1.5_f32, col));
            }
            _ => {
                painter.circle_filled(p, 7.0, col);
                painter.circle_stroke(p, 7.0, edge);
            }
        }
        let tag = if f.hanging { crate::i18n::t(&format!("{} ↑{:.1}m", f.name, f.z)) } else { crate::i18n::t(&format!("{} {:.1}m", f.name, f.z)) };
        painter.text(p + vec2(0.0, 11.0), egui::Align2::CENTER_TOP, tag, egui::FontId::proportional(9.5), Color32::from_rgb(170, 170, 185));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_at_points_the_beam_at_the_target() {
        for hanging in [false, true] {
            let f = FixtureInstance { id: 1, def_id: String::new(), name: String::new(), address: 1, x: -2.0, y: 4.0, z: 3.0, hanging, group: 0, aim_pan: 0.0, aim_tilt: 0.0, ..Default::default() };
            for target in [[1.0, 1.0, 1.2], [-3.0, 5.5, 0.0], [0.0, 6.0, 4.5], [-2.0, 4.0, 0.0]] {
                let (pan, tilt) = aim_at(&f, target);
                let d = beam_dir(&FxState { pan, tilt, ..Default::default() }, hanging);
                let v = [target[0] - f.x, target[1] - f.y, target[2] - f.z];
                let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                for i in 0..3 {
                    assert!((d[i] - v[i] / len).abs() < 1e-4, "{hanging} {target:?}: {d:?}");
                }
                assert!(pan.abs() <= 90.0 + 1e-3, "rest pan is the nearest: {pan}");
            }
        }
    }
}
