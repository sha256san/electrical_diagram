use crate::dsl::{circuit_to_dsl, parse_dsl};
use crate::export::{circuit_from_json, export_svg, ExportOptions};
use crate::model::{
    simplify_polyline, Circuit, Component, ComponentCategory, ComponentKind, GridPoint, Rotation,
    SymbolStandard,
};
use crate::samples::SAMPLES;
use crate::symbols::{component_world_primitives, Primitive};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let boxed: Box<[u8]> = vec![0u8; len].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let slice = std::ptr::slice_from_raw_parts_mut(ptr, len);
        drop(Box::from_raw(slice));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_call(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
) -> u64 {
    let op = unsafe {
        let slice = std::slice::from_raw_parts(op_ptr, op_len);
        std::str::from_utf8(slice).unwrap_or("")
    };
    let req = unsafe {
        let slice = std::slice::from_raw_parts(req_ptr, req_len);
        std::str::from_utf8(slice).unwrap_or("{}")
    };

    let response = dispatch(op, req);
    let bytes = response.into_bytes().into_boxed_slice();
    let len = bytes.len() as u64;
    let ptr = Box::into_raw(bytes) as *mut u8 as u64;
    (ptr << 32) | len
}

#[derive(Serialize)]
struct PinOut {
    name: &'static str,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
}

#[derive(Serialize)]
struct CompRenderOut {
    id: String,
    primitives: Vec<Primitive>,
    pins: Vec<PinOut>,
    bounds: [f32; 4],
}

#[derive(Serialize)]
struct SceneOut {
    components: Vec<CompRenderOut>,
    junctions: Vec<GridPoint>,
    bounds: Option<[f32; 4]>,
}

fn category_key(cat: ComponentCategory) -> &'static str {
    match cat {
        ComponentCategory::Passive => "Passive",
        ComponentCategory::Sources => "Sources",
        ComponentCategory::Semiconductors => "Semiconductors",
        ComponentCategory::Logic => "Logic",
        ComponentCategory::Sequence => "Sequence",
        ComponentCategory::SwitchesMeters => "SwitchesMeters",
    }
}

fn dispatch(op: &str, req: &str) -> String {
    match op {
        "init" => {
            let samples: Vec<Value> = SAMPLES
                .iter()
                .map(|s| {
                    json!({
                        "name": s.name,
                        "description": s.description,
                        "dsl": s.dsl,
                    })
                })
                .collect();
            let categories: Vec<Value> = ComponentCategory::ALL
                .iter()
                .map(|&c| {
                    json!({
                        "id": category_key(c),
                        "name": c.display_name(),
                    })
                })
                .collect();
            let components: Vec<Value> = ComponentKind::ALL
                .iter()
                .map(|&k| {
                    json!({
                        "kind": k,
                        "category": category_key(k.category()),
                        "display_name": k.display_name(),
                        "short_badge": k.short_badge(),
                        "dsl_keyword": k.dsl_keyword(),
                        "default_value": k.default_value(),
                        "default_show_label": k.default_show_label(),
                    })
                })
                .collect();
            serde_json::to_string(&json!({
                "samples": samples,
                "categories": categories,
                "components": components,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        }

        "parse_dsl" => {
            #[derive(Deserialize)]
            struct Req {
                source: String,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => match parse_dsl(&r.source) {
                    Ok(circuit) => {
                        let dsl = circuit_to_dsl(&circuit);
                        serde_json::to_string(&json!({
                            "ok": true,
                            "circuit": circuit,
                            "dsl": dsl,
                        }))
                        .unwrap_or_else(|_| "{}".to_string())
                    }
                    Err(err) => serde_json::to_string(&json!({
                        "ok": false,
                        "error": {
                            "line": err.line,
                            "message": err.message,
                            "display": format!("{err}"),
                        }
                    }))
                    .unwrap_or_else(|_| "{}".to_string()),
                },
                Err(e) => json!({ "ok": false, "error": { "line": 0, "display": e.to_string() } })
                    .to_string(),
            }
        }

        "circuit_to_dsl" => {
            #[derive(Deserialize)]
            struct Req {
                circuit: Circuit,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => json!({ "dsl": circuit_to_dsl(&r.circuit) }).to_string(),
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        "circuit_from_json" => {
            #[derive(Deserialize)]
            struct Req {
                json: String,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => match circuit_from_json(&r.json) {
                    Ok(circuit) => {
                        let dsl = circuit_to_dsl(&circuit);
                        json!({ "ok": true, "circuit": circuit, "dsl": dsl }).to_string()
                    }
                    Err(e) => json!({ "ok": false, "error": e.to_string() }).to_string(),
                },
                Err(e) => json!({ "ok": false, "error": e.to_string() }).to_string(),
            }
        }

        "render_scene" => {
            #[derive(Deserialize)]
            struct Req {
                circuit: Circuit,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => {
                    let comps = r
                        .circuit
                        .components
                        .iter()
                        .map(|c| {
                            let (x0, y0, x1, y1) = c.hit_bounds_grid();
                            let pins = c
                                .world_pins()
                                .into_iter()
                                .map(|(name, _, pos, dir)| PinOut {
                                    name,
                                    x: pos.x,
                                    y: pos.y,
                                    dx: dir.0,
                                    dy: dir.1,
                                })
                                .collect();
                            CompRenderOut {
                                id: c.id.clone(),
                                primitives: component_world_primitives(c, r.circuit.standard),
                                pins,
                                bounds: [x0, y0, x1, y1],
                            }
                        })
                        .collect();
                    let junctions = r.circuit.compute_junctions();
                    let bounds = r.circuit.bounds_grid().map(|(a, b, c, d)| [a, b, c, d]);
                    serde_json::to_string(&SceneOut {
                        components: comps,
                        junctions,
                        bounds,
                    })
                    .unwrap_or_else(|_| "{}".to_string())
                }
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        "render_ghost" => {
            #[derive(Deserialize)]
            struct Req {
                kind: ComponentKind,
                rotation: Rotation,
                flip: bool,
                pos: GridPoint,
                standard: SymbolStandard,
                id: String,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => {
                    let mut ghost = Component::new(r.id, r.kind, r.pos);
                    ghost.rotation = r.rotation;
                    ghost.flip = r.flip;
                    let primitives = component_world_primitives(&ghost, r.standard);
                    let pins: Vec<PinOut> = ghost
                        .world_pins()
                        .into_iter()
                        .map(|(name, _, pos, dir)| PinOut {
                            name,
                            x: pos.x,
                            y: pos.y,
                            dx: dir.0,
                            dy: dir.1,
                        })
                        .collect();
                    serde_json::to_string(&json!({
                        "primitives": primitives,
                        "pins": pins,
                    }))
                    .unwrap_or_else(|_| "{}".to_string())
                }
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        "export_svg" => {
            #[derive(Deserialize)]
            struct Req {
                circuit: Circuit,
                #[serde(default)]
                transparent_bg: bool,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => {
                    let mut opts = ExportOptions::default();
                    opts.transparent_bg = r.transparent_bg;
                    let svg = export_svg(&r.circuit, &opts);
                    json!({ "svg": svg }).to_string()
                }
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        "simplify_wire" => {
            #[derive(Deserialize)]
            struct Req {
                points: Vec<GridPoint>,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => json!({ "points": simplify_polyline(&r.points) }).to_string(),
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        "new_component" => {
            #[derive(Deserialize)]
            struct Req {
                circuit: Circuit,
                kind: ComponentKind,
                pos: GridPoint,
                rotation: Rotation,
                flip: bool,
            }
            match serde_json::from_str::<Req>(req) {
                Ok(r) => {
                    let id = r.circuit.next_component_id(r.kind);
                    let mut comp = Component::new(id, r.kind, r.pos);
                    comp.rotation = r.rotation;
                    comp.flip = r.flip;
                    serde_json::to_string(&json!({ "component": comp }))
                        .unwrap_or_else(|_| "{}".to_string())
                }
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            }
        }

        _ => json!({ "error": format!("unknown op: {op}") }).to_string(),
    }
}
