/// Built-in sample circuits written in Kairozu dedicated DSL (.krz).
pub struct SampleCircuit {
    pub name: &'static str,
    pub description: &'static str,
    pub dsl: &'static str,
}

pub const SAMPLES: &[SampleCircuit] = &[
    SampleCircuit {
        name: "RCローパスフィルタ",
        description: "交流入力から高周波成分を減衰させる基本1次RCフィルタ回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "1次 RCローパスフィルタ"
style jis

# 素子一覧
PORT  Vin   ( 4,  6) "Vin"
R     R1    ( 9,  6) "1kΩ"
C     C1    (14,  9) rot=90 "0.1μF"
PORT  Vout  (19,  6) rot=180 "Vout"
GND   G1    (14, 13)
TEXT  TXT1  (11,  3) "fc = 1 / (2π R1 C1) ≈ 1.59 kHz"

# 配線
wire Vin -> R1.a
wire R1.b -> (14, 6) -> Vout
wire (14, 6) -> C1.a
wire C1.b -> G1
"#,
    },
    SampleCircuit {
        name: "オペアンプ非反転増幅回路",
        description: "帰還抵抗 Rf, R1 によって利得 Av = 1 + Rf/R1 を得る基本増幅回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "オペアンプ非反転増幅回路"
style jis

# 素子一覧
PORT  Vin   ( 4,  9) "Vin"
OPAMP U1    (13,  8) flip "TL072"
R     R1    ( 9, 13) "10kΩ"
R     Rf    (15, 13) "100kΩ"
PORT  Vout  (21,  8) rot=180 "Vout"
GND   G1    ( 5, 13)
TEXT  TXT1  (13,  4) "Av = 1 + Rf / R1 = 11 (20.8 dB)"

# 配線
wire Vin -> U1.in+
wire G1 -> R1.a
wire R1.b -> (11, 13) -> Rf.a
wire (11, 13) -> (9, 13)
wire U1.in- -> (9, 7) -> (9, 11) -> (11, 11) -> (11, 13)
wire Rf.b -> (18, 13) -> (18, 8) -> U1.out
wire (18, 8) -> Vout
"#,
    },
    SampleCircuit {
        name: "エミッタ接地増幅回路",
        description: "NPNトランジスタと電流帰還バイアスを用いた定番アナログ増幅回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "NPNトランジスタ エミッタ接地増幅回路"
style jis

# 素子一覧
VCC   VCC1  (13,  2) "+12V"
R     R1    ( 9,  6) rot=90 "47kΩ"
R     R2    ( 9, 14) rot=90 "10kΩ"
R     Rc    (15,  6) rot=90 "4.7kΩ"
R     Re    (15, 14) rot=90 "1kΩ"
NPN   Q1    (15, 10) "2SC1815"
C     Cin   ( 5, 10) "1μF"
C     Cout  (19,  8) "1μF"
CP    Ce    (19, 14) rot=90 "47μF"
PORT  Vin   ( 2, 10) "Vin"
PORT  Vout  (22,  8) rot=180 "Vout"
GND   G1    ( 9, 18)
GND   G2    (15, 18)
GND   G3    (19, 18)

# 配線
wire VCC1 -> (13, 3) -> (9, 3) -> R1.a
wire (13, 3) -> (15, 3) -> Rc.a
wire Vin -> Cin.a
wire Cin.b -> (9, 10) -> Q1.b
wire R1.b -> (9, 10) -> R2.a
wire R2.b -> G1
wire Rc.b -> (15, 8) -> Q1.c
wire (15, 8) -> Cout.a
wire Cout.b -> Vout
wire Q1.e -> (15, 12) -> Re.a
wire (15, 12) -> (19, 12) -> Ce.p
wire Re.b -> G2
wire Ce.n -> G3
"#,
    },
    SampleCircuit {
        name: "ホイートストンブリッジ",
        description: "45°斜め配置の定番ひし形ホイートストンブリッジ平衡測定回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "ホイートストンブリッジ回路"
style jis

# 素子一覧（45°斜め配置による標準的なひし形ブリッジ構成）
V     E1    ( 4,  8) rot=90 "E"
R     R1    (12,  6) rot=315 "1kΩ"
R     R2    (16,  6) rot=45 "2kΩ"
R     R3    (12, 10) rot=225 "1kΩ"
R     Rx    (16, 10) rot=135
AM    G     (14,  8) "検流計"
TEXT  TXT1  (14, 16) "平衡条件: R1 · Rx = R2 · R3"

# 配線（ひし形の4頂点 (14,4), (10,8), (18,8), (14,12) に自動で接続点●が付きます）
wire E1.p -> (4, 2) -> (14, 2) -> (14, 4)
wire E1.n -> (4, 14) -> (14, 14) -> (14, 12)
wire (10, 8) -> G.a
wire G.b -> (18, 8)
"#,
    },
    SampleCircuit {
        name: "ブリッジ整流回路",
        description: "ダイオード4本をひし形に組んだ定番の全波整流・平滑回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "ダイオードブリッジ全波整流回路"
style jis

# 素子一覧
AC    V1    ( 4,  8) rot=90 "AC 100V"
D     D1    (16,  6) rot=45
D     D2    (16, 10) rot=315 flip
D     D3    (12,  6) rot=315
D     D4    (12, 10) rot=45 flip
CP    C1    (22, 11) rot=90 "470μF"
R     RL    (27, 11) rot=90 "1kΩ"
PORT  Vout  (30,  8) rot=180 "+Vout"
GND   G1    (22, 16)

# 配線（(14, 4) と (14, 12) が交流入力、(18, 8) が直流＋、(10, 8) が直流−）
wire V1.p -> (4, 2) -> (14, 2) -> (14, 4)
wire V1.n -> (4, 12) -> (14, 12)
wire (18, 8) -> (22, 8) -> (27, 8) -> Vout
wire (22, 8) -> C1.p
wire (27, 8) -> RL.a
wire (10, 8) -> (8, 8) -> (8, 15) -> (22, 15) -> (27, 15) -> RL.b
wire C1.n -> (22, 15)
wire (22, 15) -> G1
"#,
    },
    SampleCircuit {
        name: "半加算器 (論理回路)",
        description: "XORゲートとANDゲートによる1ビット半加算器（立体交差と接続点の例）",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "半加算器 (Half Adder)"
style jis

# 素子一覧
PORT  PA    ( 4,  6) "A"
PORT  PB    ( 4,  8) "B"
XOR   U1    (13,  7) "XOR"
AND   U2    (13, 13) "AND"
PORT  PS    (18,  7) rot=180 "S (和)"
PORT  PC    (18, 13) rot=180 "C (桁上げ)"

# 配線（(8, 8) は交差のみで非接続、(8, 6) と (6, 8) は自動接続点）
wire PA -> (8, 6) -> U1.a
wire (8, 6) -> (8, 12) -> U2.a
wire PB -> (6, 8) -> U1.b
wire (6, 8) -> (6, 14) -> U2.b
wire U1.y -> PS
wire U2.y -> PC
"#,
    },
    SampleCircuit {
        name: "シーケンス制御 (タイマー)",
        description: "b接点停止・a接点自己保持・リレー・オンディレイタイマー・豆電球によるシーケンス制御回路",
        dsl: r#"# Kairozu 回路記述コード (.krz)
title "シーケンス制御（自己保持＋オンディレイタイマー回路）"
style jis

# 素子一覧（停止b接点・起動a接点・自己保持・リレー・タイマー・限時a/b接点・豆電球）
VCC   V24   ( 4,  3) "+24V"
PBB   PB0   ( 8,  6) "停止(b)"
PB    PB1   (14,  6) "起動(a)"
RY    R1    (22,  6) "リレー"
SW    R1a   (14, 10) "自己保持" label="R1-a"
TMR   T1    (22, 10) "5s"
TA    T1a   (14, 14) "5秒後ON" label="T1-a"
BULB  BL1   (22, 14) "豆電球"
TB    T1b   (14, 18) "5秒後OFF" label="T1-b"
LAMP  LP1   (22, 18) "待機灯"
GND   G0    (26, 20)

# 配線（左母線 +24V / 右母線 0V のラダー形式）
wire V24 -> (4, 6) -> (4, 14) -> (4, 18)
wire (4, 6) -> PB0.a
wire PB0.b -> PB1.a
wire PB1.b -> R1.a
wire R1.b -> (26, 6)
wire (11, 6) -> (11, 10) -> R1a.a
wire R1a.b -> (17, 10) -> (17, 6)
wire (18, 6) -> (18, 10) -> T1.a
wire T1.b -> (26, 10)
wire (4, 14) -> T1a.a
wire T1a.b -> BL1.a
wire BL1.b -> (26, 14)
wire (4, 18) -> T1b.a
wire T1b.b -> LP1.a
wire LP1.b -> (26, 18)
wire (26, 6) -> (26, 10) -> (26, 14) -> (26, 18) -> G0
"#,
    },
];
