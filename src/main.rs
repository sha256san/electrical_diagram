#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod app;
pub mod canvas;
pub use kairozu::{dsl, export, model, samples, symbols};

use app::KairozuApp;
use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1420.0), px(860.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Kairozu — 電気回路図スタジオ (GUI & 専用コード)".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| KairozuApp::new(window, cx))
            })
            .expect("Kairozu ウィンドウの起動に失敗しました");

            cx.activate(true);
        });
}

#[cfg(test)]
mod tests {
    use crate::dsl::{circuit_to_dsl, parse_dsl};
    use crate::export::{
        circuit_from_json, circuit_to_json, export_png_bytes, export_svg, ExportOptions,
    };
    use crate::model::{Circuit, ComponentKind, GridPoint, SymbolStandard};
    use crate::samples::SAMPLES;

    #[test]
    fn all_builtin_samples_parse_and_roundtrip_losslessly() {
        for sample in SAMPLES {
            let parsed = parse_dsl(sample.dsl)
                .unwrap_or_else(|e| panic!("Sample `{}` failed to parse: {e}", sample.name));
            assert!(
                !parsed.components.is_empty(),
                "Sample `{}` has no components",
                sample.name
            );
            let serialized = circuit_to_dsl(&parsed);
            let reparsed = parse_dsl(&serialized).unwrap_or_else(|e| {
                panic!("Sample `{}` failed roundtrip parse: {e}\n{serialized}", sample.name)
            });
            assert_eq!(parsed.title, reparsed.title);
            assert_eq!(parsed.standard, reparsed.standard);
            assert_eq!(parsed.components, reparsed.components);
            assert_eq!(parsed.wires.len(), reparsed.wires.len());
            for (w1, w2) in parsed.wires.iter().zip(reparsed.wires.iter()) {
                assert_eq!(w1.points, w2.points, "Wire mismatch in `{}`", sample.name);
            }
        }
    }

    #[test]
    fn auto_junction_distinguishes_t_junction_from_unconnected_crossover() {
        // Half adder sample has (8,6) & (6,8) T-junctions and (8,8) unconnected crossover!
        let sample = SAMPLES
            .iter()
            .find(|s| s.name.contains("半加算器"))
            .expect("half adder sample exists");
        let half_adder = parse_dsl(sample.dsl).expect("parse half adder");
        let junctions = half_adder.compute_junctions();
        assert!(
            junctions.contains(&GridPoint::new(8, 6)),
            "Expected T-junction at (8, 6)"
        );
        assert!(
            junctions.contains(&GridPoint::new(6, 8)),
            "Expected T-junction at (6, 8)"
        );
        assert!(
            !junctions.contains(&GridPoint::new(8, 8)),
            "Unconnected 4-way wire crossover at (8, 8) must NOT have a junction dot"
        );
    }

    #[test]
    fn diagonal_wheatstone_bridge_and_diagonal_wires_roundtrip_and_junctions() {
        // 1. Verify textbook diamond Wheatstone bridge vertices & auto-junction dots
        let wb_sample = SAMPLES
            .iter()
            .find(|s| s.name.contains("ホイートストン"))
            .expect("wheatstone bridge sample exists");
        let wb = parse_dsl(wb_sample.dsl).expect("parse wheatstone bridge");
        let junctions = wb.compute_junctions();
        for vertex in [
            GridPoint::new(14, 4),
            GridPoint::new(10, 8),
            GridPoint::new(18, 8),
            GridPoint::new(14, 12),
        ] {
            assert!(
                junctions.contains(&vertex),
                "Expected automatic junction dot at diamond vertex ({}, {})",
                vertex.x,
                vertex.y
            );
        }

        // 2. Verify `--` diagonal wire syntax, mixed `->` / `--` segments, collinear simplification & lossless roundtrip
        let diag_dsl = r#"
title "斜め配線テスト"
style jis
R R1 (10, 6) rot=315 "1kΩ"
R R2 (14, 6) rot=45 "2kΩ"
wire (4, 8) -> (8, 8) -- (12, 4) -> (16, 4)
wire (10, 6) -- (10, 12)
"#;
        let parsed = parse_dsl(diag_dsl).expect("parse diagonal wire DSL");
        assert_eq!(
            parsed.wires[0].points,
            vec![
                GridPoint::new(4, 8),
                GridPoint::new(8, 8),
                GridPoint::new(12, 4),
                GridPoint::new(16, 4),
            ]
        );
        // Interior diagonal T-junction at (10, 6) on segment (8,8)--(12,4) with vertical branch (10,6)--(10,12)
        assert!(
            parsed.compute_junctions().contains(&GridPoint::new(10, 6)),
            "Expected diagonal T-junction at (10, 6)"
        );

        let serialized = circuit_to_dsl(&parsed);
        assert!(
            serialized.contains("--"),
            "Serialized DSL should preserve `--` for diagonal segments:\n{serialized}"
        );
        let reparsed = parse_dsl(&serialized).expect("reparse diagonal wire DSL");
        assert_eq!(parsed.components, reparsed.components);
        assert_eq!(parsed.wires, reparsed.wires);
    }

    #[test]
    fn svg_png_and_json_exports_succeed_for_both_jis_and_ansi() {
        let mut circuit = parse_dsl(SAMPLES[2].dsl).expect("parse BJT amplifier");
        for std_mode in [SymbolStandard::Jis, SymbolStandard::Ansi] {
            circuit.standard = std_mode;
            let svg = export_svg(&circuit, &ExportOptions::default());
            assert!(svg.contains("<svg"));
            assert!(svg.contains("</svg>"));

            let png = export_png_bytes(&circuit, &ExportOptions::default(), 2.0)
                .expect("PNG rasterization should succeed");
            // PNG magic header
            assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        }

        let json = circuit_to_json(&circuit).expect("json serialize");
        let restored = circuit_from_json(&json).expect("json deserialize");
        assert_eq!(circuit, restored);
    }

    #[test]
    fn every_component_kind_renders_valid_geometry_and_dsl_keyword() {
        let mut c = Circuit::new();
        for (i, &kind) in ComponentKind::ALL.iter().enumerate() {
            let kw = kind.dsl_keyword();
            assert_eq!(
                ComponentKind::from_dsl_keyword(kw),
                Some(kind),
                "Keyword `{kw}` did not map back to {kind:?}"
            );
            let id = c.next_component_id(kind);
            let comp = crate::model::Component::new(id, kind, GridPoint::new((i as i32) * 6, 4));
            c.components.push(comp);
        }
        let dsl = circuit_to_dsl(&c);
        let reparsed = parse_dsl(&dsl).expect("all 35 components roundtrip");
        assert_eq!(reparsed.components.len(), ComponentKind::ALL.len());
    }

    #[test]
    fn sequence_control_and_bulb_sample_parses_and_renders_jis_and_ansi() {
        let sample = SAMPLES
            .iter()
            .find(|s| s.name.contains("シーケンス"))
            .expect("sequence control sample exists");
        let parsed = parse_dsl(sample.dsl).expect("parse sequence sample");
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::PushButtonNc));
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::Relay));
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::TimerRelay));
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::TimerContactNo));
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::TimerContactNc));
        assert!(parsed.components.iter().any(|c| c.kind == ComponentKind::Bulb));

        for std_mode in [SymbolStandard::Jis, SymbolStandard::Ansi] {
            let mut c = parsed.clone();
            c.standard = std_mode;
            let svg = export_svg(&c, &ExportOptions::default());
            assert!(svg.contains("<svg") && svg.contains("</svg>"));
            let png = export_png_bytes(&c, &ExportOptions::default(), 2.0)
                .expect("sequence PNG export");
            assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        }

        // Also verify standalone SwitchNc (SWB) roundtrip
        let swb = parse_dsl("SWB S1 (6, 6) \"b接点\"\n").expect("parse SWB");
        assert_eq!(swb.components[0].kind, ComponentKind::SwitchNc);
        let dsl_back = circuit_to_dsl(&swb);
        assert!(dsl_back.contains("SWB"));
    }

    #[test]
    fn ac_source_sine_wave_stays_horizontal_when_rotated() {
        use crate::model::Rotation;
        use crate::symbols::{component_world_primitives, PathCmd, Primitive};

        for rot in [
            Rotation::R0,
            Rotation::R45,
            Rotation::R90,
            Rotation::R135,
            Rotation::R180,
            Rotation::R225,
            Rotation::R270,
            Rotation::R315,
        ] {
            let mut ac = crate::model::Component::new(
                "V1".to_string(),
                ComponentKind::AcSource,
                GridPoint::new(10, 8),
            );
            ac.rotation = rot;
            let prims = component_world_primitives(&ac, SymbolStandard::Jis);
            let sine = prims.iter().find_map(|p| match p {
                Primitive::Path { commands, .. }
                    if commands.iter().any(|c| matches!(c, PathCmd::CubicTo(..))) =>
                {
                    Some(commands)
                }
                _ => None,
            });
            let cmds = sine.expect("AcSource must contain cubic sine wave");
            match cmds[0] {
                PathCmd::MoveTo(x, y) => {
                    assert!(
                        (x - 9.48).abs() < 1e-3 && (y - 8.0).abs() < 1e-3,
                        "AcSource `~` start point rotated unexpectedly at {rot:?}: ({x}, {y})"
                    );
                }
                other => panic!("Expected MoveTo at start of sine wave, got {other:?}"),
            }
        }
    }
}
