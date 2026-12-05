use crate::model::{Component, ComponentKind, GridPoint, SymbolStandard};
use serde::Serialize;

/// Pin definition in component-local integer grid coordinates.
#[derive(Copy, Clone, Debug)]
pub struct PinDef {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub local: GridPoint,
    /// Outward normal vector `(dx, dy)` in local coordinates for smart orthogonal wire routing.
    pub dir: (i32, i32),
}

/// Fill style for closed vector paths and circles.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum FillKind {
    None,
    /// Filled with schematic background color (masks grid lines behind component bodies/circles).
    Background,
    /// Filled with foreground ink color (arrowheads, diode triangles, battery thick pole).
    Solid,
}

/// Affine-invariant vector path command in grid units.
#[derive(Copy, Clone, Debug, Serialize)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo((f32, f32), (f32, f32), (f32, f32)),
    Close,
}

impl PathCmd {
    pub fn transform(self, f: impl Fn(f32, f32) -> (f32, f32)) -> Self {
        match self {
            Self::MoveTo(x, y) => {
                let (nx, ny) = f(x, y);
                Self::MoveTo(nx, ny)
            }
            Self::LineTo(x, y) => {
                let (nx, ny) = f(x, y);
                Self::LineTo(nx, ny)
            }
            Self::CubicTo((x1, y1), (x2, y2), (x3, y3)) => {
                let p1 = f(x1, y1);
                let p2 = f(x2, y2);
                let p3 = f(x3, y3);
                Self::CubicTo(p1, p2, p3)
            }
            Self::Close => Self::Close,
        }
    }
}

/// Text alignment anchor.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum TextAnchor {
    Center,
    Left,
    Right,
}

/// High-level vector primitive in world or local grid coordinates.
#[derive(Clone, Debug, Serialize)]
pub enum Primitive {
    Path {
        commands: Vec<PathCmd>,
        fill: FillKind,
        stroke_scale: f32,
    },
    Circle {
        center: (f32, f32),
        radius: f32,
        fill: FillKind,
        stroke_scale: f32,
    },
    Text {
        pos: (f32, f32),
        text: String,
        size_scale: f32,
        anchor: TextAnchor,
        bold: bool,
        is_secondary: bool,
    },
}

/// Return pin definitions for a component kind.
pub fn pin_defs(kind: ComponentKind) -> &'static [PinDef] {
    const TWO_PIN_AB: &[PinDef] = &[
        PinDef {
            name: "a",
            aliases: &["1", "p", "in", "left"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "b",
            aliases: &["2", "n", "out", "right"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const TWO_PIN_PN: &[PinDef] = &[
        PinDef {
            name: "p",
            aliases: &["+", "pos", "a", "1"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "n",
            aliases: &["-", "neg", "b", "2"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const TWO_PIN_AK: &[PinDef] = &[
        PinDef {
            name: "a",
            aliases: &["+", "anode", "p", "1", "in"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "k",
            aliases: &["-", "cathode", "c", "n", "2", "out"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const ONE_PIN_DOWN: &[PinDef] = &[PinDef {
        name: "p",
        aliases: &["1", "a", "in"],
        local: GridPoint::new(0, 0),
        dir: (0, -1),
    }];
    const ONE_PIN_UP: &[PinDef] = &[PinDef {
        name: "p",
        aliases: &["1", "a", "out"],
        local: GridPoint::new(0, 0),
        dir: (0, 1),
    }];
    const ONE_PIN_PORT: &[PinDef] = &[PinDef {
        name: "p",
        aliases: &["1", "a", "io"],
        local: GridPoint::new(0, 0),
        dir: (1, 0),
    }];
    const POT_PINS: &[PinDef] = &[
        PinDef {
            name: "a",
            aliases: &["1", "left"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "b",
            aliases: &["2", "right"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
        PinDef {
            name: "w",
            aliases: &["3", "wiper", "s"],
            local: GridPoint::new(0, -2),
            dir: (0, -1),
        },
    ];
    const XFMR_PINS: &[PinDef] = &[
        PinDef {
            name: "p1",
            aliases: &["1", "pri1"],
            local: GridPoint::new(-2, -2),
            dir: (-1, 0),
        },
        PinDef {
            name: "p2",
            aliases: &["2", "pri2"],
            local: GridPoint::new(-2, 2),
            dir: (-1, 0),
        },
        PinDef {
            name: "s1",
            aliases: &["3", "sec1"],
            local: GridPoint::new(2, -2),
            dir: (1, 0),
        },
        PinDef {
            name: "s2",
            aliases: &["4", "sec2"],
            local: GridPoint::new(2, 2),
            dir: (1, 0),
        },
    ];
    const BJT_PINS: &[PinDef] = &[
        PinDef {
            name: "b",
            aliases: &["1", "base"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "c",
            aliases: &["2", "col", "collector"],
            local: GridPoint::new(0, -2),
            dir: (0, -1),
        },
        PinDef {
            name: "e",
            aliases: &["3", "em", "emitter"],
            local: GridPoint::new(0, 2),
            dir: (0, 1),
        },
    ];
    const MOS_PINS: &[PinDef] = &[
        PinDef {
            name: "g",
            aliases: &["1", "gate"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "d",
            aliases: &["2", "drain"],
            local: GridPoint::new(0, -2),
            dir: (0, -1),
        },
        PinDef {
            name: "s",
            aliases: &["3", "src", "source"],
            local: GridPoint::new(0, 2),
            dir: (0, 1),
        },
    ];
    const OPAMP_PINS: &[PinDef] = &[
        PinDef {
            name: "in-",
            aliases: &["inn", "in_n", "-", "1"],
            local: GridPoint::new(-2, -1),
            dir: (-1, 0),
        },
        PinDef {
            name: "in+",
            aliases: &["inp", "in_p", "+", "2"],
            local: GridPoint::new(-2, 1),
            dir: (-1, 0),
        },
        PinDef {
            name: "out",
            aliases: &["o", "y", "3"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const GATE2_PINS: &[PinDef] = &[
        PinDef {
            name: "a",
            aliases: &["in1", "1"],
            local: GridPoint::new(-2, -1),
            dir: (-1, 0),
        },
        PinDef {
            name: "b",
            aliases: &["in2", "2"],
            local: GridPoint::new(-2, 1),
            dir: (-1, 0),
        },
        PinDef {
            name: "y",
            aliases: &["out", "o", "3"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const GATE1_PINS: &[PinDef] = &[
        PinDef {
            name: "a",
            aliases: &["in", "1"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "y",
            aliases: &["out", "o", "2"],
            local: GridPoint::new(2, 0),
            dir: (1, 0),
        },
    ];
    const SPDT_PINS: &[PinDef] = &[
        PinDef {
            name: "c",
            aliases: &["com", "1", "in"],
            local: GridPoint::new(-2, 0),
            dir: (-1, 0),
        },
        PinDef {
            name: "a",
            aliases: &["2", "out1", "nc"],
            local: GridPoint::new(2, -1),
            dir: (1, 0),
        },
        PinDef {
            name: "b",
            aliases: &["3", "out2", "no"],
            local: GridPoint::new(2, 1),
            dir: (1, 0),
        },
    ];
    const NO_PINS: &[PinDef] = &[];

    match kind {
        ComponentKind::Resistor
        | ComponentKind::Capacitor
        | ComponentKind::Inductor
        | ComponentKind::SwitchSpst
        | ComponentKind::SwitchNc
        | ComponentKind::PushButton
        | ComponentKind::PushButtonNc
        | ComponentKind::Relay
        | ComponentKind::TimerRelay
        | ComponentKind::TimerContactNo
        | ComponentKind::TimerContactNc
        | ComponentKind::Voltmeter
        | ComponentKind::Ammeter
        | ComponentKind::Lamp
        | ComponentKind::Bulb => TWO_PIN_AB,

        ComponentKind::PolarizedCapacitor
        | ComponentKind::DcVoltage
        | ComponentKind::VoltageSource
        | ComponentKind::AcSource
        | ComponentKind::CurrentSource => TWO_PIN_PN,

        ComponentKind::Diode | ComponentKind::Led | ComponentKind::ZenerDiode => TWO_PIN_AK,

        ComponentKind::Potentiometer => POT_PINS,
        ComponentKind::Transformer => XFMR_PINS,

        ComponentKind::Ground | ComponentKind::FrameGround => ONE_PIN_DOWN,
        ComponentKind::Vcc => ONE_PIN_UP,
        ComponentKind::Terminal => ONE_PIN_PORT,

        ComponentKind::NpnBjt | ComponentKind::PnpBjt => BJT_PINS,
        ComponentKind::Nmos | ComponentKind::Pmos => MOS_PINS,
        ComponentKind::OpAmp => OPAMP_PINS,

        ComponentKind::AndGate
        | ComponentKind::OrGate
        | ComponentKind::NandGate
        | ComponentKind::NorGate
        | ComponentKind::XorGate => GATE2_PINS,
        ComponentKind::NotGate => GATE1_PINS,

        ComponentKind::SwitchSpdt => SPDT_PINS,
        ComponentKind::TextLabel => NO_PINS,
    }
}

/// Local bounding box `(min_x, min_y, max_x, max_y)` in grid units for selection / hit-testing.
pub fn local_body_bounds(kind: ComponentKind, text_value: &str) -> (f32, f32, f32, f32) {
    match kind {
        ComponentKind::Ground | ComponentKind::FrameGround => (-0.8, -0.2, 0.8, 1.35),
        ComponentKind::Vcc => (-0.8, -1.35, 0.8, 0.2),
        ComponentKind::Terminal => (-0.5, -0.5, 0.5, 0.5),
        ComponentKind::Potentiometer => (-2.0, -2.0, 2.0, 0.65),
        ComponentKind::Transformer => (-2.0, -2.1, 2.0, 2.1),
        ComponentKind::NpnBjt
        | ComponentKind::PnpBjt
        | ComponentKind::Nmos
        | ComponentKind::Pmos => (-2.0, -2.0, 0.8, 2.0),
        ComponentKind::OpAmp => (-2.0, -1.75, 2.0, 1.75),
        ComponentKind::AndGate
        | ComponentKind::OrGate
        | ComponentKind::NandGate
        | ComponentKind::NorGate
        | ComponentKind::XorGate => (-2.0, -1.4, 2.0, 1.4),
        ComponentKind::SwitchSpdt => (-2.0, -1.3, 2.0, 1.3),
        ComponentKind::TextLabel => {
            let half_w = (text_value.chars().count().max(2) as f32 * 0.28).max(0.9);
            (-half_w, -0.55, half_w, 0.55)
        }
        _ => (-2.0, -0.95, 2.0, 0.95),
    }
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Primitive {
    Primitive::Path {
        commands: vec![PathCmd::MoveTo(x1, y1), PathCmd::LineTo(x2, y2)],
        fill: FillKind::None,
        stroke_scale: 1.0,
    }
}

fn line_scaled(x1: f32, y1: f32, x2: f32, y2: f32, stroke_scale: f32) -> Primitive {
    Primitive::Path {
        commands: vec![PathCmd::MoveTo(x1, y1), PathCmd::LineTo(x2, y2)],
        fill: FillKind::None,
        stroke_scale,
    }
}

fn polyline(pts: &[(f32, f32)], closed: bool, fill: FillKind, stroke_scale: f32) -> Primitive {
    let mut cmds = Vec::with_capacity(pts.len() + 1);
    if let Some(&(x0, y0)) = pts.first() {
        cmds.push(PathCmd::MoveTo(x0, y0));
        for &(x, y) in &pts[1..] {
            cmds.push(PathCmd::LineTo(x, y));
        }
        if closed {
            cmds.push(PathCmd::Close);
        }
    }
    Primitive::Path {
        commands: cmds,
        fill,
        stroke_scale,
    }
}

fn rect_prim(x0: f32, y0: f32, x1: f32, y1: f32, fill: FillKind) -> Primitive {
    polyline(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true, fill, 1.0)
}

/// Build local symbol primitives (before rotation/flip/translation) for `kind` under `standard`.
pub fn local_symbol_primitives(kind: ComponentKind, standard: SymbolStandard) -> Vec<Primitive> {
    let mut p = Vec::new();
    // Bezier magic constant for 90-degree circular arcs
    const K: f32 = 0.552_284_8;

    match kind {
        ComponentKind::Resistor => match standard {
            SymbolStandard::Jis => {
                p.push(line(-2.0, 0.0, -1.1, 0.0));
                p.push(line(1.1, 0.0, 2.0, 0.0));
                p.push(rect_prim(-1.1, -0.38, 1.1, 0.38, FillKind::Background));
            }
            SymbolStandard::Ansi => {
                p.push(polyline(
                    &[
                        (-2.0, 0.0),
                        (-1.2, 0.0),
                        (-1.0, -0.40),
                        (-0.6, 0.40),
                        (-0.2, -0.40),
                        (0.2, 0.40),
                        (0.6, -0.40),
                        (1.0, 0.40),
                        (1.2, 0.0),
                        (2.0, 0.0),
                    ],
                    false,
                    FillKind::None,
                    1.0,
                ));
            }
        },

        ComponentKind::Potentiometer => {
            p.extend(local_symbol_primitives(ComponentKind::Resistor, standard));
            let target_y = -0.40;
            p.push(line(0.0, -2.0, 0.0, target_y));
            p.push(polyline(
                &[(0.0, target_y), (-0.18, target_y - 0.32), (0.18, target_y - 0.32)],
                true,
                FillKind::Solid,
                0.8,
            ));
        }

        ComponentKind::Capacitor => {
            p.push(line(-2.0, 0.0, -0.22, 0.0));
            p.push(line(0.22, 0.0, 2.0, 0.0));
            p.push(line_scaled(-0.22, -0.75, -0.22, 0.75, 1.25));
            p.push(line_scaled(0.22, -0.75, 0.22, 0.75, 1.25));
        }

        ComponentKind::PolarizedCapacitor => {
            p.push(line(-2.0, 0.0, -0.22, 0.0));
            p.push(line_scaled(-0.22, -0.75, -0.22, 0.75, 1.25));
            match standard {
                SymbolStandard::Jis => {
                    p.push(line(0.28, 0.0, 2.0, 0.0));
                    p.push(rect_prim(0.14, -0.75, 0.34, 0.75, FillKind::Solid));
                }
                SymbolStandard::Ansi => {
                    p.push(line(0.18, 0.0, 2.0, 0.0));
                    p.push(Primitive::Path {
                        commands: vec![
                            PathCmd::MoveTo(0.42, -0.75),
                            PathCmd::CubicTo((0.12, -0.35), (0.12, 0.35), (0.42, 0.75)),
                        ],
                        fill: FillKind::None,
                        stroke_scale: 1.25,
                    });
                }
            }
        }

        ComponentKind::Inductor => {
            let mut cmds = vec![PathCmd::MoveTo(-2.0, 0.0), PathCmd::LineTo(-1.2, 0.0)];
            for i in 0..4 {
                let x0 = -1.2 + (i as f32) * 0.6;
                let xm = x0 + 0.3;
                let x1 = x0 + 0.6;
                let r = 0.38;
                cmds.push(PathCmd::CubicTo((x0, -r * K), (xm - 0.3 * K, -r), (xm, -r)));
                cmds.push(PathCmd::CubicTo((xm + 0.3 * K, -r), (x1, -r * K), (x1, 0.0)));
            }
            cmds.push(PathCmd::LineTo(2.0, 0.0));
            p.push(Primitive::Path {
                commands: cmds,
                fill: FillKind::None,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::Transformer => {
            // Primary coil on left
            let mut pri = vec![
                PathCmd::MoveTo(-2.0, -2.0),
                PathCmd::LineTo(-0.55, -2.0),
                PathCmd::LineTo(-0.55, -1.2),
            ];
            for i in 0..4 {
                let y0 = -1.2 + (i as f32) * 0.6;
                let ym = y0 + 0.3;
                let y1 = y0 + 0.6;
                let r = 0.32;
                pri.push(PathCmd::CubicTo(
                    (-0.55 + r * K, y0),
                    (-0.55 + r, ym - 0.3 * K),
                    (-0.55 + r, ym),
                ));
                pri.push(PathCmd::CubicTo(
                    (-0.55 + r, ym + 0.3 * K),
                    (-0.55 + r * K, y1),
                    (-0.55, y1),
                ));
            }
            pri.push(PathCmd::LineTo(-0.55, 2.0));
            pri.push(PathCmd::LineTo(-2.0, 2.0));
            p.push(Primitive::Path {
                commands: pri,
                fill: FillKind::None,
                stroke_scale: 1.0,
            });

            // Core lines
            p.push(line(-0.09, -1.2, -0.09, 1.2));
            p.push(line(0.09, -1.2, 0.09, 1.2));

            // Secondary coil on right
            let mut sec = vec![
                PathCmd::MoveTo(2.0, -2.0),
                PathCmd::LineTo(0.55, -2.0),
                PathCmd::LineTo(0.55, -1.2),
            ];
            for i in 0..4 {
                let y0 = -1.2 + (i as f32) * 0.6;
                let ym = y0 + 0.3;
                let y1 = y0 + 0.6;
                let r = 0.32;
                sec.push(PathCmd::CubicTo(
                    (0.55 - r * K, y0),
                    (0.55 - r, ym - 0.3 * K),
                    (0.55 - r, ym),
                ));
                sec.push(PathCmd::CubicTo(
                    (0.55 - r, ym + 0.3 * K),
                    (0.55 - r * K, y1),
                    (0.55, y1),
                ));
            }
            sec.push(PathCmd::LineTo(0.55, 2.0));
            sec.push(PathCmd::LineTo(2.0, 2.0));
            p.push(Primitive::Path {
                commands: sec,
                fill: FillKind::None,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::DcVoltage => {
            p.push(line(-2.0, 0.0, -0.20, 0.0));
            p.push(line(0.20, 0.0, 2.0, 0.0));
            // Long thin '+' bar at x = -0.20
            p.push(line_scaled(-0.20, -0.82, -0.20, 0.82, 1.1));
            // Short thick '-' bar at x = +0.20
            p.push(rect_prim(0.14, -0.42, 0.28, 0.42, FillKind::Solid));
        }

        ComponentKind::VoltageSource => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::AcSource => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::CurrentSource => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(line(-0.50, 0.0, 0.36, 0.0));
            p.push(polyline(
                &[(0.52, 0.0), (0.20, -0.20), (0.20, 0.20)],
                true,
                FillKind::Solid,
                0.8,
            ));
        }

        ComponentKind::Ground => {
            p.push(line(0.0, 0.0, 0.0, 0.65));
            p.push(line_scaled(-0.65, 0.65, 0.65, 0.65, 1.15));
            p.push(line_scaled(-0.42, 0.90, 0.42, 0.90, 1.15));
            p.push(line_scaled(-0.18, 1.15, 0.18, 1.15, 1.15));
        }

        ComponentKind::FrameGround => {
            p.push(line(0.0, 0.0, 0.0, 0.65));
            p.push(line_scaled(-0.55, 0.65, 0.55, 0.65, 1.15));
            p.push(line(-0.55, 0.65, -0.78, 1.05));
            p.push(line(0.0, 0.65, -0.23, 1.05));
            p.push(line(0.55, 0.65, 0.32, 1.05));
        }

        ComponentKind::Vcc => {
            p.push(line(0.0, 0.0, 0.0, -0.70));
            p.push(line_scaled(-0.55, -0.70, 0.55, -0.70, 1.25));
        }

        ComponentKind::Terminal => {
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.23,
                fill: FillKind::Background,
                stroke_scale: 1.1,
            });
        }

        ComponentKind::Diode => {
            p.push(line(-2.0, 0.0, -0.45, 0.0));
            p.push(line(0.45, 0.0, 2.0, 0.0));
            p.push(polyline(
                &[(-0.45, -0.48), (-0.45, 0.48), (0.45, 0.0)],
                true,
                FillKind::Background,
                1.0,
            ));
            p.push(line_scaled(0.45, -0.48, 0.45, 0.48, 1.15));
        }

        ComponentKind::Led => {
            p.extend(local_symbol_primitives(ComponentKind::Diode, standard));
            // Two small outgoing light arrows above-right
            for offset in [(-0.18f32, -0.58f32), (0.16f32, -0.58f32)] {
                let (sx, sy) = offset;
                let (ex, ey) = (sx + 0.36, sy - 0.36);
                p.push(line_scaled(sx, sy, ex, ey, 0.8));
                p.push(polyline(
                    &[(ex, ey), (ex - 0.22, ey + 0.06), (ex - 0.06, ey + 0.22)],
                    true,
                    FillKind::Solid,
                    0.6,
                ));
            }
        }

        ComponentKind::ZenerDiode => {
            p.push(line(-2.0, 0.0, -0.45, 0.0));
            p.push(line(0.45, 0.0, 2.0, 0.0));
            p.push(polyline(
                &[(-0.45, -0.48), (-0.45, 0.48), (0.45, 0.0)],
                true,
                FillKind::Background,
                1.0,
            ));
            p.push(polyline(
                &[
                    (0.25, -0.55),
                    (0.45, -0.48),
                    (0.45, 0.48),
                    (0.65, 0.55),
                ],
                false,
                FillKind::None,
                1.15,
            ));
        }

        ComponentKind::NpnBjt => {
            p.push(line(-2.0, 0.0, -0.65, 0.0));
            p.push(line_scaled(-0.65, -0.78, -0.65, 0.78, 1.55));
            p.push(polyline(
                &[(-0.65, -0.32), (0.0, -0.95), (0.0, -2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.65, 0.32), (0.0, 0.95), (0.0, 2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            // Outward emitter arrow near (0.0, 0.95)
            p.push(polyline(
                &[(-0.02, 0.93), (-0.40, 0.78), (-0.18, 0.55)],
                true,
                FillKind::Solid,
                0.7,
            ));
        }

        ComponentKind::PnpBjt => {
            p.push(line(-2.0, 0.0, -0.65, 0.0));
            p.push(line_scaled(-0.65, -0.78, -0.65, 0.78, 1.55));
            p.push(polyline(
                &[(-0.65, -0.32), (0.0, -0.95), (0.0, -2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.65, 0.32), (0.0, 0.95), (0.0, 2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            // Inward emitter arrow pointing toward base
            p.push(polyline(
                &[(-0.56, 0.40), (-0.18, 0.55), (-0.40, 0.78)],
                true,
                FillKind::Solid,
                0.7,
            ));
        }

        ComponentKind::Nmos => {
            p.push(line(-2.0, 0.0, -0.82, 0.0));
            p.push(line_scaled(-0.82, -0.72, -0.82, 0.72, 1.2));
            p.push(line_scaled(-0.52, -0.82, -0.52, 0.82, 1.35));
            p.push(polyline(
                &[(-0.52, -0.60), (0.0, -0.60), (0.0, -2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.52, 0.60), (0.0, 0.60), (0.0, 2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.52, 0.0), (0.0, 0.0), (0.0, 0.60)],
                false,
                FillKind::None,
                0.9,
            ));
            p.push(polyline(
                &[(-0.48, 0.0), (-0.16, -0.15), (-0.16, 0.15)],
                true,
                FillKind::Solid,
                0.7,
            ));
        }

        ComponentKind::Pmos => {
            p.push(line(-2.0, 0.0, -0.82, 0.0));
            p.push(line_scaled(-0.82, -0.72, -0.82, 0.72, 1.2));
            p.push(line_scaled(-0.52, -0.82, -0.52, 0.82, 1.35));
            p.push(polyline(
                &[(-0.52, -0.60), (0.0, -0.60), (0.0, -2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.52, 0.60), (0.0, 0.60), (0.0, 2.0)],
                false,
                FillKind::None,
                1.0,
            ));
            p.push(polyline(
                &[(-0.52, 0.0), (0.0, 0.0), (0.0, -0.60)],
                false,
                FillKind::None,
                0.9,
            ));
            p.push(polyline(
                &[(-0.06, 0.0), (-0.38, -0.15), (-0.38, 0.15)],
                true,
                FillKind::Solid,
                0.7,
            ));
        }

        ComponentKind::OpAmp => {
            p.push(line(-2.0, -1.0, -1.25, -1.0));
            p.push(line(-2.0, 1.0, -1.25, 1.0));
            p.push(line(1.35, 0.0, 2.0, 0.0));
            p.push(polyline(
                &[(-1.25, -1.65), (-1.25, 1.65), (1.35, 0.0)],
                true,
                FillKind::Background,
                1.0,
            ));
        }

        ComponentKind::AndGate | ComponentKind::NandGate => {
            let is_nand = kind == ComponentKind::NandGate;
            let right_x = if is_nand { 1.05 } else { 1.25 };
            p.push(line(-2.0, -1.0, -1.25, -1.0));
            p.push(line(-2.0, 1.0, -1.25, 1.0));
            let r = 1.25f32;
            let cx = right_x - r;
            p.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(-1.25, -1.25),
                    PathCmd::LineTo(cx, -1.25),
                    PathCmd::CubicTo((cx + r * K, -1.25), (right_x, -1.25 * K), (right_x, 0.0)),
                    PathCmd::CubicTo((right_x, 1.25 * K), (cx + r * K, 1.25), (cx, 1.25)),
                    PathCmd::LineTo(-1.25, 1.25),
                    PathCmd::Close,
                ],
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            if is_nand {
                p.push(line(1.45, 0.0, 2.0, 0.0));
                p.push(Primitive::Circle {
                    center: (1.25, 0.0),
                    radius: 0.20,
                    fill: FillKind::Background,
                    stroke_scale: 1.0,
                });
            } else {
                p.push(line(1.25, 0.0, 2.0, 0.0));
            }
        }

        ComponentKind::OrGate | ComponentKind::NorGate | ComponentKind::XorGate => {
            let has_bubble = kind == ComponentKind::NorGate;
            let is_xor = kind == ComponentKind::XorGate;
            let body_left = if is_xor { -1.05 } else { -1.25 };
            let tip_x = if has_bubble { 1.08 } else { 1.30 };

            // Input leads meet curved back
            let in_touch = body_left + 0.22;
            p.push(line(-2.0, -1.0, in_touch, -1.0));
            p.push(line(-2.0, 1.0, in_touch, 1.0));

            p.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(body_left, -1.25),
                    PathCmd::CubicTo((-0.15, -1.25), (0.65, -0.85), (tip_x, 0.0)),
                    PathCmd::CubicTo((0.65, 0.85), (-0.15, 1.25), (body_left, 1.25)),
                    PathCmd::CubicTo((body_left + 0.42, 0.55), (body_left + 0.42, -0.55), (body_left, -1.25)),
                    PathCmd::Close,
                ],
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });

            if is_xor {
                p.push(Primitive::Path {
                    commands: vec![
                        PathCmd::MoveTo(-1.35, -1.25),
                        PathCmd::CubicTo((-0.93, -0.55), (-0.93, 0.55), (-1.35, 1.25)),
                    ],
                    fill: FillKind::None,
                    stroke_scale: 1.0,
                });
            }

            if has_bubble {
                p.push(line(1.48, 0.0, 2.0, 0.0));
                p.push(Primitive::Circle {
                    center: (1.28, 0.0),
                    radius: 0.20,
                    fill: FillKind::Background,
                    stroke_scale: 1.0,
                });
            } else {
                p.push(line(tip_x, 0.0, 2.0, 0.0));
            }
        }

        ComponentKind::NotGate => {
            p.push(line(-2.0, 0.0, -0.95, 0.0));
            p.push(line(1.25, 0.0, 2.0, 0.0));
            p.push(polyline(
                &[(-0.95, -0.95), (-0.95, 0.95), (0.85, 0.0)],
                true,
                FillKind::Background,
                1.0,
            ));
            p.push(Primitive::Circle {
                center: (1.05, 0.0),
                radius: 0.20,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::SwitchSpst => {
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            p.push(line(-0.56, -0.08, 0.65, -0.72));
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::SwitchNc => {
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            // Fixed contact vertical catch bar at right terminal
            p.push(line(0.70, 0.0, 0.70, -0.56));
            // Closed movable blade resting against the fixed catch bar
            p.push(line(-0.56, -0.04, 0.90, -0.44));
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::SwitchSpdt => {
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, -1.0, 2.0, -1.0));
            p.push(line(0.86, 1.0, 2.0, 1.0));
            p.push(line(-0.55, -0.06, 0.58, -0.88));
            for c in [(-0.70, 0.0), (0.70, -1.0), (0.70, 1.0)] {
                p.push(Primitive::Circle {
                    center: c,
                    radius: 0.16,
                    fill: FillKind::Background,
                    stroke_scale: 1.0,
                });
            }
        }

        ComponentKind::PushButton => {
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            p.push(line(-0.82, -0.42, 0.82, -0.42));
            p.push(line(0.0, -0.42, 0.0, -0.84));
            p.push(line(-0.34, -0.84, 0.34, -0.84));
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::PushButtonNc => {
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            // Closed bridge resting below both terminals
            p.push(line(-0.82, 0.19, 0.82, 0.19));
            // Actuator stem rising upward (pressing breaks the contact)
            p.push(line(0.0, 0.19, 0.0, -0.78));
            p.push(line(-0.34, -0.78, 0.34, -0.78));
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::Relay => match standard {
            SymbolStandard::Jis => {
                // JIS C 0617 / IEC operating coil rectangle
                p.push(line(-2.0, 0.0, -0.94, 0.0));
                p.push(line(0.94, 0.0, 2.0, 0.0));
                p.push(rect_prim(-0.94, -0.58, 0.94, 0.58, FillKind::Background));
            }
            SymbolStandard::Ansi => {
                // Traditional Japanese sequence diagram circular relay coil
                p.push(line(-2.0, 0.0, -0.82, 0.0));
                p.push(line(0.82, 0.0, 2.0, 0.0));
                p.push(Primitive::Circle {
                    center: (0.0, 0.0),
                    radius: 0.82,
                    fill: FillKind::Background,
                    stroke_scale: 1.0,
                });
            }
        },

        ComponentKind::TimerRelay => match standard {
            SymbolStandard::Jis => {
                // JIS C 0617 / IEC on-delay timer coil: rectangle + left 'X' delay block
                p.push(line(-2.0, 0.0, -1.06, 0.0));
                p.push(line(1.06, 0.0, 2.0, 0.0));
                p.push(rect_prim(-1.06, -0.58, 1.06, 0.58, FillKind::Background));
                p.push(line(-0.36, -0.58, -0.36, 0.58));
                p.push(line_scaled(-1.06, -0.58, -0.36, 0.58, 0.85));
                p.push(line_scaled(-1.06, 0.58, -0.36, -0.58, 0.85));
            }
            SymbolStandard::Ansi => {
                // Traditional circular timer coil with lower chord marker
                p.push(line(-2.0, 0.0, -0.85, 0.0));
                p.push(line(0.85, 0.0, 2.0, 0.0));
                p.push(Primitive::Circle {
                    center: (0.0, 0.0),
                    radius: 0.85,
                    fill: FillKind::Background,
                    stroke_scale: 1.0,
                });
                p.push(line_scaled(-0.64, 0.50, 0.64, 0.50, 0.85));
            }
        },

        ComponentKind::TimerContactNo => {
            // On-delay timed make contact (限時動作a接点) with JIS parachute arc
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            p.push(line(-0.56, -0.08, 0.65, -0.72));
            p.push(line_scaled(0.05, -0.40, 0.05, 0.28, 0.85));
            p.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(-0.35, 0.10),
                    PathCmd::CubicTo((-0.18, 0.36), (0.28, 0.36), (0.45, 0.10)),
                ],
                fill: FillKind::None,
                stroke_scale: 0.9,
            });
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::TimerContactNc => {
            // On-delay timed break contact (限時動作b接点) with JIS parachute arc
            p.push(line(-2.0, 0.0, -0.86, 0.0));
            p.push(line(0.86, 0.0, 2.0, 0.0));
            p.push(line(0.70, 0.0, 0.70, -0.56));
            p.push(line(-0.56, -0.04, 0.90, -0.44));
            p.push(line_scaled(0.05, -0.21, 0.05, 0.40, 0.85));
            p.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(-0.35, 0.22),
                    PathCmd::CubicTo((-0.18, 0.48), (0.28, 0.48), (0.45, 0.22)),
                ],
                fill: FillKind::None,
                stroke_scale: 0.9,
            });
            p.push(Primitive::Circle {
                center: (-0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Circle {
                center: (0.70, 0.0),
                radius: 0.16,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
        }

        ComponentKind::Voltmeter => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Text {
                pos: (0.0, 0.0),
                text: "V".to_string(),
                size_scale: 0.82,
                anchor: TextAnchor::Center,
                bold: true,
                is_secondary: false,
            });
        }

        ComponentKind::Ammeter => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Text {
                pos: (0.0, 0.0),
                text: "A".to_string(),
                size_scale: 0.82,
                anchor: TextAnchor::Center,
                bold: true,
                is_secondary: false,
            });
        }

        ComponentKind::Lamp => {
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            let d = 0.85 * 0.707_106_77;
            p.push(line(-d, -d, d, d));
            p.push(line(-d, d, d, -d));
        }

        ComponentKind::Bulb => {
            // Miniature incandescent light bulb (豆電球) with glowing filament loop inside globe
            p.push(line(-2.0, 0.0, -0.85, 0.0));
            p.push(line(0.85, 0.0, 2.0, 0.0));
            p.push(Primitive::Circle {
                center: (0.0, 0.0),
                radius: 0.85,
                fill: FillKind::Background,
                stroke_scale: 1.0,
            });
            p.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(-0.85, 0.0),
                    PathCmd::LineTo(-0.40, 0.0),
                    PathCmd::CubicTo((-0.40, -0.58), (0.40, -0.58), (0.40, 0.0)),
                    PathCmd::LineTo(0.85, 0.0),
                ],
                fill: FillKind::None,
                stroke_scale: 0.95,
            });
        }

        ComponentKind::TextLabel => {}
    }

    p
}

/// Transform a component's symbol + upright designator/value labels into world grid coordinates.
pub fn component_world_primitives(comp: &Component, standard: SymbolStandard) -> Vec<Primitive> {
    let cx = comp.pos.x as f32;
    let cy = comp.pos.y as f32;
    let xform = |lx: f32, ly: f32| -> (f32, f32) {
        let (rx, ry) = comp.rotation.transform_f32(comp.flip, lx, ly);
        (cx + rx, cy + ry)
    };

    let mut out: Vec<Primitive> = Vec::new();

    // When a component is placed at a 45° diagonal orientation, its symbol body stays at true
    // crisp Euclidean scale while each non-origin pin's lead smoothly extends to the √2-scaled
    // integer grid pin vertex (e.g., (±2, ±2) for diamond bridges).
    if comp.rotation.is_diagonal() {
        for pin in pin_defs(comp.kind) {
            if pin.local.x != 0 || pin.local.y != 0 {
                let (ex, ey) = xform(pin.local.x as f32, pin.local.y as f32);
                let (gx, gy) = comp
                    .rotation
                    .transform_i32(comp.flip, pin.local.x, pin.local.y);
                out.push(line(ex, ey, cx + gx as f32, cy + gy as f32));
            }
        }
    }

    out.extend(
        local_symbol_primitives(comp.kind, standard)
            .into_iter()
            .map(|prim| match prim {
                Primitive::Path {
                    commands,
                    fill,
                    stroke_scale,
                } => Primitive::Path {
                    commands: commands.into_iter().map(|c| c.transform(xform)).collect(),
                    fill,
                    stroke_scale,
                },
                Primitive::Circle {
                    center,
                    radius,
                    fill,
                    stroke_scale,
                } => Primitive::Circle {
                    center: xform(center.0, center.1),
                    radius,
                    fill,
                    stroke_scale,
                },
                Primitive::Text {
                    pos,
                    text,
                    size_scale,
                    anchor,
                    bold,
                    is_secondary,
                } => Primitive::Text {
                    pos: xform(pos.0, pos.1),
                    text,
                    size_scale,
                    anchor,
                    bold,
                    is_secondary,
                },
            }),
    );

    // Add orientation-invariant upright inner marks (`~` sine wave, `+` / `−` polarity signs)
    // so they never tilt sideways or upside-down when the component is rotated or flipped.
    match comp.kind {
        ComponentKind::AcSource => {
            out.push(Primitive::Path {
                commands: vec![
                    PathCmd::MoveTo(cx - 0.52, cy),
                    PathCmd::CubicTo((cx - 0.34, cy - 0.52), (cx - 0.18, cy - 0.52), (cx, cy)),
                    PathCmd::CubicTo((cx + 0.18, cy + 0.52), (cx + 0.34, cy + 0.52), (cx + 0.52, cy)),
                ],
                fill: FillKind::None,
                stroke_scale: 0.95,
            });
        }
        ComponentKind::VoltageSource => {
            let (px, py) = xform(-0.42, 0.0);
            let (nx, ny) = xform(0.42, 0.0);
            // Upright '+' at p terminal side
            out.push(line_scaled(px - 0.14, py, px + 0.14, py, 0.9));
            out.push(line_scaled(px, py - 0.14, px, py + 0.14, 0.9));
            // Upright '−' at n terminal side
            out.push(line_scaled(nx - 0.14, ny, nx + 0.14, ny, 0.9));
        }
        ComponentKind::OpAmp => {
            let (nx, ny) = xform(-0.86, -1.0);
            let (px, py) = xform(-0.86, 1.0);
            // Upright '−' at in- side
            out.push(line_scaled(nx - 0.16, ny, nx + 0.16, ny, 0.9));
            // Upright '+' at in+ side
            out.push(line_scaled(px - 0.16, py, px + 0.16, py, 0.9));
            out.push(line_scaled(px, py - 0.16, px, py + 0.16, 0.9));
        }
        ComponentKind::PolarizedCapacitor => {
            let (px, py) = xform(-0.50, -0.52);
            // Upright '+' polarity mark
            out.push(line_scaled(px - 0.12, py, px + 0.12, py, 0.85));
            out.push(line_scaled(px, py - 0.12, px, py + 0.12, 0.85));
        }
        ComponentKind::Relay => {
            let inner = if comp.show_label
                && !comp.label.is_empty()
                && comp.label.chars().count() <= 4
            {
                comp.label.clone()
            } else {
                "RY".to_string()
            };
            out.push(Primitive::Text {
                pos: (cx, cy),
                text: inner,
                size_scale: 0.72,
                anchor: TextAnchor::Center,
                bold: true,
                is_secondary: false,
            });
        }
        ComponentKind::TimerRelay => {
            let inner = if comp.show_label
                && !comp.label.is_empty()
                && comp.label.chars().count() <= 4
            {
                comp.label.clone()
            } else {
                "T".to_string()
            };
            let pos = match standard {
                SymbolStandard::Jis => xform(0.35, 0.0),
                SymbolStandard::Ansi => (cx, cy - 0.08),
            };
            out.push(Primitive::Text {
                pos,
                text: inner,
                size_scale: 0.70,
                anchor: TextAnchor::Center,
                bold: true,
                is_secondary: false,
            });
        }
        _ => {}
    }

    // Add upright component labels & values positioned neatly around the transformed body
    match comp.kind {
        ComponentKind::TextLabel => {
            let txt = if !comp.value.is_empty() {
                comp.value.clone()
            } else {
                comp.label.clone()
            };
            if !txt.is_empty() {
                out.push(Primitive::Text {
                    pos: (cx, cy),
                    text: txt,
                    size_scale: 0.78,
                    anchor: TextAnchor::Center,
                    bold: false,
                    is_secondary: false,
                });
            }
        }
        ComponentKind::Ground | ComponentKind::FrameGround => {
            if comp.show_label && !comp.label.is_empty() {
                let (tx, ty) = xform(0.0, 1.55);
                out.push(Primitive::Text {
                    pos: (tx, ty),
                    text: comp.label.clone(),
                    size_scale: 0.65,
                    anchor: TextAnchor::Center,
                    bold: false,
                    is_secondary: true,
                });
            }
        }
        ComponentKind::Vcc => {
            let txt = if !comp.value.is_empty() {
                comp.value.clone()
            } else {
                comp.label.clone()
            };
            if !txt.is_empty() {
                let (tx, ty) = xform(0.0, -1.18);
                out.push(Primitive::Text {
                    pos: (tx, ty),
                    text: txt,
                    size_scale: 0.68,
                    anchor: TextAnchor::Center,
                    bold: true,
                    is_secondary: false,
                });
            }
        }
        ComponentKind::Terminal => {
            let txt = if !comp.value.is_empty() {
                comp.value.clone()
            } else {
                comp.label.clone()
            };
            if !txt.is_empty() {
                let (dx, dy) = comp.rotation.transform_i32(comp.flip, -1, 0);
                if dx < 0 {
                    out.push(Primitive::Text {
                        pos: (cx - 0.50, cy),
                        text: txt,
                        size_scale: 0.72,
                        anchor: TextAnchor::Right,
                        bold: false,
                        is_secondary: false,
                    });
                } else if dx > 0 {
                    out.push(Primitive::Text {
                        pos: (cx + 0.50, cy),
                        text: txt,
                        size_scale: 0.72,
                        anchor: TextAnchor::Left,
                        bold: false,
                        is_secondary: false,
                    });
                } else {
                    out.push(Primitive::Text {
                        pos: (cx, cy + (dy as f32) * 0.72),
                        text: txt,
                        size_scale: 0.72,
                        anchor: TextAnchor::Center,
                        bold: false,
                        is_secondary: false,
                    });
                }
            }
        }
        _ => {
            let label_drawn_inside = matches!(
                comp.kind,
                ComponentKind::Relay | ComponentKind::TimerRelay
            ) && comp.show_label
                && !comp.label.is_empty()
                && comp.label.chars().count() <= 4;
            let show_lbl = comp.show_label && !comp.label.is_empty() && !label_drawn_inside;
            let show_val = !comp.value.is_empty();
            if show_lbl || show_val {
                let is_diagonal = comp.rotation.is_diagonal();
                let is_vertical = matches!(
                    comp.rotation,
                    crate::model::Rotation::R90 | crate::model::Rotation::R270
                );
                let clearance = match comp.kind {
                    ComponentKind::OpAmp => 1.45,
                    ComponentKind::AndGate
                    | ComponentKind::OrGate
                    | ComponentKind::NandGate
                    | ComponentKind::NorGate
                    | ComponentKind::XorGate => 1.45,
                    ComponentKind::Transformer => 1.55,
                    ComponentKind::VoltageSource
                    | ComponentKind::AcSource
                    | ComponentKind::CurrentSource
                    | ComponentKind::Voltmeter
                    | ComponentKind::Ammeter
                    | ComponentKind::Lamp
                    | ComponentKind::Bulb
                    | ComponentKind::Relay
                    | ComponentKind::TimerRelay
                    | ComponentKind::PushButton
                    | ComponentKind::PushButtonNc => 1.30,
                    ComponentKind::DcVoltage
                    | ComponentKind::Capacitor
                    | ComponentKind::PolarizedCapacitor
                    | ComponentKind::TimerContactNo
                    | ComponentKind::TimerContactNc => 1.18,
                    ComponentKind::SwitchSpst | ComponentKind::SwitchNc => 1.08,
                    _ => 0.92,
                };

                if is_diagonal {
                    // Place upright labels neatly outside the perpendicular normal of the diagonal body
                    let (nx, ny) = comp.rotation.transform_f32(comp.flip, 0.0, -1.0);
                    let dist = clearance + 0.14;
                    let tx = cx + nx * dist;
                    let ty = cy + ny * dist;
                    let anchor = if nx >= 0.0 {
                        TextAnchor::Left
                    } else {
                        TextAnchor::Right
                    };
                    if show_lbl && show_val {
                        out.push(Primitive::Text {
                            pos: (tx, ty - 0.34),
                            text: comp.label.clone(),
                            size_scale: 0.68,
                            anchor,
                            bold: true,
                            is_secondary: false,
                        });
                        out.push(Primitive::Text {
                            pos: (tx, ty + 0.34),
                            text: comp.value.clone(),
                            size_scale: 0.65,
                            anchor,
                            bold: false,
                            is_secondary: true,
                        });
                    } else {
                        let single = if show_lbl { &comp.label } else { &comp.value };
                        out.push(Primitive::Text {
                            pos: (tx, ty),
                            text: single.clone(),
                            size_scale: 0.68,
                            anchor,
                            bold: show_lbl,
                            is_secondary: !show_lbl,
                        });
                    }
                } else if is_vertical {
                    // Place text neatly to the right of vertical components
                    let tx = cx + clearance;
                    if show_lbl && show_val {
                        out.push(Primitive::Text {
                            pos: (tx, cy - 0.36),
                            text: comp.label.clone(),
                            size_scale: 0.68,
                            anchor: TextAnchor::Left,
                            bold: true,
                            is_secondary: false,
                        });
                        out.push(Primitive::Text {
                            pos: (tx, cy + 0.36),
                            text: comp.value.clone(),
                            size_scale: 0.65,
                            anchor: TextAnchor::Left,
                            bold: false,
                            is_secondary: true,
                        });
                    } else {
                        let single = if show_lbl { &comp.label } else { &comp.value };
                        out.push(Primitive::Text {
                            pos: (tx, cy),
                            text: single.clone(),
                            size_scale: 0.68,
                            anchor: TextAnchor::Left,
                            bold: show_lbl,
                            is_secondary: !show_lbl,
                        });
                    }
                } else {
                    // Horizontal orientation: place label above (or below for Potentiometer where wiper is above!)
                    let pot_offset = comp.kind == ComponentKind::Potentiometer && !comp.flip;
                    if pot_offset {
                        let combined = match (show_lbl, show_val) {
                            (true, true) => format!("{} ({})", comp.label, comp.value),
                            (true, false) => comp.label.clone(),
                            (false, true) => comp.value.clone(),
                            (false, false) => String::new(),
                        };
                        out.push(Primitive::Text {
                            pos: (cx, cy + 0.92),
                            text: combined,
                            size_scale: 0.66,
                            anchor: TextAnchor::Center,
                            bold: false,
                            is_secondary: false,
                        });
                    } else if matches!(
                        comp.kind,
                        ComponentKind::NpnBjt
                            | ComponentKind::PnpBjt
                            | ComponentKind::Nmos
                            | ComponentKind::Pmos
                    ) {
                        // Transistors have leads top & bottom (x=0, y=±2) and left (x=-2, y=0): place text to the right!
                        let tx = cx + 0.55;
                        if show_lbl && show_val {
                            out.push(Primitive::Text {
                                pos: (tx, cy - 0.34),
                                text: comp.label.clone(),
                                size_scale: 0.68,
                                anchor: TextAnchor::Left,
                                bold: true,
                                is_secondary: false,
                            });
                            out.push(Primitive::Text {
                                pos: (tx, cy + 0.34),
                                text: comp.value.clone(),
                                size_scale: 0.65,
                                anchor: TextAnchor::Left,
                                bold: false,
                                is_secondary: true,
                            });
                        } else {
                            let single = if show_lbl { &comp.label } else { &comp.value };
                            out.push(Primitive::Text {
                                pos: (tx, cy),
                                text: single.clone(),
                                size_scale: 0.68,
                                anchor: TextAnchor::Left,
                                bold: show_lbl,
                                is_secondary: !show_lbl,
                            });
                        }
                    } else {
                        if show_lbl {
                            out.push(Primitive::Text {
                                pos: (cx, cy - clearance),
                                text: comp.label.clone(),
                                size_scale: 0.68,
                                anchor: TextAnchor::Center,
                                bold: true,
                                is_secondary: false,
                            });
                        }
                        if show_val {
                            let vy = if show_lbl {
                                cy + clearance
                            } else {
                                cy - clearance
                            };
                            out.push(Primitive::Text {
                                pos: (cx, vy),
                                text: comp.value.clone(),
                                size_scale: 0.65,
                                anchor: TextAnchor::Center,
                                bold: false,
                                is_secondary: true,
                            });
                        }
                    }
                }
            }
        }
    }

    out
}
