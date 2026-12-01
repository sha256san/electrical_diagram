use crate::model::{
    Circuit, Component, ComponentKind, GridPoint, Rotation, SymbolStandard, GRID_PIXELS,
};
use crate::symbols::{component_world_primitives, FillKind, PathCmd, Primitive, TextAnchor};
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::rc::Rc;

/// Viewport pan and zoom transform between logical grid coordinates and canvas-local pixels.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    /// Canvas-local pixel offset of grid origin `(0, 0)`.
    pub pan_x: f32,
    pub pan_y: f32,
    /// Zoom factor (`1.0` = `GRID_PIXELS` per grid unit).
    pub zoom: f32,
    pub show_grid: bool,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan_x: 60.0,
            pan_y: 60.0,
            zoom: 1.15,
            show_grid: true,
        }
    }
}

impl Viewport {
    pub fn scale(self) -> f32 {
        GRID_PIXELS * self.zoom
    }

    /// Convert floating-point grid coordinates `(gx, gy)` to canvas-local pixel coordinates.
    pub fn grid_to_local_px(self, gx: f32, gy: f32) -> (f32, f32) {
        let s = self.scale();
        (self.pan_x + gx * s, self.pan_y + gy * s)
    }

    /// Convert canvas-local pixel coordinates `(lx, ly)` to floating-point grid coordinates.
    pub fn local_px_to_grid_f32(self, lx: f32, ly: f32) -> (f32, f32) {
        let s = self.scale().max(1.0);
        ((lx - self.pan_x) / s, (ly - self.pan_y) / s)
    }

    /// Convert canvas-local pixel coordinates `(lx, ly)` to nearest integer `GridPoint`.
    pub fn local_px_to_snapped_grid(self, lx: f32, ly: f32) -> GridPoint {
        let (gx, gy) = self.local_px_to_grid_f32(lx, ly);
        GridPoint::new(gx.round() as i32, gy.round() as i32)
    }

    /// Zoom around a focal point `(lx, ly)` in canvas-local pixels.
    pub fn zoom_around(&mut self, factor: f32, lx: f32, ly: f32) {
        let (gx, gy) = self.local_px_to_grid_f32(lx, ly);
        self.zoom = (self.zoom * factor).clamp(0.35, 3.5);
        let new_s = self.scale();
        self.pan_x = lx - gx * new_s;
        self.pan_y = ly - gy * new_s;
    }

    /// Fit circuit smoothly into canvas dimensions `(vw, vh)`.
    pub fn fit_circuit(&mut self, circuit: &Circuit, vw: f32, vh: f32) {
        let vw = vw.max(240.0);
        let vh = vh.max(180.0);
        let Some((x0, y0, x1, y1)) = circuit.bounds_grid() else {
            self.pan_x = vw * 0.25;
            self.pan_y = vh * 0.25;
            self.zoom = 1.15;
            return;
        };
        let gw = (x1 - x0 + 4.0).max(8.0);
        let gh = (y1 - y0 + 4.0).max(6.0);
        let zx = vw / (gw * GRID_PIXELS);
        let zy = vh / (gh * GRID_PIXELS);
        self.zoom = zx.min(zy).clamp(0.45, 1.85);
        let s = self.scale();
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        self.pan_x = vw * 0.5 - cx * s;
        self.pan_y = vh * 0.5 - cy * s;
    }
}

/// Find a component pin within `radius_grid` of `(gx, gy)`.
pub fn hit_test_pin(circuit: &Circuit, gx: f32, gy: f32, radius_grid: f32) -> Option<GridPoint> {
    let r2 = radius_grid * radius_grid;
    let mut best: Option<(f32, GridPoint)> = None;
    for comp in &circuit.components {
        for (_, _, ppos, _) in comp.world_pins() {
            let dx = gx - ppos.x as f32;
            let dy = gy - ppos.y as f32;
            let d2 = dx * dx + dy * dy;
            if d2 <= r2 && best.is_none_or(|(b, _)| d2 < b) {
                best = Some((d2, ppos));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Hit-test component body at `(gx, gy)` (returns topmost matching component ID).
pub fn hit_test_component(circuit: &Circuit, gx: f32, gy: f32) -> Option<String> {
    for comp in circuit.components.iter().rev() {
        let (x0, y0, x1, y1) = comp.hit_bounds_grid();
        // Slightly forgiving margin around thin symbols like GND/Terminal/Capacitor
        let pad = 0.28;
        if gx >= x0 - pad && gx <= x1 + pad && gy >= y0 - pad && gy <= y1 + pad {
            return Some(comp.id.clone());
        }
    }
    None
}

/// Hit-test wire segment within `threshold_grid` of `(gx, gy)`.
pub fn hit_test_wire(circuit: &Circuit, gx: f32, gy: f32, threshold_grid: f32) -> Option<u64> {
    let mut best: Option<(f32, u64)> = None;
    for w in circuit.wires.iter().rev() {
        for seg in w.points.windows(2) {
            let d = point_to_segment_dist(
                gx,
                gy,
                seg[0].x as f32,
                seg[0].y as f32,
                seg[1].x as f32,
                seg[1].y as f32,
            );
            if d <= threshold_grid && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, w.id));
            }
        }
    }
    best.map(|(_, id)| id)
}

pub fn point_to_segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0);
    let proj_x = ax + t * vx;
    let proj_y = ay + t * vy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

/// Snapshot passed to the immediate-mode GPUI canvas element each frame.
#[derive(Clone)]
pub struct CanvasRenderData {
    pub circuit: Circuit,
    pub viewport: Viewport,
    pub selected_components: HashSet<String>,
    pub selected_wires: HashSet<u64>,
    pub active_wire: Vec<GridPoint>,
    pub wire_diagonal: bool,
    pub hover_grid: GridPoint,
    pub hover_pin: Option<GridPoint>,
    pub ghost_component: Option<(ComponentKind, Rotation, bool)>,
    pub marquee_grid: Option<(f32, f32, f32, f32)>,
    pub show_pin_hints: bool,
    pub bounds_sink: Rc<Cell<Bounds<Pixels>>>,
}

fn build_commands_path(
    mut builder: PathBuilder,
    commands: &[PathCmd],
    to_win_pt: &impl Fn(f32, f32) -> Point<Pixels>,
) -> Option<Path> {
    let mut cur = (0.0f32, 0.0f32);
    let mut has_seg = false;
    for &cmd in commands {
        match cmd {
            PathCmd::MoveTo(x, y) => {
                cur = (x, y);
                builder.move_to(to_win_pt(x, y));
            }
            PathCmd::LineTo(x, y) => {
                if (x - cur.0).abs() > 1e-5 || (y - cur.1).abs() > 1e-5 {
                    has_seg = true;
                }
                cur = (x, y);
                builder.line_to(to_win_pt(x, y));
            }
            PathCmd::CubicTo(p1, p2, p3) => {
                let p0 = cur;
                const STEPS: usize = 14;
                for step in 1..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let bx = u * u * u * p0.0
                        + 3.0 * u * u * t * p1.0
                        + 3.0 * u * t * t * p2.0
                        + t * t * t * p3.0;
                    let by = u * u * u * p0.1
                        + 3.0 * u * u * t * p1.1
                        + 3.0 * u * t * t * p2.1
                        + t * t * t * p3.1;
                    builder.line_to(to_win_pt(bx, by));
                }
                cur = p3;
                has_seg = true;
            }
            PathCmd::Close => {
                builder.close();
            }
        }
    }
    if has_seg {
        builder.build().ok()
    } else {
        None
    }
}

fn paint_circle(
    window: &mut Window,
    center: Point<Pixels>,
    radius_px: f32,
    fill_color: Option<Hsla>,
    stroke_color: Option<(Hsla, f32)>,
) {
    if radius_px < 0.5 {
        return;
    }
    const SEGMENTS: usize = 28;
    let cx = center.x.as_f32();
    let cy = center.y.as_f32();
    let mut pts = Vec::with_capacity(SEGMENTS);
    for i in 0..SEGMENTS {
        let theta = (i as f32 / SEGMENTS as f32) * TAU;
        pts.push(point(
            px(cx + radius_px * theta.cos()),
            px(cy + radius_px * theta.sin()),
        ));
    }

    if let Some(fc) = fill_color {
        let mut fb = PathBuilder::fill();
        fb.add_polygon(&pts, true);
        if let Ok(path) = fb.build() {
            window.paint_path(path, fc);
        }
    }
    if let Some((sc, sw)) = stroke_color {
        let mut sb = PathBuilder::stroke(px(sw.max(1.0)));
        sb.add_polygon(&pts, true);
        if let Ok(path) = sb.build() {
            window.paint_path(path, sc);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_primitives(
    window: &mut Window,
    cx: &mut App,
    prims: &[Primitive],
    to_win_pt: &impl Fn(f32, f32) -> Point<Pixels>,
    scale_px: f32,
    base_stroke_px: f32,
    ink: Hsla,
    ink_secondary: Hsla,
    paper: Hsla,
) {
    let base_font = window.text_style().font();

    for prim in prims {
        match prim {
            Primitive::Path {
                commands,
                fill,
                stroke_scale,
            } => {
                match fill {
                    FillKind::None => {}
                    FillKind::Background => {
                        if let Some(fpath) =
                            build_commands_path(PathBuilder::fill(), commands, to_win_pt)
                        {
                            window.paint_path(fpath, paper);
                        }
                    }
                    FillKind::Solid => {
                        if let Some(fpath) =
                            build_commands_path(PathBuilder::fill(), commands, to_win_pt)
                        {
                            window.paint_path(fpath, ink);
                        }
                    }
                }
                let sw = (base_stroke_px * stroke_scale).max(1.0);
                if let Some(spath) =
                    build_commands_path(PathBuilder::stroke(px(sw)), commands, to_win_pt)
                {
                    window.paint_path(spath, ink);
                }
            }
            Primitive::Circle {
                center,
                radius,
                fill,
                stroke_scale,
            } => {
                let c_pt = to_win_pt(center.0, center.1);
                let r_px = radius * scale_px;
                let fc = match fill {
                    FillKind::None => None,
                    FillKind::Background => Some(paper),
                    FillKind::Solid => Some(ink),
                };
                let sw = (base_stroke_px * stroke_scale).max(1.0);
                paint_circle(window, c_pt, r_px, fc, Some((ink, sw)));
            }
            Primitive::Text {
                pos,
                text,
                size_scale,
                anchor,
                bold,
                is_secondary,
            } => {
                let font_px = (scale_px * size_scale).clamp(8.5, 42.0);
                let line_h = font_px * 1.25;
                let mut font = base_font.clone();
                if *bold {
                    font.weight = FontWeight::SEMIBOLD;
                }
                let color = if *is_secondary { ink_secondary } else { ink };
                let lines: Vec<&str> = text.split('\n').collect();
                let total_h = (lines.len() as f32) * line_h;
                let anchor_pt = to_win_pt(pos.0, pos.1);
                let start_y = anchor_pt.y.as_f32() - total_h * 0.5;

                for (idx, line_str) in lines.iter().enumerate() {
                    if line_str.is_empty() {
                        continue;
                    }
                    let shared: SharedString = (*line_str).to_string().into();
                    let run = TextRun {
                        len: shared.len(),
                        font: font.clone(),
                        color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped =
                        window
                            .text_system()
                            .shape_line(shared, px(font_px), &[run], None);
                    let w = shaped.width().as_f32();
                    let draw_x = match anchor {
                        TextAnchor::Center => anchor_pt.x.as_f32() - w * 0.5,
                        TextAnchor::Left => anchor_pt.x.as_f32(),
                        TextAnchor::Right => anchor_pt.x.as_f32() - w,
                    };
                    let draw_y = start_y + (idx as f32) * line_h;
                    let _ = shaped.paint(
                        point(px(draw_x), px(draw_y)),
                        px(line_h),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
        }
    }
}

/// Build the GPUI custom schematic canvas element.
pub fn render_schematic_canvas(data: CanvasRenderData) -> impl IntoElement {
    let bounds_sink = data.bounds_sink.clone();
    canvas(
        move |bounds, _window, _cx| {
            bounds_sink.set(bounds);
            bounds
        },
        move |bounds, _prepaint, window, cx| {
            let origin_x = bounds.origin.x.as_f32();
            let origin_y = bounds.origin.y.as_f32();
            let width = bounds.size.width.as_f32();
            let height = bounds.size.height.as_f32();

            let vp = data.viewport;
            let scale = vp.scale();
            let base_stroke = (1.95 * vp.zoom).clamp(1.15, 4.5);

            let paper: Hsla = rgb(0xFFFFFF).into();
            let ink: Hsla = rgb(0x111827).into();
            let ink_sub: Hsla = rgb(0x374151).into();
            let sel_color: Hsla = rgb(0x2563EB).into();
            let sel_fill: Hsla = rgba(0x3B82F61E).into();
            let pin_hint_color: Hsla = rgba(0x0284C799).into();
            let pin_hover_color: Hsla = rgb(0x0284C7).into();

            // Fill canvas background paper
            window.paint_quad(fill(bounds, paper));

            let to_win_pt = |gx: f32, gy: f32| -> Point<Pixels> {
                let (lx, ly) = vp.grid_to_local_px(gx, gy);
                point(px(origin_x + lx), px(origin_y + ly))
            };

            // 1. Grid lines (minor 1-grid & major 5-grid)
            if vp.show_grid && scale >= 7.0 {
                let (gx0, gy0) = vp.local_px_to_grid_f32(0.0, 0.0);
                let (gx1, gy1) = vp.local_px_to_grid_f32(width, height);
                let ix0 = gx0.floor() as i32;
                let ix1 = gx1.ceil() as i32;
                let iy0 = gy0.floor() as i32;
                let iy1 = gy1.ceil() as i32;

                let minor_col: Hsla = rgb(0xF1F5F9).into();
                let major_col: Hsla = rgb(0xE2E8F0).into();

                for gx in ix0..=ix1 {
                    let wx = origin_x + vp.pan_x + (gx as f32) * scale;
                    let is_major = gx.rem_euclid(5) == 0;
                    if !is_major && scale < 11.0 {
                        continue;
                    }
                    let col = if is_major { major_col } else { minor_col };
                    window.paint_quad(fill(
                        Bounds::new(point(px(wx), px(origin_y)), size(px(1.0), px(height))),
                        col,
                    ));
                }
                for gy in iy0..=iy1 {
                    let wy = origin_y + vp.pan_y + (gy as f32) * scale;
                    let is_major = gy.rem_euclid(5) == 0;
                    if !is_major && scale < 11.0 {
                        continue;
                    }
                    let col = if is_major { major_col } else { minor_col };
                    window.paint_quad(fill(
                        Bounds::new(point(px(origin_x), px(wy)), size(px(width), px(1.0))),
                        col,
                    ));
                }
            }

            // 2. Wires
            for w in &data.circuit.wires {
                if w.points.len() < 2 {
                    continue;
                }
                let is_sel = data.selected_wires.contains(&w.id);
                let stroke_w = if is_sel {
                    base_stroke * 1.45
                } else {
                    base_stroke
                };
                let color = if is_sel { sel_color } else { ink };

                let mut sb = PathBuilder::stroke(px(stroke_w));
                sb.move_to(to_win_pt(w.points[0].x as f32, w.points[0].y as f32));
                for &pt in &w.points[1..] {
                    sb.line_to(to_win_pt(pt.x as f32, pt.y as f32));
                }
                if let Ok(path) = sb.build() {
                    window.paint_path(path, color);
                }

                if is_sel {
                    for &pt in &w.points {
                        let c = to_win_pt(pt.x as f32, pt.y as f32);
                        paint_circle(window, c, 3.6, Some(paper), Some((sel_color, 1.5)));
                    }
                }
            }

            // 3. Components + Selection Highlight Frames
            for comp in &data.circuit.components {
                if data.selected_components.contains(&comp.id) {
                    let (bx0, by0, bx1, by1) = comp.hit_bounds_grid();
                    let p0 = to_win_pt(bx0 - 0.25, by0 - 0.25);
                    let p1 = to_win_pt(bx1 + 0.25, by1 + 0.25);
                    let min_x = p0.x.as_f32().min(p1.x.as_f32());
                    let min_y = p0.y.as_f32().min(p1.y.as_f32());
                    let max_x = p0.x.as_f32().max(p1.x.as_f32());
                    let max_y = p0.y.as_f32().max(p1.y.as_f32());
                    let sel_bounds = Bounds::new(
                        point(px(min_x), px(min_y)),
                        size(px(max_x - min_x), px(max_y - min_y)),
                    );
                    window.paint_quad(
                        quad(
                            sel_bounds,
                            px(4.0),
                            sel_fill,
                            Edges::all(px(1.5)),
                            sel_color,
                            BorderStyle::Solid,
                        ),
                    );
                }

                let prims = component_world_primitives(comp, data.circuit.standard);
                let c_ink = if data.selected_components.contains(&comp.id) {
                    sel_color
                } else {
                    ink
                };
                paint_primitives(
                    window,
                    cx,
                    &prims,
                    &to_win_pt,
                    scale,
                    base_stroke,
                    c_ink,
                    ink_sub,
                    paper,
                );

                // Subtle pin connection targets in edit mode
                if data.show_pin_hints {
                    for (_, _, ppos, _) in comp.world_pins() {
                        let pt = to_win_pt(ppos.x as f32, ppos.y as f32);
                        let is_hovered = data.hover_pin == Some(ppos);
                        let r = if is_hovered {
                            (0.24 * scale).clamp(4.0, 7.5)
                        } else {
                            (0.11 * scale).clamp(2.0, 3.6)
                        };
                        let col = if is_hovered {
                            pin_hover_color
                        } else {
                            pin_hint_color
                        };
                        paint_circle(
                            window,
                            pt,
                            r,
                            if is_hovered {
                                Some(rgba(0x38BDF844).into())
                            } else {
                                None
                            },
                            Some((col, if is_hovered { 1.8 } else { 1.1 })),
                        );
                    }
                }
            }

            // 4. Automatic Electrical Junction Dots
            let j_radius = (0.18 * scale).clamp(2.8, 6.5);
            for j in data.circuit.compute_junctions() {
                let jpt = to_win_pt(j.x as f32, j.y as f32);
                paint_circle(window, jpt, j_radius, Some(ink), None);
            }

            // 5. Active Wire-Drawing Preview
            if let Some(&last) = data.active_wire.last() {
                let wire_preview_col: Hsla = if data.wire_diagonal {
                    rgb(0x0D9488).into()
                } else {
                    rgb(0x0284C7).into()
                };
                let mut preview_pts = data.active_wire.clone();
                let target = data.hover_pin.unwrap_or(data.hover_grid);
                if target != last {
                    if !data.wire_diagonal && target.x != last.x && target.y != last.y {
                        // L-shaped orthogonal bend preview
                        let dx = (target.x - last.x).abs();
                        let dy = (target.y - last.y).abs();
                        let corner = if dx >= dy {
                            GridPoint::new(target.x, last.y)
                        } else {
                            GridPoint::new(last.x, target.y)
                        };
                        preview_pts.push(corner);
                    }
                    preview_pts.push(target);
                }

                if preview_pts.len() >= 2 {
                    let mut sb = PathBuilder::stroke(px(base_stroke * 1.2));
                    sb.move_to(to_win_pt(
                        preview_pts[0].x as f32,
                        preview_pts[0].y as f32,
                    ));
                    for &pt in &preview_pts[1..] {
                        sb.line_to(to_win_pt(pt.x as f32, pt.y as f32));
                    }
                    if let Ok(path) = sb.build() {
                        window.paint_path(path, wire_preview_col);
                    }
                }
                for &pt in &data.active_wire {
                    paint_circle(
                        window,
                        to_win_pt(pt.x as f32, pt.y as f32),
                        3.5,
                        Some(wire_preview_col),
                        None,
                    );
                }
            }

            // 6. Placement Ghost Preview
            if let Some((kind, rot, flip)) = data.ghost_component {
                let mut ghost = Component::new(
                    data.circuit.next_component_id(kind),
                    kind,
                    data.hover_grid,
                );
                ghost.rotation = rot;
                ghost.flip = flip;
                let prims = component_world_primitives(&ghost, data.circuit.standard);
                let ghost_ink: Hsla = rgba(0x2563EBAA).into();
                let ghost_paper: Hsla = rgba(0xFFFFFFCC).into();
                paint_primitives(
                    window,
                    cx,
                    &prims,
                    &to_win_pt,
                    scale,
                    base_stroke,
                    ghost_ink,
                    ghost_ink,
                    ghost_paper,
                );
                for (_, _, ppos, _) in ghost.world_pins() {
                    paint_circle(
                        window,
                        to_win_pt(ppos.x as f32, ppos.y as f32),
                        3.4,
                        Some(ghost_ink),
                        None,
                    );
                }
            }

            // 7. Rubber-band Marquee Selection Box
            if let Some((gx0, gy0, gx1, gy1)) = data.marquee_grid {
                let p0 = to_win_pt(gx0.min(gx1), gy0.min(gy1));
                let p1 = to_win_pt(gx0.max(gx1), gy0.max(gy1));
                let m_bounds = Bounds::new(
                    p0,
                    size(
                        px((p1.x.as_f32() - p0.x.as_f32()).max(1.0)),
                        px((p1.y.as_f32() - p0.y.as_f32()).max(1.0)),
                    ),
                );
                window.paint_quad(quad(
                    m_bounds,
                    px(2.0),
                    rgba(0x3B82F622),
                    Edges::all(px(1.2)),
                    sel_color,
                    BorderStyle::Solid,
                ));
            }

            // 8. Subtle Grid Cursor Crosshair in Wire / Place Mode
            if data.ghost_component.is_some() || !data.active_wire.is_empty() {
                let snap = data.hover_pin.unwrap_or(data.hover_grid);
                let cpt = to_win_pt(snap.x as f32, snap.y as f32);
                paint_circle(
                    window,
                    cpt,
                    4.2,
                    None,
                    Some((rgba(0x2563EB88).into(), 1.3)),
                );
            }

            let _ = SymbolStandard::Jis;
        },
    )
    .size_full()
}
