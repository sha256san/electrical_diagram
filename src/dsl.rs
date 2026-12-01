use crate::model::{
    simplify_polyline, Circuit, Component, ComponentKind, GridPoint, Rotation, SymbolStandard,
};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Diagnostic returned when parsing Kairozu DSL fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DslError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for DslError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}行目: {}", self.line, self.message)
    }
}

impl std::error::Error for DslError {}

#[derive(Clone, Debug)]
struct Waypoint {
    pos: GridPoint,
    dir: Option<(i32, i32)>,
    /// When `true` (specified with `--`), connect straight from the previous waypoint without L-bends.
    direct_from_prev: bool,
}

/// Strip `#` or `//` comments outside double-quoted strings.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
        } else {
            if b == b'"' {
                in_quotes = true;
            } else if b == b'#' {
                return &line[..i];
            } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                return &line[..i];
            }
        }
        i += 1;
    }
    line
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Ident(String),
    Str(String),
    LParen,
    RParen,
    Comma,
    Eq,
    Arrow,
    Direct,
}

fn tokenize_stmt(stmt: &str, line_no: usize) -> Result<Vec<Token>, DslError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = stmt.chars().collect();
    let n = chars.len();
    let mut i = 0;

    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '=' => {
                tokens.push(Token::Eq);
                i += 1;
            }
            '-' if i + 1 < n && chars[i + 1] == '>' => {
                tokens.push(Token::Arrow);
                i += 2;
            }
            '-' if i + 1 < n && chars[i + 1] == '-' => {
                tokens.push(Token::Direct);
                i += 2;
            }
            '"' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < n {
                    let ch = chars[i];
                    if ch == '\\' && i + 1 < n {
                        let next = chars[i + 1];
                        match next {
                            '"' | '\\' => s.push(next),
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            other => {
                                s.push('\\');
                                s.push(other);
                            }
                        }
                        i += 2;
                    } else if ch == '"' {
                        closed = true;
                        i += 1;
                        break;
                    } else {
                        s.push(ch);
                        i += 1;
                    }
                }
                if !closed {
                    return Err(DslError {
                        line: line_no,
                        message: "文字列リテラル (\") が閉じられていません".to_string(),
                    });
                }
                tokens.push(Token::Str(s));
            }
            _ => {
                let start = i;
                while i < n {
                    let ch = chars[i];
                    if ch.is_whitespace() || matches!(ch, '(' | ')' | ',' | '=' | '"') {
                        break;
                    }
                    if ch == '-' && i + 1 < n && (chars[i + 1] == '>' || chars[i + 1] == '-') {
                        break;
                    }
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                tokens.push(Token::Ident(word));
            }
        }
    }

    Ok(tokens)
}

fn parse_coord(tokens: &[Token], idx: &mut usize, line_no: usize) -> Result<GridPoint, DslError> {
    if tokens.get(*idx) != Some(&Token::LParen) {
        return Err(DslError {
            line: line_no,
            message: "座標 `(x, y)` が必要です".to_string(),
        });
    }
    *idx += 1;
    let x = match tokens.get(*idx) {
        Some(Token::Ident(s)) => s.parse::<i32>().map_err(|_| DslError {
            line: line_no,
            message: format!("不正なX座標です: `{s}`"),
        })?,
        _ => {
            return Err(DslError {
                line: line_no,
                message: "X座標の整数が必要です".to_string(),
            })
        }
    };
    *idx += 1;
    if tokens.get(*idx) == Some(&Token::Comma) {
        *idx += 1;
    }
    let y = match tokens.get(*idx) {
        Some(Token::Ident(s)) => s.parse::<i32>().map_err(|_| DslError {
            line: line_no,
            message: format!("不正なY座標です: `{s}`"),
        })?,
        _ => {
            return Err(DslError {
                line: line_no,
                message: "Y座標の整数が必要です".to_string(),
            })
        }
    };
    *idx += 1;
    if tokens.get(*idx) != Some(&Token::RParen) {
        return Err(DslError {
            line: line_no,
            message: "座標の閉じ括弧 `)` が必要です".to_string(),
        });
    }
    *idx += 1;
    Ok(GridPoint::new(x, y))
}

/// Compute segments between consecutive waypoints:
/// - `direct_from_prev == true` (`--`): straight/diagonal line without L-bends.
/// - `direct_from_prev == false` (`->`): orthogonal auto-routing using pin exit/entry directions.
fn expand_waypoints(waypoints: &[Waypoint]) -> Vec<GridPoint> {
    if waypoints.is_empty() {
        return Vec::new();
    }
    let mut pts = Vec::new();
    pts.push(waypoints[0].pos);

    for pair in waypoints.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        let p1 = a.pos;
        let p2 = b.pos;
        if p1 == p2 {
            continue;
        }
        if b.direct_from_prev || p1.x == p2.x || p1.y == p2.y {
            pts.push(p2);
            continue;
        }

        let a_horiz = a.dir.and_then(|(dx, dy)| {
            if dx != 0 && dy == 0 {
                Some(true)
            } else if dx == 0 && dy != 0 {
                Some(false)
            } else {
                None
            }
        });
        let b_horiz = b.dir.and_then(|(dx, dy)| {
            if dx != 0 && dy == 0 {
                Some(true)
            } else if dx == 0 && dy != 0 {
                Some(false)
            } else {
                None
            }
        });

        match (a_horiz, b_horiz) {
            (Some(true), Some(false)) => {
                // Horizontal out of A, vertical into B -> single corner (p2.x, p1.y)
                pts.push(GridPoint::new(p2.x, p1.y));
                pts.push(p2);
            }
            (Some(false), Some(true)) => {
                // Vertical out of A, horizontal into B -> single corner (p1.x, p2.y)
                pts.push(GridPoint::new(p1.x, p2.y));
                pts.push(p2);
            }
            (Some(true), Some(true)) => {
                // Both horizontal -> Z-route via midpoint X
                let mx = (p1.x + p2.x) / 2;
                pts.push(GridPoint::new(mx, p1.y));
                pts.push(GridPoint::new(mx, p2.y));
                pts.push(p2);
            }
            (Some(false), Some(false)) => {
                // Both vertical -> Z-route via midpoint Y
                let my = (p1.y + p2.y) / 2;
                pts.push(GridPoint::new(p1.x, my));
                pts.push(GridPoint::new(p2.x, my));
                pts.push(p2);
            }
            (Some(false), None) | (None, Some(true)) => {
                pts.push(GridPoint::new(p1.x, p2.y));
                pts.push(p2);
            }
            _ => {
                pts.push(GridPoint::new(p2.x, p1.y));
                pts.push(p2);
            }
        }
    }

    simplify_polyline(&pts)
}

/// Parse Kairozu DSL source code into a `Circuit`.
pub fn parse_dsl(source: &str) -> Result<Circuit, DslError> {
    let mut circuit = Circuit::new();
    let mut deferred_wires: Vec<(usize, Vec<Token>)> = Vec::new();

    for (zero_idx, raw_line) in source.lines().enumerate() {
        let line_no = zero_idx + 1;
        let clean = strip_comment(raw_line).trim();
        if clean.is_empty() {
            continue;
        }

        for sub_stmt in clean.split(';') {
            let sub_stmt = sub_stmt.trim();
            if sub_stmt.is_empty() {
                continue;
            }
            let tokens = tokenize_stmt(sub_stmt, line_no)?;
            if tokens.is_empty() {
                continue;
            }

            let head = match &tokens[0] {
                Token::Ident(s) => s.as_str(),
                _ => {
                    return Err(DslError {
                        line: line_no,
                        message: "文の先頭にはコマンドまたは素子名が必要です".to_string(),
                    })
                }
            };

            match head.to_ascii_lowercase().as_str() {
                "title" => {
                    match tokens.get(1) {
                        Some(Token::Str(s)) => circuit.title = s.clone(),
                        Some(Token::Ident(s)) => circuit.title = s.clone(),
                        _ => {
                            return Err(DslError {
                                line: line_no,
                                message: "`title \"回路名\"` の形式で指定してください".to_string(),
                            })
                        }
                    }
                }
                "style" | "standard" => {
                    let mode = match tokens.get(1) {
                        Some(Token::Ident(s)) => s.to_ascii_lowercase(),
                        Some(Token::Str(s)) => s.to_ascii_lowercase(),
                        _ => {
                            return Err(DslError {
                                line: line_no,
                                message: "`style jis` または `style ansi` を指定してください"
                                    .to_string(),
                            })
                        }
                    };
                    circuit.standard = match mode.as_str() {
                        "jis" | "new_jis" | "newjis" | "iec" => SymbolStandard::Jis,
                        "ansi" | "old_jis" | "oldjis" | "ieee" | "us" => SymbolStandard::Ansi,
                        _ => {
                            return Err(DslError {
                                line: line_no,
                                message: format!(
                                    "未知の規格 `{mode}` です (`jis` または `ansi` が使用可能)"
                                ),
                            })
                        }
                    };
                }
                "wire" | "net" | "connect" | "w" => {
                    deferred_wires.push((line_no, tokens[1..].to_vec()));
                }
                _ => {
                    let Some(kind) = ComponentKind::from_dsl_keyword(head) else {
                        return Err(DslError {
                            line: line_no,
                            message: format!("未知の素子またはコマンドです: `{head}`"),
                        });
                    };

                    let mut idx = 1usize;
                    // Optional component ID if immediately followed by `(` or `at (`
                    let id = match tokens.get(idx) {
                        Some(Token::LParen) => circuit.next_component_id(kind),
                        Some(Token::Ident(s))
                            if s.eq_ignore_ascii_case("at")
                                && tokens.get(idx + 1) == Some(&Token::LParen) =>
                        {
                            idx += 1;
                            circuit.next_component_id(kind)
                        }
                        Some(Token::Ident(s)) => {
                            idx += 1;
                            s.clone()
                        }
                        _ => {
                            return Err(DslError {
                                line: line_no,
                                message: format!(
                                    "素子 `{head}` のIDまたは座標 `(x, y)` が必要です"
                                ),
                            })
                        }
                    };

                    if circuit.components.iter().any(|c| c.id == id) {
                        return Err(DslError {
                            line: line_no,
                            message: format!("素子ID `{id}` が重複しています"),
                        });
                    }

                    if matches!(tokens.get(idx), Some(Token::Ident(s)) if s.eq_ignore_ascii_case("at"))
                    {
                        idx += 1;
                    }

                    let pos = parse_coord(&tokens, &mut idx, line_no)?;
                    let mut comp = Component::new(id, kind, pos);
                    // When parsing from DSL, default value is empty unless explicitly specified,
                    // except when user omits it? Wait: explicit code should represent exact state,
                    // so empty unless specified in options!
                    comp.value.clear();

                    let mut bare_str_count = 0usize;
                    while idx < tokens.len() {
                        match &tokens[idx] {
                            Token::Str(s) => {
                                if bare_str_count == 0 {
                                    comp.value = s.clone();
                                } else {
                                    comp.label = s.clone();
                                }
                                bare_str_count += 1;
                                idx += 1;
                            }
                            Token::Ident(opt) => {
                                let opt_lower = opt.to_ascii_lowercase();
                                if tokens.get(idx + 1) == Some(&Token::Eq) {
                                    let val_tok = tokens.get(idx + 2).ok_or_else(|| DslError {
                                        line: line_no,
                                        message: format!("`{opt}=` の後に値が必要です"),
                                    })?;
                                    match opt_lower.as_str() {
                                        "val" | "value" => match val_tok {
                                            Token::Str(s) | Token::Ident(s) => {
                                                comp.value = s.clone()
                                            }
                                            _ => {
                                                return Err(DslError {
                                                    line: line_no,
                                                    message: "`val=` には文字列を指定してください"
                                                        .to_string(),
                                                })
                                            }
                                        },
                                        "label" | "lbl" | "name" => match val_tok {
                                            Token::Str(s) | Token::Ident(s) => {
                                                comp.label = s.clone();
                                                comp.show_label = !comp.label.is_empty();
                                            }
                                            _ => {
                                                return Err(DslError {
                                                    line: line_no,
                                                    message: "`label=` には文字列を指定してください"
                                                        .to_string(),
                                                })
                                            }
                                        },
                                        "rot" | "r" | "dir" => match val_tok {
                                            Token::Ident(s) | Token::Str(s) => {
                                                comp.rotation = parse_rotation_token(s, line_no)?;
                                            }
                                            _ => {
                                                return Err(DslError {
                                                    line: line_no,
                                                    message: "`rot=` には 0/45/90/135/180/225/270/315 を指定してください"
                                                        .to_string(),
                                                })
                                            }
                                        },
                                        "flip" | "mirror" => match val_tok {
                                            Token::Ident(s) | Token::Str(s) => {
                                                comp.flip = matches!(
                                                    s.to_ascii_lowercase().as_str(),
                                                    "true" | "1" | "yes" | "on"
                                                );
                                            }
                                            _ => {}
                                        },
                                        _ => {
                                            return Err(DslError {
                                                line: line_no,
                                                message: format!("未知の属性 `{opt}` です"),
                                            })
                                        }
                                    }
                                    idx += 3;
                                } else {
                                    match opt_lower.as_str() {
                                        "flip" | "mirror" => comp.flip = true,
                                        "nolabel" | "hide_label" => comp.show_label = false,
                                        "show_label" => comp.show_label = true,
                                        "r0" | "right" => comp.rotation = Rotation::R0,
                                        "r45" | "se" => comp.rotation = Rotation::R45,
                                        "r90" | "down" => comp.rotation = Rotation::R90,
                                        "r135" | "sw" => comp.rotation = Rotation::R135,
                                        "r180" | "left" => comp.rotation = Rotation::R180,
                                        "r225" | "nw" => comp.rotation = Rotation::R225,
                                        "r270" | "up" => comp.rotation = Rotation::R270,
                                        "r315" | "ne" => comp.rotation = Rotation::R315,
                                        _ => {
                                            return Err(DslError {
                                                line: line_no,
                                                message: format!(
                                                    "解釈できないオプション `{opt}` です"
                                                ),
                                            })
                                        }
                                    }
                                    idx += 1;
                                }
                            }
                            other => {
                                return Err(DslError {
                                    line: line_no,
                                    message: format!("予期しないトークンです: `{other:?}`"),
                                })
                            }
                        }
                    }

                    circuit.components.push(comp);
                }
            }
        }
    }

    // Resolve and expand all wires now that every component is placed
    for (line_no, wtokens) in deferred_wires {
        let mut idx = 0usize;
        let mut waypoints = Vec::new();
        let mut next_direct = false;
        while idx < wtokens.len() {
            match wtokens.get(idx) {
                Some(Token::Arrow) | Some(Token::Comma) => {
                    next_direct = false;
                    idx += 1;
                    continue;
                }
                Some(Token::Direct) => {
                    next_direct = true;
                    idx += 1;
                    continue;
                }
                _ => {}
            }
            if wtokens.get(idx) == Some(&Token::LParen) {
                let pt = parse_coord(&wtokens, &mut idx, line_no)?;
                waypoints.push(Waypoint {
                    pos: pt,
                    dir: None,
                    direct_from_prev: next_direct,
                });
                next_direct = false;
            } else if let Some(Token::Ident(pin_ref)) = wtokens.get(idx) {
                let (comp_id, pin_name) = match pin_ref.split_once('.') {
                    Some((cid, pname)) => (cid, pname),
                    None => (pin_ref.as_str(), ""),
                };
                let comp = circuit.get_component(comp_id).ok_or_else(|| DslError {
                    line: line_no,
                    message: format!("配線で参照された素子 `{comp_id}` が見つかりません"),
                })?;
                let (pos, dir) = comp.find_pin(pin_name).ok_or_else(|| {
                    let available: Vec<&str> =
                        comp.world_pins().into_iter().map(|(n, _, _, _)| n).collect();
                    if pin_name.is_empty() {
                        DslError {
                            line: line_no,
                            message: format!(
                                "素子 `{comp_id}` には複数のピンがあります。`{comp_id}.<ピン名>` を指定してください (利用可能: {})",
                                available.join(", ")
                            ),
                        }
                    } else {
                        DslError {
                            line: line_no,
                            message: format!(
                                "素子 `{comp_id}` にピン `{pin_name}` は存在しません (利用可能: {})",
                                available.join(", ")
                            ),
                        }
                    }
                })?;
                waypoints.push(Waypoint {
                    pos,
                    dir: Some(dir),
                    direct_from_prev: next_direct,
                });
                next_direct = false;
                idx += 1;
            } else {
                return Err(DslError {
                    line: line_no,
                    message: "配線には `(x, y)` または `素子ID.ピン名` を指定してください"
                        .to_string(),
                });
            }
        }

        if waypoints.len() < 2 {
            return Err(DslError {
                line: line_no,
                message: "`wire` には2つ以上の接続点が必要です".to_string(),
            });
        }

        let expanded = expand_waypoints(&waypoints);
        circuit.add_wire(expanded);
    }

    Ok(circuit)
}

fn parse_rotation_token(s: &str, line_no: usize) -> Result<Rotation, DslError> {
    match s.to_ascii_lowercase().as_str() {
        "0" | "r0" | "right" => Ok(Rotation::R0),
        "45" | "-315" | "r45" | "se" => Ok(Rotation::R45),
        "90" | "-270" | "r90" | "down" => Ok(Rotation::R90),
        "135" | "-225" | "r135" | "sw" => Ok(Rotation::R135),
        "180" | "-180" | "r180" | "left" => Ok(Rotation::R180),
        "225" | "-135" | "r225" | "nw" => Ok(Rotation::R225),
        "270" | "-90" | "r270" | "up" => Ok(Rotation::R270),
        "315" | "-45" | "r315" | "ne" => Ok(Rotation::R315),
        _ => Err(DslError {
            line: line_no,
            message: format!(
                "不正な回転角 `{s}` です (0, 45, 90, 135, 180, 225, 270, 315 が使用可能)"
            ),
        }),
    }
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Serialize a `Circuit` into clean, human-readable Kairozu DSL code with guaranteed lossless round-trip.
pub fn circuit_to_dsl(circuit: &Circuit) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Kairozu 回路記述コード (.krz)");
    let _ = writeln!(out, "title {}", escape_str(&circuit.title));
    let _ = writeln!(out, "style {}", circuit.standard.dsl_keyword());

    if !circuit.components.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "# 素子一覧");
        for c in &circuit.components {
            let _ = write!(
                out,
                "{:<5} {:<5} ({:>2}, {:>2})",
                c.kind.dsl_keyword(),
                c.id,
                c.pos.x,
                c.pos.y
            );
            if c.rotation != Rotation::R0 {
                let _ = write!(out, " rot={}", c.rotation.degrees());
            }
            if c.flip {
                let _ = write!(out, " flip");
            }
            if !c.value.is_empty() {
                let _ = write!(out, " {}", escape_str(&c.value));
            }
            let default_lbl = match c.kind {
                ComponentKind::Ground
                | ComponentKind::FrameGround
                | ComponentKind::Vcc
                | ComponentKind::TextLabel => "",
                _ => c.id.as_str(),
            };
            if c.label != default_lbl {
                let _ = write!(out, " label={}", escape_str(&c.label));
            }
            if c.show_label != c.kind.default_show_label() {
                if c.show_label {
                    let _ = write!(out, " show_label");
                } else {
                    let _ = write!(out, " nolabel");
                }
            }
            let _ = writeln!(out);
        }
    }

    if !circuit.wires.is_empty() {
        // Build map of unambiguous pin positions -> (formatted_ref, dir)
        let mut pin_lookup: HashMap<GridPoint, Option<(String, (i32, i32))>> = HashMap::new();
        for c in &circuit.components {
            let pins = c.world_pins();
            let single = pins.len() == 1;
            for (pname, _, ppos, pdir) in pins {
                let sym = if single {
                    c.id.clone()
                } else {
                    format!("{}.{}", c.id, pname)
                };
                pin_lookup
                    .entry(ppos)
                    .and_modify(|e| *e = None) // Ambiguous (2+ pins share exact grid point): use explicit coords or first? None falls back cleanly
                    .or_insert(Some((sym, pdir)));
            }
        }

        let _ = writeln!(out);
        let _ = writeln!(out, "# 配線");
        for w in &circuit.wires {
            if w.points.len() < 2 {
                continue;
            }
            let formatted = format_wire_lossless(&w.points, &pin_lookup);
            let _ = writeln!(out, "wire {formatted}");
        }
    }

    out
}

fn is_diagonal_segment(a: GridPoint, b: GridPoint) -> bool {
    a.x != b.x && a.y != b.y
}

fn join_wire_segments(labels: &[String], pts: &[GridPoint]) -> String {
    let mut out = String::new();
    for (i, lbl) in labels.iter().enumerate() {
        if i > 0 {
            if is_diagonal_segment(pts[i - 1], pts[i]) {
                out.push_str(" -- ");
            } else {
                out.push_str(" -> ");
            }
        }
        out.push_str(lbl);
    }
    out
}

fn format_wire_lossless(
    pts: &[GridPoint],
    pin_lookup: &HashMap<GridPoint, Option<(String, (i32, i32))>>,
) -> String {
    let start_pin = pin_lookup.get(&pts[0]).and_then(|x| x.clone());
    let end_pin = pin_lookup.get(pts.last().unwrap()).and_then(|x| x.clone());

    // 1. Try direct 2-endpoint symbolic route `PinA -> PinB` (orthogonal) or `PinA -- PinB` (diagonal)
    if let (Some((s_str, s_dir)), Some((e_str, e_dir))) = (&start_pin, &end_pin) {
        if pts.len() == 2 && is_diagonal_segment(pts[0], pts[1]) {
            return format!("{s_str} -- {e_str}");
        }
        let direct_wps = vec![
            Waypoint {
                pos: pts[0],
                dir: Some(*s_dir),
                direct_from_prev: false,
            },
            Waypoint {
                pos: *pts.last().unwrap(),
                dir: Some(*e_dir),
                direct_from_prev: false,
            },
        ];
        if expand_waypoints(&direct_wps) == pts {
            return format!("{s_str} -> {e_str}");
        }
    }

    // 2. Try symbolic endpoints with explicit intermediate vertices (preserving `--` on diagonal segments)
    if start_pin.is_some() || end_pin.is_some() {
        let mut wps = Vec::with_capacity(pts.len());
        let mut labels = Vec::with_capacity(pts.len());

        if let Some((s_str, s_dir)) = &start_pin {
            wps.push(Waypoint {
                pos: pts[0],
                dir: Some(*s_dir),
                direct_from_prev: false,
            });
            labels.push(s_str.clone());
        } else {
            wps.push(Waypoint {
                pos: pts[0],
                dir: None,
                direct_from_prev: false,
            });
            labels.push(format!("({}, {})", pts[0].x, pts[0].y));
        }

        for i in 1..pts.len() - 1 {
            let mid = pts[i];
            wps.push(Waypoint {
                pos: mid,
                dir: None,
                direct_from_prev: is_diagonal_segment(pts[i - 1], mid),
            });
            labels.push(format!("({}, {})", mid.x, mid.y));
        }

        let last = *pts.last().unwrap();
        let last_direct = is_diagonal_segment(pts[pts.len() - 2], last);
        if let Some((e_str, e_dir)) = &end_pin {
            wps.push(Waypoint {
                pos: last,
                dir: Some(*e_dir),
                direct_from_prev: last_direct,
            });
            labels.push(e_str.clone());
        } else {
            wps.push(Waypoint {
                pos: last,
                dir: None,
                direct_from_prev: last_direct,
            });
            labels.push(format!("({}, {})", last.x, last.y));
        }

        if expand_waypoints(&wps) == pts {
            return join_wire_segments(&labels, pts);
        }
    }

    // 3. Exact coordinate fallback (preserving `--` on diagonal segments)
    let labels: Vec<String> = pts.iter().map(|p| format!("({}, {})", p.x, p.y)).collect();
    join_wire_segments(&labels, pts)
}
