use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

/// Base grid spacing in logical pixels at 100% zoom.
pub const GRID_PIXELS: f32 = 20.0;

/// Integer grid coordinate. Every component origin, pin, and orthogonal wire vertex lies on the grid.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GridPoint {
    pub x: i32,
    pub y: i32,
}

impl GridPoint {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }

    pub fn manhattan_dist(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
}

/// Clockwise rotation in 45-degree increments (screen coordinates: +x right, +y down).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rotation {
    #[default]
    R0,
    R45,
    R90,
    R135,
    R180,
    R225,
    R270,
    R315,
}

impl Rotation {
    pub fn degrees(self) -> i32 {
        match self {
            Self::R0 => 0,
            Self::R45 => 45,
            Self::R90 => 90,
            Self::R135 => 135,
            Self::R180 => 180,
            Self::R225 => 225,
            Self::R270 => 270,
            Self::R315 => 315,
        }
    }

    pub fn is_diagonal(self) -> bool {
        matches!(self, Self::R45 | Self::R135 | Self::R225 | Self::R315)
    }

    pub fn from_degrees(deg: i32) -> Self {
        match deg.rem_euclid(360) {
            45 => Self::R45,
            90 => Self::R90,
            135 => Self::R135,
            180 => Self::R180,
            225 => Self::R225,
            270 => Self::R270,
            315 => Self::R315,
            _ => Self::R0,
        }
    }

    /// Rotate 90° clockwise.
    pub fn rotate_cw(self) -> Self {
        match self {
            Self::R0 => Self::R90,
            Self::R45 => Self::R135,
            Self::R90 => Self::R180,
            Self::R135 => Self::R225,
            Self::R180 => Self::R270,
            Self::R225 => Self::R315,
            Self::R270 => Self::R0,
            Self::R315 => Self::R45,
        }
    }

    /// Rotate 90° counter-clockwise.
    pub fn rotate_ccw(self) -> Self {
        match self {
            Self::R0 => Self::R270,
            Self::R45 => Self::R315,
            Self::R90 => Self::R0,
            Self::R135 => Self::R45,
            Self::R180 => Self::R90,
            Self::R225 => Self::R135,
            Self::R270 => Self::R180,
            Self::R315 => Self::R225,
        }
    }

    /// Rotate 45° clockwise.
    pub fn rotate_cw_45(self) -> Self {
        match self {
            Self::R0 => Self::R45,
            Self::R45 => Self::R90,
            Self::R90 => Self::R135,
            Self::R135 => Self::R180,
            Self::R180 => Self::R225,
            Self::R225 => Self::R270,
            Self::R270 => Self::R315,
            Self::R315 => Self::R0,
        }
    }

    /// Rotate 45° counter-clockwise.
    pub fn rotate_ccw_45(self) -> Self {
        match self {
            Self::R0 => Self::R315,
            Self::R45 => Self::R0,
            Self::R90 => Self::R45,
            Self::R135 => Self::R90,
            Self::R180 => Self::R135,
            Self::R225 => Self::R180,
            Self::R270 => Self::R225,
            Self::R315 => Self::R270,
        }
    }

    /// Transform integer local coordinates `(dx, dy)` applying vertical mirror `flip` first,
    /// then clockwise rotation.
    ///
    /// For 45° diagonal angles, integer pin coordinates are mapped onto the √2-scaled integer
    /// diagonal lattice (e.g., `(±2, 0)` -> `(±2, ±2)`) so every diagonal component's pins snap
    /// cleanly to integer grid vertices (such as diamond Wheatstone / diode bridge corners).
    pub fn transform_i32(self, flip: bool, dx: i32, dy: i32) -> (i32, i32) {
        let dy = if flip { -dy } else { dy };
        match self {
            Self::R0 => (dx, dy),
            Self::R45 => (dx - dy, dx + dy),
            Self::R90 => (-dy, dx),
            Self::R135 => (-dx - dy, dx - dy),
            Self::R180 => (-dx, -dy),
            Self::R225 => (-dx + dy, -dx - dy),
            Self::R270 => (dy, -dx),
            Self::R315 => (dx + dy, -dx + dy),
        }
    }

    /// Transform floating-point local coordinates `(dx, dy)` in grid units using exact Euclidean rotation.
    pub fn transform_f32(self, flip: bool, dx: f32, dy: f32) -> (f32, f32) {
        let dy = if flip { -dy } else { dy };
        const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
        match self {
            Self::R0 => (dx, dy),
            Self::R45 => ((dx - dy) * S, (dx + dy) * S),
            Self::R90 => (-dy, dx),
            Self::R135 => ((-dx - dy) * S, (dx - dy) * S),
            Self::R180 => (-dx, -dy),
            Self::R225 => ((-dx + dy) * S, (-dx - dy) * S),
            Self::R270 => (dy, -dx),
            Self::R315 => ((dx + dy) * S, (-dx + dy) * S),
        }
    }
}

/// Circuit schematic symbol standard.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SymbolStandard {
    /// 新JIS (JIS C 0617) / IEC 60617 — 長方形の抵抗記号など
    #[default]
    Jis,
    /// 旧JIS / ANSI / IEEE — ギザギザの抵抗記号など
    Ansi,
}

impl SymbolStandard {
    pub fn toggle(self) -> Self {
        match self {
            Self::Jis => Self::Ansi,
            Self::Ansi => Self::Jis,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Jis => "新JIS / IEC",
            Self::Ansi => "旧JIS / ANSI",
        }
    }

    pub fn dsl_keyword(self) -> &'static str {
        match self {
            Self::Jis => "jis",
            Self::Ansi => "ansi",
        }
    }
}

/// Palette category for grouping circuit components in the UI.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ComponentCategory {
    Passive,
    Sources,
    Semiconductors,
    Logic,
    Sequence,
    SwitchesMeters,
}

impl ComponentCategory {
    pub const ALL: &'static [ComponentCategory] = &[
        Self::Passive,
        Self::Sources,
        Self::Semiconductors,
        Self::Logic,
        Self::Sequence,
        Self::SwitchesMeters,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Passive => "受動素子",
            Self::Sources => "電源・接地・端子",
            Self::Semiconductors => "半導体・オペアンプ",
            Self::Logic => "論理ゲート",
            Self::Sequence => "シーケンス制御・接点",
            Self::SwitchesMeters => "計器・電球・注釈",
        }
    }
}

/// All supported schematic symbol kinds.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComponentKind {
    // Passive
    Resistor,
    Potentiometer,
    Capacitor,
    PolarizedCapacitor,
    Inductor,
    Transformer,
    // Sources & Grounds
    DcVoltage,
    VoltageSource,
    AcSource,
    CurrentSource,
    Ground,
    FrameGround,
    Vcc,
    Terminal,
    // Semiconductors & Analog
    Diode,
    Led,
    ZenerDiode,
    NpnBjt,
    PnpBjt,
    Nmos,
    Pmos,
    OpAmp,
    // Logic Gates
    AndGate,
    OrGate,
    NotGate,
    NandGate,
    NorGate,
    XorGate,
    // Sequence Control & Switches
    SwitchSpst,
    SwitchNc,
    SwitchSpdt,
    PushButton,
    PushButtonNc,
    Relay,
    TimerRelay,
    TimerContactNo,
    TimerContactNc,
    // Meters, Bulbs & Misc
    Voltmeter,
    Ammeter,
    Lamp,
    Bulb,
    TextLabel,
}

impl ComponentKind {
    pub const ALL: &'static [ComponentKind] = &[
        // Passive
        Self::Resistor,
        Self::Potentiometer,
        Self::Capacitor,
        Self::PolarizedCapacitor,
        Self::Inductor,
        Self::Transformer,
        // Sources
        Self::DcVoltage,
        Self::VoltageSource,
        Self::AcSource,
        Self::CurrentSource,
        Self::Ground,
        Self::FrameGround,
        Self::Vcc,
        Self::Terminal,
        // Semiconductors
        Self::Diode,
        Self::Led,
        Self::ZenerDiode,
        Self::NpnBjt,
        Self::PnpBjt,
        Self::Nmos,
        Self::Pmos,
        Self::OpAmp,
        // Logic
        Self::AndGate,
        Self::OrGate,
        Self::NotGate,
        Self::NandGate,
        Self::NorGate,
        Self::XorGate,
        // Sequence Control & Switches
        Self::SwitchSpst,
        Self::SwitchNc,
        Self::SwitchSpdt,
        Self::PushButton,
        Self::PushButtonNc,
        Self::Relay,
        Self::TimerRelay,
        Self::TimerContactNo,
        Self::TimerContactNc,
        // Meters, Bulbs & Misc
        Self::Voltmeter,
        Self::Ammeter,
        Self::Lamp,
        Self::Bulb,
        Self::TextLabel,
    ];

    pub fn category(self) -> ComponentCategory {
        match self {
            Self::Resistor
            | Self::Potentiometer
            | Self::Capacitor
            | Self::PolarizedCapacitor
            | Self::Inductor
            | Self::Transformer => ComponentCategory::Passive,

            Self::DcVoltage
            | Self::VoltageSource
            | Self::AcSource
            | Self::CurrentSource
            | Self::Ground
            | Self::FrameGround
            | Self::Vcc
            | Self::Terminal => ComponentCategory::Sources,

            Self::Diode
            | Self::Led
            | Self::ZenerDiode
            | Self::NpnBjt
            | Self::PnpBjt
            | Self::Nmos
            | Self::Pmos
            | Self::OpAmp => ComponentCategory::Semiconductors,

            Self::AndGate
            | Self::OrGate
            | Self::NotGate
            | Self::NandGate
            | Self::NorGate
            | Self::XorGate => ComponentCategory::Logic,

            Self::SwitchSpst
            | Self::SwitchNc
            | Self::SwitchSpdt
            | Self::PushButton
            | Self::PushButtonNc
            | Self::Relay
            | Self::TimerRelay
            | Self::TimerContactNo
            | Self::TimerContactNc => ComponentCategory::Sequence,

            Self::Voltmeter
            | Self::Ammeter
            | Self::Lamp
            | Self::Bulb
            | Self::TextLabel => ComponentCategory::SwitchesMeters,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Resistor => "抵抗 (R)",
            Self::Potentiometer => "可変抵抗 (VR)",
            Self::Capacitor => "コンデンサ (C)",
            Self::PolarizedCapacitor => "電解コンデンサ (CP)",
            Self::Inductor => "コイル (L)",
            Self::Transformer => "トランス (TR)",
            Self::DcVoltage => "直流電源・電池 (E)",
            Self::VoltageSource => "理想電圧源 (VS)",
            Self::AcSource => "交流電源 (AC)",
            Self::CurrentSource => "定電流源 (I)",
            Self::Ground => "接地 (GND)",
            Self::FrameGround => "フレーム接地 (FG)",
            Self::Vcc => "電源レール (VCC)",
            Self::Terminal => "入出力端子 (PORT)",
            Self::Diode => "ダイオード (D)",
            Self::Led => "発光ダイオード (LED)",
            Self::ZenerDiode => "ツェナー (ZD)",
            Self::NpnBjt => "NPNトランジスタ",
            Self::PnpBjt => "PNPトランジスタ",
            Self::Nmos => "N-MOSFET",
            Self::Pmos => "P-MOSFET",
            Self::OpAmp => "オペアンプ (OP)",
            Self::AndGate => "ANDゲート",
            Self::OrGate => "ORゲート",
            Self::NotGate => "NOTゲート",
            Self::NandGate => "NANDゲート",
            Self::NorGate => "NORゲート",
            Self::XorGate => "XORゲート",
            Self::SwitchSpst => "a接点 / スイッチ (SW)",
            Self::SwitchNc => "b接点 / 常閉 (SWB)",
            Self::SwitchSpdt => "c接点 / 切替 (SPDT)",
            Self::PushButton => "押しボタン a接点 (PB)",
            Self::PushButtonNc => "押しボタン b接点 (PBB)",
            Self::Relay => "リレーコイル (RY)",
            Self::TimerRelay => "タイマーリレー (TMR)",
            Self::TimerContactNo => "限時a接点 (TA)",
            Self::TimerContactNc => "限時b接点 (TB)",
            Self::Voltmeter => "電圧計 (V)",
            Self::Ammeter => "電流計 (A)",
            Self::Lamp => "表示灯・ランプ (LAMP)",
            Self::Bulb => "豆電球 (BULB)",
            Self::TextLabel => "テキスト注釈",
        }
    }

    /// Short badge text for compact UI buttons.
    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Potentiometer => "VR",
            Self::Capacitor => "C",
            Self::PolarizedCapacitor => "C+",
            Self::Inductor => "L",
            Self::Transformer => "TR",
            Self::DcVoltage => "DC",
            Self::VoltageSource => "VS",
            Self::AcSource => "AC",
            Self::CurrentSource => "IS",
            Self::Ground => "GND",
            Self::FrameGround => "FG",
            Self::Vcc => "VCC",
            Self::Terminal => "○",
            Self::Diode => "D",
            Self::Led => "LED",
            Self::ZenerDiode => "ZD",
            Self::NpnBjt => "NPN",
            Self::PnpBjt => "PNP",
            Self::Nmos => "NMOS",
            Self::Pmos => "PMOS",
            Self::OpAmp => "OP",
            Self::AndGate => "AND",
            Self::OrGate => "OR",
            Self::NotGate => "NOT",
            Self::NandGate => "NAND",
            Self::NorGate => "NOR",
            Self::XorGate => "XOR",
            Self::SwitchSpst => "a接",
            Self::SwitchNc => "b接",
            Self::SwitchSpdt => "c接",
            Self::PushButton => "PBa",
            Self::PushButtonNc => "PBb",
            Self::Relay => "RY",
            Self::TimerRelay => "TMR",
            Self::TimerContactNo => "Ta",
            Self::TimerContactNc => "Tb",
            Self::Voltmeter => "(V)",
            Self::Ammeter => "(A)",
            Self::Lamp => "(X)",
            Self::Bulb => "電球",
            Self::TextLabel => "Aa",
        }
    }

    /// Canonical keyword emitted in Kairozu DSL.
    pub fn dsl_keyword(self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Potentiometer => "VR",
            Self::Capacitor => "C",
            Self::PolarizedCapacitor => "CP",
            Self::Inductor => "L",
            Self::Transformer => "TR",
            Self::DcVoltage => "V",
            Self::VoltageSource => "VS",
            Self::AcSource => "AC",
            Self::CurrentSource => "I",
            Self::Ground => "GND",
            Self::FrameGround => "FG",
            Self::Vcc => "VCC",
            Self::Terminal => "PORT",
            Self::Diode => "D",
            Self::Led => "LED",
            Self::ZenerDiode => "ZD",
            Self::NpnBjt => "NPN",
            Self::PnpBjt => "PNP",
            Self::Nmos => "NMOS",
            Self::Pmos => "PMOS",
            Self::OpAmp => "OPAMP",
            Self::AndGate => "AND",
            Self::OrGate => "OR",
            Self::NotGate => "NOT",
            Self::NandGate => "NAND",
            Self::NorGate => "NOR",
            Self::XorGate => "XOR",
            Self::SwitchSpst => "SW",
            Self::SwitchNc => "SWB",
            Self::SwitchSpdt => "SPDT",
            Self::PushButton => "PB",
            Self::PushButtonNc => "PBB",
            Self::Relay => "RY",
            Self::TimerRelay => "TMR",
            Self::TimerContactNo => "TA",
            Self::TimerContactNc => "TB",
            Self::Voltmeter => "VM",
            Self::Ammeter => "AM",
            Self::Lamp => "LAMP",
            Self::Bulb => "BULB",
            Self::TextLabel => "TEXT",
        }
    }

    /// Parse DSL component keyword (case-insensitive, supports both short & descriptive names).
    pub fn from_dsl_keyword(kw: &str) -> Option<Self> {
        match kw.to_ascii_uppercase().as_str() {
            "R" | "RES" | "RESISTOR" => Some(Self::Resistor),
            "VR" | "POT" | "POTENTIOMETER" => Some(Self::Potentiometer),
            "C" | "CAP" | "CAPACITOR" => Some(Self::Capacitor),
            "CP" | "ECAP" | "POLCAP" | "POLARIZED_CAPACITOR" => Some(Self::PolarizedCapacitor),
            "L" | "IND" | "INDUCTOR" | "COIL" => Some(Self::Inductor),
            "TR" | "XFMR" | "TRANSFORMER" => Some(Self::Transformer),
            "V" | "E" | "DC" | "BATTERY" | "DCVOLTAGE" => Some(Self::DcVoltage),
            "VS" | "VDC" | "VSOURCE" | "VOLTAGE_SOURCE" => Some(Self::VoltageSource),
            "AC" | "VAC" | "ACSOURCE" | "AC_SOURCE" => Some(Self::AcSource),
            "I" | "IS" | "IDC" | "ISOURCE" | "CURRENT_SOURCE" => Some(Self::CurrentSource),
            "GND" | "GROUND" | "EARTH" => Some(Self::Ground),
            "FG" | "CHASSIS" | "FRAME_GROUND" => Some(Self::FrameGround),
            "VCC" | "VDD" | "SUPPLY" | "RAIL" => Some(Self::Vcc),
            "PORT" | "TERM" | "TERMINAL" | "PIN" | "IO" => Some(Self::Terminal),
            "D" | "DIODE" => Some(Self::Diode),
            "LED" => Some(Self::Led),
            "ZD" | "ZENER" | "ZENER_DIODE" => Some(Self::ZenerDiode),
            "NPN" | "BJT_NPN" => Some(Self::NpnBjt),
            "PNP" | "BJT_PNP" => Some(Self::PnpBjt),
            "NMOS" | "NFET" | "MOS_N" => Some(Self::Nmos),
            "PMOS" | "PFET" | "MOS_P" => Some(Self::Pmos),
            "OPAMP" | "OP" | "AMP" => Some(Self::OpAmp),
            "AND" => Some(Self::AndGate),
            "OR" => Some(Self::OrGate),
            "NOT" | "INV" | "INVERTER" => Some(Self::NotGate),
            "NAND" => Some(Self::NandGate),
            "NOR" => Some(Self::NorGate),
            "XOR" | "EXOR" => Some(Self::XorGate),
            "SW" | "SWITCH" | "SPST" | "NO" | "SWA" | "CONTACT_A" => Some(Self::SwitchSpst),
            "SWB" | "NC" | "SWITCH_NC" | "SPST_NC" | "CONTACT_B" => Some(Self::SwitchNc),
            "SPDT" | "SW2" | "SWC" | "CONTACT_C" => Some(Self::SwitchSpdt),
            "PB" | "BUTTON" | "PUSHBUTTON" | "PBA" | "PB_NO" => Some(Self::PushButton),
            "PBB" | "PB_NC" | "PB_B" | "PUSHBUTTON_NC" | "STOP" => Some(Self::PushButtonNc),
            "RY" | "RELAY" | "CR" | "MC" | "RELAY_COIL" => Some(Self::Relay),
            "TMR" | "TIMER" | "TIMER_RELAY" | "TD" | "ON_DELAY" => Some(Self::TimerRelay),
            "TA" | "T_NO" | "TIMER_A" | "TD_NO" | "TIMER_NO" => Some(Self::TimerContactNo),
            "TB" | "T_NC" | "TIMER_B" | "TD_NC" | "TIMER_NC" => Some(Self::TimerContactNc),
            "VM" | "VOLTMETER" => Some(Self::Voltmeter),
            "AM" | "AMMETER" => Some(Self::Ammeter),
            "LAMP" | "PL" | "PILOT_LAMP" => Some(Self::Lamp),
            "BULB" | "MAME" | "MINIBULB" | "MINI_BULB" | "LIGHTBULB" | "DENKYU" => Some(Self::Bulb),
            "TEXT" | "LABEL" | "NOTE" => Some(Self::TextLabel),
            _ => None,
        }
    }

    /// Default designator prefix (e.g., `R` -> `R1`, `R2`, ...).
    pub fn id_prefix(self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Potentiometer => "VR",
            Self::Capacitor | Self::PolarizedCapacitor => "C",
            Self::Inductor => "L",
            Self::Transformer => "T",
            Self::DcVoltage => "E",
            Self::VoltageSource | Self::AcSource => "V",
            Self::CurrentSource => "I",
            Self::Ground | Self::FrameGround => "G",
            Self::Vcc => "VCC",
            Self::Terminal => "P",
            Self::Diode | Self::Led | Self::ZenerDiode => "D",
            Self::NpnBjt | Self::PnpBjt => "Q",
            Self::Nmos | Self::Pmos => "M",
            Self::OpAmp
            | Self::AndGate
            | Self::OrGate
            | Self::NotGate
            | Self::NandGate
            | Self::NorGate
            | Self::XorGate => "U",
            Self::SwitchSpst | Self::SwitchNc | Self::SwitchSpdt => "SW",
            Self::PushButton | Self::PushButtonNc => "PB",
            Self::Relay => "RY",
            Self::TimerRelay | Self::TimerContactNo | Self::TimerContactNc => "T",
            Self::Voltmeter => "VM",
            Self::Ammeter => "AM",
            Self::Lamp => "LP",
            Self::Bulb => "BL",
            Self::TextLabel => "TXT",
        }
    }

    pub fn default_value(self) -> &'static str {
        match self {
            Self::Resistor => "10kΩ",
            Self::Potentiometer => "10kΩ",
            Self::Capacitor => "0.1μF",
            Self::PolarizedCapacitor => "10μF",
            Self::Inductor => "10mH",
            Self::Transformer => "1:1",
            Self::DcVoltage => "5V",
            Self::VoltageSource => "5V",
            Self::AcSource => "AC 100V",
            Self::CurrentSource => "1mA",
            Self::Vcc => "+5V",
            Self::TimerRelay => "5s",
            Self::TextLabel => "注釈テキスト",
            _ => "",
        }
    }

    pub fn default_show_label(self) -> bool {
        !matches!(
            self,
            Self::Ground | Self::FrameGround | Self::Vcc | Self::TextLabel
        )
    }
}

/// An instance of a component placed on the schematic canvas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    pub kind: ComponentKind,
    pub pos: GridPoint,
    pub rotation: Rotation,
    pub flip: bool,
    pub label: String,
    pub value: String,
    pub show_label: bool,
}

impl Component {
    pub fn new(id: String, kind: ComponentKind, pos: GridPoint) -> Self {
        let label = match kind {
            ComponentKind::Terminal => id.clone(),
            ComponentKind::Ground | ComponentKind::FrameGround | ComponentKind::Vcc => {
                String::new()
            }
            ComponentKind::TextLabel => String::new(),
            _ => id.clone(),
        };
        Self {
            id,
            kind,
            pos,
            rotation: Rotation::R0,
            flip: false,
            label,
            value: kind.default_value().to_string(),
            show_label: kind.default_show_label(),
        }
    }

    /// World grid positions of all pins on this component: `(canonical_name, aliases, world_pos, world_exit_dir)`.
    pub fn world_pins(&self) -> Vec<(&'static str, &'static [&'static str], GridPoint, (i32, i32))> {
        crate::symbols::pin_defs(self.kind)
            .iter()
            .map(|p| {
                let (wx, wy) = self.rotation.transform_i32(self.flip, p.local.x, p.local.y);
                let (dx, dy) = self.rotation.transform_i32(self.flip, p.dir.0, p.dir.1);
                (
                    p.name,
                    p.aliases,
                    GridPoint::new(self.pos.x + wx, self.pos.y + wy),
                    (dx, dy),
                )
            })
            .collect()
    }

    /// Look up a specific pin by name or alias (case-insensitive). If `pin_name` is empty and the component has 1 pin, returns that pin.
    pub fn find_pin(&self, pin_name: &str) -> Option<(GridPoint, (i32, i32))> {
        let pins = self.world_pins();
        if pin_name.is_empty() {
            if pins.len() == 1 {
                return Some((pins[0].2, pins[0].3));
            }
            return None;
        }
        let target = pin_name.to_ascii_lowercase();
        for (name, aliases, pos, dir) in pins {
            if name.eq_ignore_ascii_case(&target)
                || aliases.iter().any(|a| a.eq_ignore_ascii_case(&target))
            {
                return Some((pos, dir));
            }
        }
        None
    }

    /// Axis-aligned bounding box in grid units `(min_x, min_y, max_x, max_y)` for hit-testing and selection.
    pub fn hit_bounds_grid(&self) -> (f32, f32, f32, f32) {
        let (lx0, ly0, lx1, ly1) = crate::symbols::local_body_bounds(self.kind, &self.value);
        let corners = [(lx0, ly0), (lx1, ly0), (lx1, ly1), (lx0, ly1)];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (cx, cy) in corners {
            let (rx, ry) = self.rotation.transform_f32(self.flip, cx, cy);
            let wx = self.pos.x as f32 + rx;
            let wy = self.pos.y as f32 + ry;
            min_x = min_x.min(wx);
            min_y = min_y.min(wy);
            max_x = max_x.max(wx);
            max_y = max_y.max(wy);
        }
        (min_x, min_y, max_x, max_y)
    }
}

/// Orthogonal (or general polyline) electrical wire connecting grid coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub id: u64,
    pub points: Vec<GridPoint>,
}

impl Wire {
    pub fn new(id: u64, points: Vec<GridPoint>) -> Option<Self> {
        let cleaned = simplify_polyline(&points);
        if cleaned.len() >= 2 {
            Some(Self {
                id,
                points: cleaned,
            })
        } else {
            None
        }
    }
}

/// Remove consecutive duplicate vertices and redundant collinear intermediate vertices
/// (supports horizontal, vertical, 45° diagonal, and arbitrary-slope straight segments).
pub fn simplify_polyline(points: &[GridPoint]) -> Vec<GridPoint> {
    let mut dedup: Vec<GridPoint> = Vec::with_capacity(points.len());
    for &p in points {
        if dedup.last().copied() != Some(p) {
            dedup.push(p);
        }
    }
    if dedup.len() <= 2 {
        return dedup;
    }
    let mut out: Vec<GridPoint> = Vec::with_capacity(dedup.len());
    out.push(dedup[0]);
    for i in 1..dedup.len() - 1 {
        let a = *out.last().unwrap();
        let b = dedup[i];
        let c = dedup[i + 1];
        let abx = (b.x - a.x) as i64;
        let aby = (b.y - a.y) as i64;
        let bcx = (c.x - b.x) as i64;
        let bcy = (c.y - b.y) as i64;
        let cross = abx * bcy - aby * bcx;
        let dot = abx * bcx + aby * bcy;
        if !(cross == 0 && dot >= 0) {
            out.push(b);
        }
    }
    out.push(*dedup.last().unwrap());
    out
}

fn gcd_i32(mut a: i32, mut b: i32) -> i32 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

fn unit_grid_dir(from: GridPoint, to: GridPoint) -> (i32, i32) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let g = gcd_i32(dx, dy);
    (dx / g, dy / g)
}

fn point_on_segment_grid(p: GridPoint, a: GridPoint, b: GridPoint) -> bool {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    if p.x < min_x || p.x > max_x || p.y < min_y || p.y > max_y {
        return false;
    }
    let abx = (b.x - a.x) as i64;
    let aby = (b.y - a.y) as i64;
    let apx = (p.x - a.x) as i64;
    let apy = (p.y - a.y) as i64;
    abx * apy == aby * apx
}

/// Complete circuit document model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Circuit {
    pub title: String,
    pub standard: SymbolStandard,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    #[serde(default = "default_next_wire_id")]
    pub next_wire_id: u64,
}

fn default_next_wire_id() -> u64 {
    1
}

impl Default for Circuit {
    fn default() -> Self {
        Self {
            title: "新規回路図".to_string(),
            standard: SymbolStandard::Jis,
            components: Vec::new(),
            wires: Vec::new(),
            next_wire_id: 1,
        }
    }
}

impl Circuit {
    pub fn new() -> Self {
        Self::default()
    }

    /// Generate the next unused component ID for `kind` (e.g., `R1`, `R2`, `U1`, ...).
    pub fn next_component_id(&self, kind: ComponentKind) -> String {
        let prefix = kind.id_prefix();
        let used: HashSet<&str> = self.components.iter().map(|c| c.id.as_str()).collect();
        let mut idx = 1usize;
        loop {
            let candidate = format!("{prefix}{idx}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
            idx += 1;
        }
    }

    pub fn alloc_wire_id(&mut self) -> u64 {
        let id = self.next_wire_id.max(
            self.wires
                .iter()
                .map(|w| w.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
        self.next_wire_id = id + 1;
        id
    }

    pub fn add_wire(&mut self, points: Vec<GridPoint>) -> Option<u64> {
        let id = self.alloc_wire_id();
        if let Some(wire) = Wire::new(id, points) {
            self.wires.push(wire);
            Some(id)
        } else {
            None
        }
    }

    pub fn get_component(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    pub fn get_component_mut(&mut self, id: &str) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    /// Compute automatic electrical junction dots following JIS/IEEE schematic rules:
    /// - A dot is placed at a wire vertex or pin location when total incident connections
    ///   (distinct wire ray directions + component pins at that point) >= 3.
    /// - Two straight perpendicular wires crossing without a vertex/pin at the intersection
    ///   are NOT connected (no dot).
    pub fn compute_junctions(&self) -> Vec<GridPoint> {
        let mut candidates: BTreeSet<GridPoint> = BTreeSet::new();
        for w in &self.wires {
            for &pt in &w.points {
                candidates.insert(pt);
            }
        }
        let mut all_pins: Vec<GridPoint> = Vec::new();
        for c in &self.components {
            for (_, _, ppos, _) in c.world_pins() {
                candidates.insert(ppos);
                all_pins.push(ppos);
            }
        }

        let mut junctions = Vec::new();
        let mut ray_dirs: Vec<(i32, i32)> = Vec::new();
        for p in candidates {
            ray_dirs.clear();

            for w in &self.wires {
                for seg in w.points.windows(2) {
                    let a = seg[0];
                    let b = seg[1];
                    if a == b || !point_on_segment_grid(p, a, b) {
                        continue;
                    }
                    if p != a {
                        let d = unit_grid_dir(p, a);
                        if !ray_dirs.contains(&d) {
                            ray_dirs.push(d);
                        }
                    }
                    if p != b {
                        let d = unit_grid_dir(p, b);
                        if !ray_dirs.contains(&d) {
                            ray_dirs.push(d);
                        }
                    }
                }
            }

            let wire_branches = ray_dirs.len();
            let pin_count = all_pins.iter().filter(|&&pp| pp == p).count();

            // Junction dot when total connected branches >= 3:
            // - wire_branches >= 3 (T-junction / 4-way joined)
            // - wire_branches >= 2 && pin_count >= 1 (wire passes through or branches at a pin)
            // - wire_branches >= 1 && pin_count >= 2 (two component pins joined + wire, e.g. bridge vertex)
            // - pin_count >= 3 (three or more pins joined directly)
            if wire_branches >= 3
                || (wire_branches >= 2 && pin_count >= 1)
                || (wire_branches >= 1 && pin_count >= 2)
                || pin_count >= 3
            {
                junctions.push(p);
            }
        }
        junctions
    }

    /// Compute overall grid bounding box `(min_x, min_y, max_x, max_y)` of the entire circuit.
    pub fn bounds_grid(&self) -> Option<(f32, f32, f32, f32)> {
        if self.components.is_empty() && self.wires.is_empty() {
            return None;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for c in &self.components {
            let (x0, y0, x1, y1) = c.hit_bounds_grid();
            min_x = min_x.min(x0 - 1.2);
            min_y = min_y.min(y0 - 1.2);
            max_x = max_x.max(x1 + 1.2);
            max_y = max_y.max(y1 + 1.2);
            for (_, _, p, _) in c.world_pins() {
                min_x = min_x.min(p.x as f32);
                min_y = min_y.min(p.y as f32);
                max_x = max_x.max(p.x as f32);
                max_y = max_y.max(p.y as f32);
            }
        }
        for w in &self.wires {
            for p in &w.points {
                min_x = min_x.min(p.x as f32);
                min_y = min_y.min(p.y as f32);
                max_x = max_x.max(p.x as f32);
                max_y = max_y.max(p.y as f32);
            }
        }

        if min_x.is_finite() {
            Some((min_x, min_y, max_x, max_y))
        } else {
            None
        }
    }
}

/// Undo / Redo history stack for lossless state navigation.
#[derive(Clone, Debug)]
pub struct History {
    undo_stack: Vec<Circuit>,
    redo_stack: Vec<Circuit>,
    max_len: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new(120)
    }
}

impl History {
    pub fn new(max_len: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_len,
        }
    }

    pub fn push(&mut self, snapshot: Circuit) {
        if self.undo_stack.last() == Some(&snapshot) {
            return;
        }
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > self.max_len {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &Circuit) -> Option<Circuit> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &Circuit) -> Option<Circuit> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
