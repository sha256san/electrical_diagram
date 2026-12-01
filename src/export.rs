use crate::model::Circuit;
use crate::symbols::{component_world_primitives, FillKind, PathCmd, Primitive, TextAnchor};
#[cfg(not(target_arch = "wasm32"))]
use anyhow::anyhow;
use anyhow::{Context, Result};
use std::fmt::Write as _;

/// Visual styling options for SVG / PNG schematic export.
#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Pixels per grid unit at 1x scale (default 26.0 for crisp publication quality).
    pub px_per_grid: f32,
    /// Padding around circuit bounding box in grid units.
    pub margin_grid: f32,
    /// Whether the outer SVG/PNG canvas background should be transparent instead of white.
    pub transparent_bg: bool,
    /// Base stroke width in pixels at 1x scale.
    pub base_stroke_px: f32,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            px_per_grid: 26.0,
            margin_grid: 1.6,
            transparent_bg: false,
            base_stroke_px: 2.1,
        }
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Export a `Circuit` to a clean, publication-ready SVG string.
pub fn export_svg(circuit: &Circuit, opts: &ExportOptions) -> String {
    let (bx0, by0, bx1, by1) = circuit.bounds_grid().unwrap_or((-6.0, -4.0, 6.0, 4.0));
    let min_gx = bx0 - opts.margin_grid;
    let min_gy = by0 - opts.margin_grid;
    let max_gx = bx1 + opts.margin_grid;
    let max_gy = by1 + opts.margin_grid;

    let s = opts.px_per_grid;
    let width = ((max_gx - min_gx) * s).max(120.0);
    let height = ((max_gy - min_gy) * s).max(80.0);

    let to_px = |gx: f32, gy: f32| -> (f32, f32) { ((gx - min_gx) * s, (gy - min_gy) * s) };

    let ink = "#111827";
    let ink_sub = "#374151";
    let paper = "#FFFFFF";
    let sw = opts.base_stroke_px;

    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{width:.1}" height="{height:.1}" viewBox="0 0 {width:.1} {height:.1}">"#
    );
    let _ = writeln!(svg, "  <title>{}</title>", xml_escape(&circuit.title));

    if !opts.transparent_bg {
        let _ = writeln!(
            svg,
            r#"  <rect x="0" y="0" width="{width:.1}" height="{height:.1}" fill="{paper}" />"#
        );
    }

    // 1. Wires
    let _ = writeln!(
        svg,
        r#"  <g id="wires" fill="none" stroke="{ink}" stroke-width="{sw:.2}" stroke-linecap="round" stroke-linejoin="round">"#
    );
    for w in &circuit.wires {
        if w.points.len() < 2 {
            continue;
        }
        let pts_attr = w
            .points
            .iter()
            .map(|pt| {
                let (px, py) = to_px(pt.x as f32, pt.y as f32);
                format!("{px:.2},{py:.2}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(svg, r#"    <polyline points="{pts_attr}" />"#);
    }
    let _ = writeln!(svg, "  </g>");

    // 2. Components
    let _ = writeln!(
        svg,
        r#"  <g id="components" stroke-linecap="round" stroke-linejoin="round" font-family="'Segoe UI', 'Yu Gothic UI', 'Meiryo', 'Hiragino Sans', sans-serif">"#
    );
    for comp in &circuit.components {
        let prims = component_world_primitives(comp, circuit.standard);
        for prim in prims {
            match prim {
                Primitive::Path {
                    commands,
                    fill,
                    stroke_scale,
                } => {
                    let mut d = String::new();
                    for cmd in commands {
                        match cmd {
                            PathCmd::MoveTo(x, y) => {
                                let (px, py) = to_px(x, y);
                                let _ = write!(d, "M {px:.2} {py:.2} ");
                            }
                            PathCmd::LineTo(x, y) => {
                                let (px, py) = to_px(x, y);
                                let _ = write!(d, "L {px:.2} {py:.2} ");
                            }
                            PathCmd::CubicTo((x1, y1), (x2, y2), (x3, y3)) => {
                                let (p1x, p1y) = to_px(x1, y1);
                                let (p2x, p2y) = to_px(x2, y2);
                                let (p3x, p3y) = to_px(x3, y3);
                                let _ =
                                    write!(d, "C {p1x:.2} {p1y:.2}, {p2x:.2} {p2y:.2}, {p3x:.2} {p3y:.2} ");
                            }
                            PathCmd::Close => d.push('Z'),
                        }
                    }
                    let fill_attr = match fill {
                        FillKind::None => "none",
                        FillKind::Background => paper,
                        FillKind::Solid => ink,
                    };
                    let stroke_w = sw * stroke_scale;
                    let _ = writeln!(
                        svg,
                        r#"    <path d="{}" fill="{fill_attr}" stroke="{ink}" stroke-width="{stroke_w:.2}" />"#,
                        d.trim()
                    );
                }
                Primitive::Circle {
                    center,
                    radius,
                    fill,
                    stroke_scale,
                } => {
                    let (cx, cy) = to_px(center.0, center.1);
                    let r = radius * s;
                    let fill_attr = match fill {
                        FillKind::None => "none",
                        FillKind::Background => paper,
                        FillKind::Solid => ink,
                    };
                    let stroke_w = sw * stroke_scale;
                    let _ = writeln!(
                        svg,
                        r#"    <circle cx="{cx:.2}" cy="{cy:.2}" r="{r:.2}" fill="{fill_attr}" stroke="{ink}" stroke-width="{stroke_w:.2}" />"#
                    );
                }
                Primitive::Text {
                    pos,
                    text,
                    size_scale,
                    anchor,
                    bold,
                    is_secondary,
                } => {
                    let (tx, ty) = to_px(pos.0, pos.1);
                    let font_size = (s * size_scale).max(10.0);
                    let anchor_str = match anchor {
                        TextAnchor::Center => "middle",
                        TextAnchor::Left => "start",
                        TextAnchor::Right => "end",
                    };
                    let weight = if bold { "600" } else { "400" };
                    let color = if is_secondary { ink_sub } else { ink };
                    // Use dy="0.35em" for broad SVG viewer & resvg vertical centering support
                    let _ = writeln!(
                        svg,
                        r#"    <text x="{tx:.2}" y="{ty:.2}" dy="0.35em" text-anchor="{anchor_str}" font-size="{font_size:.1}" font-weight="{weight}" fill="{color}">{}</text>"#,
                        xml_escape(&text)
                    );
                }
            }
        }
    }
    let _ = writeln!(svg, "  </g>");

    // 3. Automatic Junction Dots
    let junctions = circuit.compute_junctions();
    if !junctions.is_empty() {
        let jr = (0.18 * s).max(3.6);
        let _ = writeln!(svg, r#"  <g id="junctions" fill="{ink}">"#);
        for j in junctions {
            let (jx, jy) = to_px(j.x as f32, j.y as f32);
            let _ = writeln!(svg, r#"    <circle cx="{jx:.2}" cy="{jy:.2}" r="{jr:.2}" />"#);
        }
        let _ = writeln!(svg, "  </g>");
    }

    let _ = writeln!(svg, "</svg>");
    svg
}

/// Rasterize a `Circuit` to high-DPI anti-aliased PNG bytes using `resvg` + `tiny-skia`.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_png_bytes(circuit: &Circuit, opts: &ExportOptions, dpi_scale: f32) -> Result<Vec<u8>> {
    let svg_text = export_svg(circuit, opts);
    let mut usvg_opts = resvg::usvg::Options::default();
    usvg_opts.fontdb_mut().load_system_fonts();

    let tree = resvg::usvg::Tree::from_str(&svg_text, &usvg_opts)
        .context("SVGツリーの構築に失敗しました")?;

    let scale = dpi_scale.clamp(1.0, 6.0);
    let size = tree.size();
    let px_w = ((size.width() * scale).ceil() as u32).max(1);
    let px_h = ((size.height() * scale).ceil() as u32).max(1);

    let mut pixmap = tiny_skia::Pixmap::new(px_w, px_h)
        .ok_or_else(|| anyhow!("PNGピクセルバッファ ({px_w}x{px_h}) の確保に失敗しました"))?;

    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap
        .encode_png()
        .context("PNGエンコードに失敗しました")
}

/// Serialize `Circuit` to pretty JSON.
pub fn circuit_to_json(circuit: &Circuit) -> Result<String> {
    serde_json::to_string_pretty(circuit).context("JSONシリアライズに失敗しました")
}

/// Deserialize `Circuit` from JSON.
pub fn circuit_from_json(json_str: &str) -> Result<Circuit> {
    serde_json::from_str(json_str).context("JSONの読み込みに失敗しました")
}
