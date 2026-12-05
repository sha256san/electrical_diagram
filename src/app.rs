use crate::canvas::{
    hit_test_component, hit_test_pin, hit_test_wire, render_schematic_canvas, CanvasRenderData,
    Viewport,
};
use crate::dsl::{circuit_to_dsl, parse_dsl, DslError};
use crate::export::{
    circuit_from_json, circuit_to_json, export_png_bytes, export_svg, ExportOptions,
};
use crate::model::{
    Circuit, Component, ComponentCategory, ComponentKind, GridPoint, History, Rotation, Wire,
};
use crate::samples::SAMPLES;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

/// Active interactive canvas tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolMode {
    Select,
    Wire,
    Place {
        kind: ComponentKind,
        rotation: Rotation,
        flip: bool,
    },
}

#[derive(Clone, Debug)]
enum DragState {
    None,
    Panning {
        start_px: (f32, f32),
        orig_pan: (f32, f32),
    },
    MovingSelection {
        start_grid: GridPoint,
        orig_circuit: Circuit,
        moved: bool,
    },
    Marquee {
        start_grid: (f32, f32),
        cur_grid: (f32, f32),
        additive: bool,
    },
}

#[derive(Clone, Debug, Default)]
struct ClipboardBuffer {
    components: Vec<Component>,
    wires: Vec<Wire>,
}

pub struct KairozuApp {
    circuit: Circuit,
    history: History,
    viewport: Viewport,
    tool: ToolMode,
    palette_filter: Option<ComponentCategory>,

    selected_components: HashSet<String>,
    selected_wires: HashSet<u64>,
    clipboard: ClipboardBuffer,

    active_wire: Vec<GridPoint>,
    wire_started_from_select: bool,
    wire_diagonal: bool,
    shift_held_for_wire: bool,
    wire_drag_start: Option<GridPoint>,
    drag: DragState,
    hover_grid: GridPoint,
    hover_pin: Option<GridPoint>,

    canvas_focus: FocusHandle,
    canvas_bounds: Rc<Cell<Bounds<Pixels>>>,

    code_editor: Entity<EditorState>,
    dsl_error: Option<DslError>,
    suppress_editor_event: bool,
    last_edit_from_code: bool,
    show_dsl_help: bool,

    title_input: Entity<InputState>,
    comp_id_input: Entity<InputState>,
    comp_val_input: Entity<InputState>,
    comp_lbl_input: Entity<InputState>,
    suppress_inspector_event: bool,

    current_file: Option<PathBuf>,
    status_message: String,
    _subscriptions: Vec<Subscription>,
}

impl KairozuApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_dsl = SAMPLES[0].dsl;
        let circuit = parse_dsl(initial_dsl).unwrap_or_default();
        let formatted_dsl = circuit_to_dsl(&circuit);

        let code_editor = cx.new(|cx| {
            EditorState::new(window, cx).default_value(formatted_dsl)
        });
        let title_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("回路図タイトル")
                .default_value(circuit.title.clone())
        });
        let comp_id_input = cx.new(|cx| InputState::new(window, cx).placeholder("例: R1"));
        let comp_val_input = cx.new(|cx| InputState::new(window, cx).placeholder("例: 10kΩ"));
        let comp_lbl_input = cx.new(|cx| InputState::new(window, cx).placeholder("表示名"));

        let mut subscriptions = Vec::new();

        // 1. Live Code Editor -> Circuit synchronization
        subscriptions.push(cx.subscribe_in(
            &code_editor,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if this.suppress_editor_event {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    let src = state.read(cx).value().to_string();
                    match parse_dsl(&src) {
                        Ok(parsed) => {
                            this.dsl_error = None;
                            if parsed != this.circuit {
                                if !this.last_edit_from_code {
                                    this.history.push(this.circuit.clone());
                                    this.last_edit_from_code = true;
                                }
                                this.circuit = parsed;
                                this.prune_selection();
                                this.sync_inspector_inputs(window, cx);
                                this.status_message =
                                    "専用コードの変更を回路図へ反映しました".to_string();
                            }
                            cx.notify();
                        }
                        Err(err) => {
                            this.dsl_error = Some(err);
                            cx.notify();
                        }
                    }
                }
            },
        ));

        // 2. Title Input -> Circuit & Code synchronization
        subscriptions.push(cx.subscribe_in(
            &title_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if this.suppress_inspector_event {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    let new_title = state.read(cx).value().to_string();
                    if this.circuit.title != new_title {
                        this.circuit.title = new_title;
                        this.last_edit_from_code = false;
                        this.sync_circuit_to_editor(window, cx);
                        cx.notify();
                    }
                }
            },
        ));

        // 3. Component Value Input -> Live update
        subscriptions.push(cx.subscribe_in(
            &comp_val_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if this.suppress_inspector_event {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    if let Some(sel_id) = this.single_selected_component_id() {
                        let new_val = state.read(cx).value().to_string();
                        if let Some(comp) = this.circuit.get_component_mut(&sel_id) {
                            if comp.value != new_val {
                                comp.value = new_val;
                                this.last_edit_from_code = false;
                                this.sync_circuit_to_editor(window, cx);
                                cx.notify();
                            }
                        }
                    }
                }
            },
        ));

        // 4. Component Label Input -> Live update
        subscriptions.push(cx.subscribe_in(
            &comp_lbl_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if this.suppress_inspector_event {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    if let Some(sel_id) = this.single_selected_component_id() {
                        let new_lbl = state.read(cx).value().to_string();
                        if let Some(comp) = this.circuit.get_component_mut(&sel_id) {
                            if comp.label != new_lbl {
                                comp.label = new_lbl;
                                this.last_edit_from_code = false;
                                this.sync_circuit_to_editor(window, cx);
                                cx.notify();
                            }
                        }
                    }
                }
            },
        ));

        // 5. Component ID Input -> Commit on Enter or Blur to avoid mid-typing collisions
        subscriptions.push(cx.subscribe_in(
            &comp_id_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if this.suppress_inspector_event {
                    return;
                }
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_component_rename(state.clone(), window, cx);
                }
            },
        ));

        let canvas_focus = cx.focus_handle();
        window.focus(&canvas_focus, cx);

        let mut viewport = Viewport::default();
        viewport.fit_circuit(&circuit, 760.0, 560.0);

        Self {
            circuit,
            history: History::default(),
            viewport,
            tool: ToolMode::Select,
            palette_filter: None,
            selected_components: HashSet::new(),
            selected_wires: HashSet::new(),
            clipboard: ClipboardBuffer::default(),
            active_wire: Vec::new(),
            wire_started_from_select: false,
            wire_diagonal: false,
            shift_held_for_wire: false,
            wire_drag_start: None,
            drag: DragState::None,
            hover_grid: GridPoint::new(8, 8),
            hover_pin: None,
            canvas_focus,
            canvas_bounds: Rc::new(Cell::new(Bounds::new(
                point(px(245.0), px(88.0)),
                size(px(760.0), px(560.0)),
            ))),
            code_editor,
            dsl_error: None,
            suppress_editor_event: false,
            last_edit_from_code: false,
            show_dsl_help: false,
            title_input,
            comp_id_input,
            comp_val_input,
            comp_lbl_input,
            suppress_inspector_event: false,
            current_file: None,
            status_message: "準備完了 — 左パレットから素子を配置、または右エディタで専用コードを直接編集できます"
                .to_string(),
            _subscriptions: subscriptions,
        }
    }

    fn single_selected_component_id(&self) -> Option<String> {
        if self.selected_components.len() == 1 && self.selected_wires.is_empty() {
            self.selected_components.iter().next().cloned()
        } else {
            None
        }
    }

    fn prune_selection(&mut self) {
        let valid_c: HashSet<&str> = self.circuit.components.iter().map(|c| c.id.as_str()).collect();
        self.selected_components
            .retain(|id| valid_c.contains(id.as_str()));
        let valid_w: HashSet<u64> = self.circuit.wires.iter().map(|w| w.id).collect();
        self.selected_wires.retain(|id| valid_w.contains(id));
    }

    fn record_undo(&mut self) {
        self.history.push(self.circuit.clone());
        self.last_edit_from_code = false;
    }

    fn sync_circuit_to_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dsl = circuit_to_dsl(&self.circuit);
        self.dsl_error = None;
        self.suppress_editor_event = true;
        self.code_editor.update(cx, |editor, cx| {
            if editor.value().as_ref() != dsl {
                editor.set_value(dsl, window, cx);
            }
        });
        self.suppress_editor_event = false;
    }

    fn sync_inspector_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.suppress_inspector_event = true;
        let title_str = self.circuit.title.clone();
        self.title_input.update(cx, |inp, cx| {
            if inp.value().as_ref() != title_str {
                inp.set_value(title_str, window, cx);
            }
        });

        if let Some(cid) = self.single_selected_component_id() {
            if let Some(comp) = self.circuit.get_component(&cid).cloned() {
                self.comp_id_input.update(cx, |inp, cx| {
                    if inp.value().as_ref() != comp.id {
                        inp.set_value(comp.id.clone(), window, cx);
                    }
                });
                self.comp_val_input.update(cx, |inp, cx| {
                    if inp.value().as_ref() != comp.value {
                        inp.set_value(comp.value.clone(), window, cx);
                    }
                });
                self.comp_lbl_input.update(cx, |inp, cx| {
                    if inp.value().as_ref() != comp.label {
                        inp.set_value(comp.label.clone(), window, cx);
                    }
                });
            }
        }
        self.suppress_inspector_event = false;
    }

    fn commit_component_rename(
        &mut self,
        state: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(old_id) = self.single_selected_component_id() else {
            return;
        };
        let candidate: String = state
            .read(cx)
            .value()
            .trim()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if candidate.is_empty() || candidate == old_id {
            self.sync_inspector_inputs(window, cx);
            return;
        }
        if self.circuit.components.iter().any(|c| c.id == candidate) {
            self.status_message = format!("⚠ 素子ID `{candidate}` は既に使用されています");
            self.sync_inspector_inputs(window, cx);
            cx.notify();
            return;
        }
        self.record_undo();
        if let Some(comp) = self.circuit.get_component_mut(&old_id) {
            if comp.label == old_id {
                comp.label = candidate.clone();
            }
            comp.id = candidate.clone();
        }
        self.selected_components.remove(&old_id);
        self.selected_components.insert(candidate.clone());
        self.sync_inspector_inputs(window, cx);
        self.sync_circuit_to_editor(window, cx);
        self.status_message = format!("素子IDを `{old_id}` → `{candidate}` に変更しました");
        cx.notify();
    }

    fn window_to_canvas_local(&self, win_pos: Point<Pixels>) -> (f32, f32) {
        let b = self.canvas_bounds.get();
        (
            win_pos.x.as_f32() - b.origin.x.as_f32(),
            win_pos.y.as_f32() - b.origin.y.as_f32(),
        )
    }

    fn perform_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prev) = self.history.undo(&self.circuit) {
            self.circuit = prev;
            self.last_edit_from_code = false;
            self.prune_selection();
            self.sync_inspector_inputs(window, cx);
            self.sync_circuit_to_editor(window, cx);
            self.status_message = "元に戻しました (Undo)".to_string();
            cx.notify();
        }
    }

    fn perform_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.history.redo(&self.circuit) {
            self.circuit = next;
            self.last_edit_from_code = false;
            self.prune_selection();
            self.sync_inspector_inputs(window, cx);
            self.sync_circuit_to_editor(window, cx);
            self.status_message = "やり直しました (Redo)".to_string();
            cx.notify();
        }
    }

    fn rotate_selection_or_tool(&mut self, ccw: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let ToolMode::Place {
            kind,
            rotation,
            flip,
        } = self.tool
        {
            let next_rot = if ccw {
                rotation.rotate_ccw()
            } else {
                rotation.rotate_cw()
            };
            self.tool = ToolMode::Place {
                kind,
                rotation: next_rot,
                flip,
            };
            self.status_message = format!("配置角度を {}° に変更しました", next_rot.degrees());
            cx.notify();
            return;
        }
        if self.selected_components.is_empty() {
            return;
        }
        self.record_undo();
        for comp in &mut self.circuit.components {
            if self.selected_components.contains(&comp.id) {
                comp.rotation = if ccw {
                    comp.rotation.rotate_ccw()
                } else {
                    comp.rotation.rotate_cw()
                };
            }
        }
        self.sync_circuit_to_editor(window, cx);
        cx.notify();
    }

    fn rotate_selection_or_tool_45(&mut self, ccw: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let ToolMode::Place {
            kind,
            rotation,
            flip,
        } = self.tool
        {
            let next_rot = if ccw {
                rotation.rotate_ccw_45()
            } else {
                rotation.rotate_cw_45()
            };
            self.tool = ToolMode::Place {
                kind,
                rotation: next_rot,
                flip,
            };
            self.status_message = format!("配置角度を {}° に変更しました (45°刻み)", next_rot.degrees());
            cx.notify();
            return;
        }
        if self.selected_components.is_empty() {
            return;
        }
        self.record_undo();
        for comp in &mut self.circuit.components {
            if self.selected_components.contains(&comp.id) {
                comp.rotation = if ccw {
                    comp.rotation.rotate_ccw_45()
                } else {
                    comp.rotation.rotate_cw_45()
                };
            }
        }
        self.sync_circuit_to_editor(window, cx);
        cx.notify();
    }

    fn flip_selection_or_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let ToolMode::Place {
            kind,
            rotation,
            flip,
        } = self.tool
        {
            self.tool = ToolMode::Place {
                kind,
                rotation,
                flip: !flip,
            };
            self.status_message = format!("配置反転: {}", if !flip { "ON" } else { "OFF" });
            cx.notify();
            return;
        }
        if self.selected_components.is_empty() {
            return;
        }
        self.record_undo();
        for comp in &mut self.circuit.components {
            if self.selected_components.contains(&comp.id) {
                comp.flip = !comp.flip;
            }
        }
        self.sync_circuit_to_editor(window, cx);
        cx.notify();
    }

    fn delete_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_components.is_empty() && self.selected_wires.is_empty() {
            return;
        }
        self.record_undo();
        let c_cnt = self.selected_components.len();
        let w_cnt = self.selected_wires.len();
        self.circuit
            .components
            .retain(|c| !self.selected_components.contains(&c.id));
        self.circuit
            .wires
            .retain(|w| !self.selected_wires.contains(&w.id));
        self.selected_components.clear();
        self.selected_wires.clear();
        self.sync_inspector_inputs(window, cx);
        self.sync_circuit_to_editor(window, cx);
        self.status_message = format!("削除しました (素子 {c_cnt}個, 配線 {w_cnt}本)");
        cx.notify();
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let comps: Vec<Component> = self
            .circuit
            .components
            .iter()
            .filter(|c| self.selected_components.contains(&c.id))
            .cloned()
            .collect();
        let wires: Vec<Wire> = self
            .circuit
            .wires
            .iter()
            .filter(|w| self.selected_wires.contains(&w.id))
            .cloned()
            .collect();
        if comps.is_empty() && wires.is_empty() {
            return;
        }
        self.status_message =
            format!("コピーしました (素子 {}個, 配線 {}本)", comps.len(), wires.len());
        self.clipboard = ClipboardBuffer {
            components: comps,
            wires,
        };
        cx.notify();
    }

    fn paste_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.clipboard.components.is_empty() && self.clipboard.wires.is_empty() {
            return;
        }
        self.record_undo();
        self.selected_components.clear();
        self.selected_wires.clear();

        let offset_dx = 2;
        let offset_dy = 2;

        let mut new_comps = Vec::new();
        for mut c in self.clipboard.components.clone() {
            let old_id = c.id.clone();
            let new_id = self.circuit.next_component_id(c.kind);
            if c.label == old_id {
                c.label = new_id.clone();
            }
            c.id = new_id.clone();
            c.pos = c.pos.offset(offset_dx, offset_dy);
            self.circuit.components.push(c.clone());
            self.selected_components.insert(new_id);
            new_comps.push(c);
        }

        let mut new_wires = Vec::new();
        for w in &self.clipboard.wires {
            let shifted: Vec<GridPoint> = w
                .points
                .iter()
                .map(|p| p.offset(offset_dx, offset_dy))
                .collect();
            if let Some(wid) = self.circuit.add_wire(shifted.clone()) {
                self.selected_wires.insert(wid);
                if let Some(added) = self.circuit.wires.iter().find(|x| x.id == wid) {
                    new_wires.push(added.clone());
                }
            }
        }

        // Advance clipboard so consecutive Ctrl+V cascades neatly
        self.clipboard = ClipboardBuffer {
            components: new_comps,
            wires: new_wires,
        };

        self.sync_inspector_inputs(window, cx);
        self.sync_circuit_to_editor(window, cx);
        self.status_message = "貼り付けました".to_string();
        cx.notify();
    }

    fn nudge_selection(&mut self, dx: i32, dy: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_components.is_empty() && self.selected_wires.is_empty() {
            return;
        }
        self.record_undo();
        for c in &mut self.circuit.components {
            if self.selected_components.contains(&c.id) {
                c.pos = c.pos.offset(dx, dy);
            }
        }
        for w in &mut self.circuit.wires {
            if self.selected_wires.contains(&w.id) {
                for pt in &mut w.points {
                    *pt = pt.offset(dx, dy);
                }
            }
        }
        self.sync_circuit_to_editor(window, cx);
        cx.notify();
    }

    fn toggle_standard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_undo();
        self.circuit.standard = self.circuit.standard.toggle();
        self.sync_circuit_to_editor(window, cx);
        self.status_message = format!(
            "回路図記号規格を「{}」に切り替えました",
            self.circuit.standard.display_name()
        );
        cx.notify();
    }

    fn fit_view(&mut self, cx: &mut Context<Self>) {
        let b = self.canvas_bounds.get();
        self.viewport
            .fit_circuit(&self.circuit, b.size.width.as_f32(), b.size.height.as_f32());
        cx.notify();
    }

    fn load_sample(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sample) = SAMPLES.get(idx) else {
            return;
        };
        if let Ok(parsed) = parse_dsl(sample.dsl) {
            self.record_undo();
            self.circuit = parsed;
            self.selected_components.clear();
            self.selected_wires.clear();
            self.active_wire.clear();
            self.tool = ToolMode::Select;
            self.current_file = None;
            let b = self.canvas_bounds.get();
            self.viewport
                .fit_circuit(&self.circuit, b.size.width.as_f32(), b.size.height.as_f32());
            self.sync_inspector_inputs(window, cx);
            self.sync_circuit_to_editor(window, cx);
            self.status_message = format!("サンプル「{}」を読み込みました", sample.name);
            window.focus(&self.canvas_focus, cx);
            cx.notify();
        }
    }

    fn new_circuit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_undo();
        self.circuit = Circuit::new();
        self.selected_components.clear();
        self.selected_wires.clear();
        self.active_wire.clear();
        self.tool = ToolMode::Select;
        self.current_file = None;
        self.viewport = Viewport::default();
        self.sync_inspector_inputs(window, cx);
        self.sync_circuit_to_editor(window, cx);
        self.status_message = "新規回路図を作成しました".to_string();
        window.focus(&self.canvas_focus, cx);
        cx.notify();
    }

    fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("回路図ファイルを開く")
                .add_filter("Kairozu 回路図 / JSON", &["krz", "json", "txt"])
                .pick_file()
                .await
            else {
                return;
            };
            let path = file.path().to_path_buf();
            let read_res = std::fs::read_to_string(&path);
            let _ = this.update_in(cx, |this, window, cx| {
                match read_res {
                    Ok(content) => {
                        let is_json = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                            || content.trim_start().starts_with('{');

                        let loaded = if is_json {
                            circuit_from_json(&content)
                        } else {
                            parse_dsl(&content).map_err(|e| anyhow::anyhow!("{e}"))
                        };

                        match loaded {
                            Ok(circ) => {
                                this.record_undo();
                                this.circuit = circ;
                                this.selected_components.clear();
                                this.selected_wires.clear();
                                this.active_wire.clear();
                                this.wire_drag_start = None;
                                this.current_file = Some(path.clone());
                                let b = this.canvas_bounds.get();
                                this.viewport.fit_circuit(
                                    &this.circuit,
                                    b.size.width.as_f32(),
                                    b.size.height.as_f32(),
                                );
                                this.sync_inspector_inputs(window, cx);
                                this.sync_circuit_to_editor(window, cx);
                                this.status_message =
                                    format!("✓ 読み込みました: {}", path.display());
                            }
                            Err(err) => {
                                this.status_message = format!("⚠ 読込エラー: {err}");
                            }
                        }
                    }
                    Err(err) => {
                        this.status_message = format!("⚠ ファイルを開けませんでした: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_krz_dialog(&mut self, cx: &mut Context<Self>) {
        let default_name = format!("{}.krz", sanitize_filename(&self.circuit.title));
        let dsl = circuit_to_dsl(&self.circuit);
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("専用コード (.krz) で保存")
                .set_file_name(&default_name)
                .add_filter("Kairozu Circuit Code (.krz)", &["krz"])
                .save_file()
                .await
            else {
                return;
            };
            let path = file.path().to_path_buf();
            let write_res = std::fs::write(&path, dsl);
            let _ = this.update(cx, |this, cx| {
                match write_res {
                    Ok(()) => {
                        this.current_file = Some(path.clone());
                        this.status_message = format!("✓ 保存しました: {}", path.display());
                    }
                    Err(err) => {
                        this.status_message = format!("⚠ 保存エラー: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_json_dialog(&mut self, cx: &mut Context<Self>) {
        let default_name = format!("{}.json", sanitize_filename(&self.circuit.title));
        let json_res = circuit_to_json(&self.circuit);
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("JSONプロジェクトとして保存")
                .set_file_name(&default_name)
                .add_filter("JSON Project (.json)", &["json"])
                .save_file()
                .await
            else {
                return;
            };
            let path = file.path().to_path_buf();
            let write_res = json_res.and_then(|j| Ok(std::fs::write(&path, j)?));
            let _ = this.update(cx, |this, cx| {
                match write_res {
                    Ok(()) => {
                        this.status_message = format!("✓ JSONを保存しました: {}", path.display());
                    }
                    Err(err) => {
                        this.status_message = format!("⚠ JSON保存エラー: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_svg_dialog(&mut self, cx: &mut Context<Self>) {
        let default_name = format!("{}.svg", sanitize_filename(&self.circuit.title));
        let svg = export_svg(&self.circuit, &ExportOptions::default());
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("SVGベクター画像としてエクスポート")
                .set_file_name(&default_name)
                .add_filter("SVG Vector Image (.svg)", &["svg"])
                .save_file()
                .await
            else {
                return;
            };
            let path = file.path().to_path_buf();
            let write_res = std::fs::write(&path, svg);
            let _ = this.update(cx, |this, cx| {
                match write_res {
                    Ok(()) => {
                        this.status_message = format!("✓ SVGを出力しました: {}", path.display());
                    }
                    Err(err) => {
                        this.status_message = format!("⚠ SVG出力エラー: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_png_dialog(&mut self, cx: &mut Context<Self>) {
        let default_name = format!("{}.png", sanitize_filename(&self.circuit.title));
        let circuit = self.circuit.clone();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("高解像度PNG画像としてエクスポート")
                .set_file_name(&default_name)
                .add_filter("PNG Image (.png)", &["png"])
                .save_file()
                .await
            else {
                return;
            };
            let path = file.path().to_path_buf();
            let path_for_write = path.clone();
            let write_res = bg
                .spawn(async move {
                    let bytes = export_png_bytes(&circuit, &ExportOptions::default(), 3.0)?;
                    std::fs::write(&path_for_write, bytes)?;
                    Ok::<(), anyhow::Error>(())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match write_res {
                    Ok(()) => {
                        this.status_message =
                            format!("✓ 高解像度PNG (3x) を出力しました: {}", path.display());
                    }
                    Err(err) => {
                        this.status_message = format!("⚠ PNG出力エラー: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn commit_active_wire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wire_drag_start = None;
        let pts = std::mem::take(&mut self.active_wire);
        if pts.len() >= 2 {
            self.record_undo();
            if let Some(wid) = self.circuit.add_wire(pts) {
                self.selected_components.clear();
                self.selected_wires.clear();
                self.selected_wires.insert(wid);
                self.sync_inspector_inputs(window, cx);
                self.sync_circuit_to_editor(window, cx);
                self.status_message = "配線を追加しました".to_string();
            }
        }
        if self.wire_started_from_select {
            self.wire_started_from_select = false;
            self.tool = ToolMode::Select;
        }
    }

    fn convert_selected_wires(&mut self, make_diagonal: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_wires.is_empty() {
            return;
        }
        let mut changed = false;
        let mut next_circuit = self.circuit.clone();
        for w in &mut next_circuit.wires {
            if !self.selected_wires.contains(&w.id) || w.points.len() < 2 {
                continue;
            }
            let start = w.points[0];
            let end = *w.points.last().unwrap();
            if start == end {
                continue;
            }
            let new_pts = if make_diagonal {
                vec![start, end]
            } else if start.x != end.x && start.y != end.y {
                let corner = if (end.x - start.x).abs() >= (end.y - start.y).abs() {
                    GridPoint::new(end.x, start.y)
                } else {
                    GridPoint::new(start.x, end.y)
                };
                vec![start, corner, end]
            } else {
                continue;
            };
            if new_pts != w.points {
                w.points = new_pts;
                changed = true;
            }
        }
        if changed {
            self.record_undo();
            self.circuit = next_circuit;
            self.sync_circuit_to_editor(window, cx);
            self.status_message = if make_diagonal {
                "選択中の配線を斜め直線に変換しました"
            } else {
                "選択中の配線を直交配線に変換しました"
            }
            .to_string();
            cx.notify();
        }
    }

    fn handle_canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.canvas_focus, cx);
        let (lx, ly) = self.window_to_canvas_local(event.position);
        let (gx, gy) = self.viewport.local_px_to_grid_f32(lx, ly);
        let snapped = self.viewport.local_px_to_snapped_grid(lx, ly);
        let pin_hit = hit_test_pin(&self.circuit, gx, gy, 0.38);
        self.hover_grid = snapped;
        self.hover_pin = pin_hit;

        match event.button {
            MouseButton::Middle => {
                self.drag = DragState::Panning {
                    start_px: (lx, ly),
                    orig_pan: (self.viewport.pan_x, self.viewport.pan_y),
                };
            }
            MouseButton::Right => {
                if !self.active_wire.is_empty() {
                    self.commit_active_wire(window, cx);
                } else if !matches!(self.tool, ToolMode::Select) {
                    self.tool = ToolMode::Select;
                    self.status_message = "選択ツールに戻りました".to_string();
                } else {
                    self.drag = DragState::Panning {
                        start_px: (lx, ly),
                        orig_pan: (self.viewport.pan_x, self.viewport.pan_y),
                    };
                }
            }
            MouseButton::Left => match self.tool {
                ToolMode::Place {
                    kind,
                    rotation,
                    flip,
                } => {
                    self.record_undo();
                    let id = self.circuit.next_component_id(kind);
                    let mut comp = Component::new(id.clone(), kind, snapped);
                    comp.rotation = rotation;
                    comp.flip = flip;
                    self.circuit.components.push(comp);
                    self.selected_components.clear();
                    self.selected_wires.clear();
                    self.selected_components.insert(id.clone());
                    self.sync_inspector_inputs(window, cx);
                    self.sync_circuit_to_editor(window, cx);
                    self.status_message = format!(
                        "{} `{id}` を ({}, {}) に配置しました (右クリック/Escで終了)",
                        kind.display_name(),
                        snapped.x,
                        snapped.y
                    );
                }
                ToolMode::Wire => {
                    let target = pin_hit.unwrap_or(snapped);
                    let use_diag = self.wire_diagonal ^ event.modifiers.shift;
                    if let Some(&last) = self.active_wire.last() {
                        if target == last || event.click_count >= 2 {
                            if target != last {
                                if !use_diag && target.x != last.x && target.y != last.y {
                                    let corner = if (target.x - last.x).abs()
                                        >= (target.y - last.y).abs()
                                    {
                                        GridPoint::new(target.x, last.y)
                                    } else {
                                        GridPoint::new(last.x, target.y)
                                    };
                                    self.active_wire.push(corner);
                                }
                                self.active_wire.push(target);
                            }
                            self.commit_active_wire(window, cx);
                        } else {
                            if !use_diag && target.x != last.x && target.y != last.y {
                                let corner =
                                    if (target.x - last.x).abs() >= (target.y - last.y).abs() {
                                        GridPoint::new(target.x, last.y)
                                    } else {
                                        GridPoint::new(last.x, target.y)
                                    };
                                self.active_wire.push(corner);
                            }
                            self.active_wire.push(target);
                            if pin_hit.is_some() {
                                self.commit_active_wire(window, cx);
                            }
                        }
                    } else {
                        self.active_wire.push(target);
                        self.wire_drag_start = Some(target);
                        self.status_message = if use_diag {
                            "斜め配線中: ドラッグして離すか終点をクリック (D/Shiftで直交切替 / ダブルクリック・右クリックで確定)"
                        } else {
                            "配線中: ドラッグして離すか次の角・ピンをクリック (D/Shiftで斜め配線 / ダブルクリック・右クリックで確定)"
                        }
                        .to_string();
                    }
                }
                ToolMode::Select => {
                    // Quick-start wire when clicking directly on a component pin (without Shift)
                    if let Some(pin_pt) = pin_hit
                        && !event.modifiers.shift
                    {
                        self.tool = ToolMode::Wire;
                        self.wire_started_from_select = true;
                        self.active_wire = vec![pin_pt];
                        self.wire_drag_start = Some(pin_pt);
                        self.status_message =
                            "ピンから配線開始: ドラッグまたはクリックで接続 (D/Shiftで斜め配線 / Escでキャンセル)"
                                .to_string();
                        cx.notify();
                        return;
                    }

                    if let Some(cid) = hit_test_component(&self.circuit, gx, gy) {
                        if event.modifiers.shift {
                            if !self.selected_components.remove(&cid) {
                                self.selected_components.insert(cid);
                            }
                        } else if !self.selected_components.contains(&cid) {
                            self.selected_components.clear();
                            self.selected_wires.clear();
                            self.selected_components.insert(cid);
                        }
                        self.sync_inspector_inputs(window, cx);
                        self.drag = DragState::MovingSelection {
                            start_grid: snapped,
                            orig_circuit: self.circuit.clone(),
                            moved: false,
                        };
                    } else if let Some(wid) = hit_test_wire(&self.circuit, gx, gy, 0.34) {
                        if event.modifiers.shift {
                            if !self.selected_wires.remove(&wid) {
                                self.selected_wires.insert(wid);
                            }
                        } else if !self.selected_wires.contains(&wid) {
                            self.selected_components.clear();
                            self.selected_wires.clear();
                            self.selected_wires.insert(wid);
                        }
                        self.sync_inspector_inputs(window, cx);
                        self.drag = DragState::MovingSelection {
                            start_grid: snapped,
                            orig_circuit: self.circuit.clone(),
                            moved: false,
                        };
                    } else {
                        if !event.modifiers.shift {
                            self.selected_components.clear();
                            self.selected_wires.clear();
                            self.sync_inspector_inputs(window, cx);
                        }
                        self.drag = DragState::Marquee {
                            start_grid: (gx, gy),
                            cur_grid: (gx, gy),
                            additive: event.modifiers.shift,
                        };
                    }
                }
            },
            _ => {}
        }
        cx.notify();
    }

    fn handle_canvas_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (lx, ly) = self.window_to_canvas_local(event.position);
        let (gx, gy) = self.viewport.local_px_to_grid_f32(lx, ly);
        let snapped = self.viewport.local_px_to_snapped_grid(lx, ly);
        self.hover_grid = snapped;
        self.hover_pin = hit_test_pin(&self.circuit, gx, gy, 0.38);
        self.shift_held_for_wire = event.modifiers.shift;

        match &mut self.drag {
            DragState::None => {}
            DragState::Panning { start_px, orig_pan } => {
                self.viewport.pan_x = orig_pan.0 + (lx - start_px.0);
                self.viewport.pan_y = orig_pan.1 + (ly - start_px.1);
            }
            DragState::MovingSelection {
                start_grid,
                orig_circuit,
                moved,
            } => {
                if !event.dragging() {
                    self.drag = DragState::None;
                    return;
                }
                let dx = snapped.x - start_grid.x;
                let dy = snapped.y - start_grid.y;
                if dx != 0 || dy != 0 || *moved {
                    if !*moved {
                        self.history.push(orig_circuit.clone());
                        self.last_edit_from_code = false;
                        *moved = true;
                    }
                    let orig_map: HashMap<&str, GridPoint> = orig_circuit
                        .components
                        .iter()
                        .map(|c| (c.id.as_str(), c.pos))
                        .collect();
                    for comp in &mut self.circuit.components {
                        if self.selected_components.contains(&comp.id)
                            && let Some(&opos) = orig_map.get(comp.id.as_str())
                        {
                            comp.pos = opos.offset(dx, dy);
                        }
                    }
                    let orig_wires: HashMap<u64, &Vec<GridPoint>> =
                        orig_circuit.wires.iter().map(|w| (w.id, &w.points)).collect();
                    for w in &mut self.circuit.wires {
                        if self.selected_wires.contains(&w.id)
                            && let Some(opts) = orig_wires.get(&w.id)
                        {
                            w.points = opts.iter().map(|p| p.offset(dx, dy)).collect();
                        }
                    }
                    self.sync_circuit_to_editor(window, cx);
                }
            }
            DragState::Marquee {
                start_grid,
                cur_grid,
                additive,
            } => {
                if !event.dragging() {
                    self.drag = DragState::None;
                    return;
                }
                *cur_grid = (gx, gy);
                let min_x = start_grid.0.min(gx);
                let max_x = start_grid.0.max(gx);
                let min_y = start_grid.1.min(gy);
                let max_y = start_grid.1.max(gy);

                if !*additive {
                    self.selected_components.clear();
                    self.selected_wires.clear();
                }
                for comp in &self.circuit.components {
                    let (cx0, cy0, cx1, cy1) = comp.hit_bounds_grid();
                    if cx1 >= min_x && cx0 <= max_x && cy1 >= min_y && cy0 <= max_y {
                        self.selected_components.insert(comp.id.clone());
                    }
                }
                for w in &self.circuit.wires {
                    if w.points.iter().all(|p| {
                        let px = p.x as f32;
                        let py = p.y as f32;
                        px >= min_x && px <= max_x && py >= min_y && py <= max_y
                    }) {
                        self.selected_wires.insert(w.id);
                    }
                }
            }
        }
        cx.notify();
    }

    fn handle_canvas_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left
            && let Some(start) = self.wire_drag_start.take()
            && matches!(self.tool, ToolMode::Wire)
            && self.active_wire.len() == 1
        {
            let (lx, ly) = self.window_to_canvas_local(event.position);
            let (gx, gy) = self.viewport.local_px_to_grid_f32(lx, ly);
            let snapped = self.viewport.local_px_to_snapped_grid(lx, ly);
            let pin_hit = hit_test_pin(&self.circuit, gx, gy, 0.38);
            let target = pin_hit.unwrap_or(snapped);
            if target != start {
                let use_diag = self.wire_diagonal ^ event.modifiers.shift;
                if !use_diag && target.x != start.x && target.y != start.y {
                    let corner = if (target.x - start.x).abs() >= (target.y - start.y).abs() {
                        GridPoint::new(target.x, start.y)
                    } else {
                        GridPoint::new(start.x, target.y)
                    };
                    self.active_wire.push(corner);
                }
                self.active_wire.push(target);
                self.commit_active_wire(window, cx);
                cx.notify();
                return;
            }
        }
        if !matches!(self.drag, DragState::None) {
            self.drag = DragState::None;
            self.sync_inspector_inputs(window, cx);
            cx.notify();
        }
    }

    fn handle_canvas_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (lx, ly) = self.window_to_canvas_local(event.position);
        let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
        if dy.abs() > 0.01 {
            let factor = if dy > 0.0 { 1.12 } else { 1.0 / 1.12 };
            self.viewport.zoom_around(factor, lx, ly);
            cx.notify();
        }
    }

    fn handle_canvas_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.canvas_focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.to_ascii_lowercase();
        let ctrl = event.keystroke.modifiers.secondary(cx) || event.keystroke.modifiers.control;
        let shift = event.keystroke.modifiers.shift;

        if ctrl {
            match key.as_str() {
                "z" => {
                    if shift {
                        self.perform_redo(window, cx);
                    } else {
                        self.perform_undo(window, cx);
                    }
                }
                "y" => self.perform_redo(window, cx),
                "c" => self.copy_selection(cx),
                "v" => self.paste_clipboard(window, cx),
                "d" => {
                    self.copy_selection(cx);
                    self.paste_clipboard(window, cx);
                }
                "a" => {
                    self.selected_components =
                        self.circuit.components.iter().map(|c| c.id.clone()).collect();
                    self.selected_wires = self.circuit.wires.iter().map(|w| w.id).collect();
                    self.sync_inspector_inputs(window, cx);
                    cx.notify();
                }
                "s" => self.save_krz_dialog(cx),
                "o" => self.open_file_dialog(window, cx),
                "e" => self.export_svg_dialog(cx),
                _ => {}
            }
            return;
        }

        match key.as_str() {
            "escape" => {
                if !self.active_wire.is_empty() {
                    self.active_wire.clear();
                    if self.wire_started_from_select {
                        self.wire_started_from_select = false;
                        self.tool = ToolMode::Select;
                    }
                    self.status_message = "配線をキャンセルしました".to_string();
                } else if !matches!(self.tool, ToolMode::Select) {
                    self.tool = ToolMode::Select;
                    self.status_message = "選択ツールに切り替えました".to_string();
                } else {
                    self.selected_components.clear();
                    self.selected_wires.clear();
                    self.sync_inspector_inputs(window, cx);
                }
                cx.notify();
            }
            "enter" => {
                if !self.active_wire.is_empty() {
                    self.commit_active_wire(window, cx);
                    cx.notify();
                }
            }
            "delete" | "backspace" => self.delete_selection(window, cx),
            "r" => self.rotate_selection_or_tool(shift, window, cx),
            "e" => self.rotate_selection_or_tool_45(shift, window, cx),
            "f" | "m" => self.flip_selection_or_tool(window, cx),
            "d" => {
                if matches!(self.tool, ToolMode::Wire) {
                    self.wire_diagonal = !self.wire_diagonal;
                } else {
                    self.active_wire.clear();
                    self.wire_drag_start = None;
                    self.wire_started_from_select = false;
                    self.tool = ToolMode::Wire;
                    self.wire_diagonal = true;
                }
                self.status_message = if self.wire_diagonal {
                    "斜め配線ツール (D): ドラッグまたはクリックで斜めに導線を引けます"
                } else {
                    "直交配線ツール (W): 水平・垂直の自動折り曲げ配線"
                }
                .to_string();
                cx.notify();
            }
            "w" => {
                self.active_wire.clear();
                self.wire_drag_start = None;
                self.wire_started_from_select = false;
                self.tool = ToolMode::Wire;
                self.wire_diagonal = false;
                self.status_message = "直交配線ツール (W): 始点をクリックまたはドラッグしてください".to_string();
                cx.notify();
            }
            "v" => {
                self.active_wire.clear();
                self.wire_started_from_select = false;
                self.tool = ToolMode::Select;
                self.status_message = "選択ツール (V)".to_string();
                cx.notify();
            }
            "g" => {
                self.viewport.show_grid = !self.viewport.show_grid;
                cx.notify();
            }
            "j" => self.toggle_standard(window, cx),
            "up" => self.nudge_selection(0, -1, window, cx),
            "down" => self.nudge_selection(0, 1, window, cx),
            "left" => self.nudge_selection(-1, 0, window, cx),
            "right" => self.nudge_selection(1, 0, window, cx),
            _ => {}
        }
    }

    fn render_top_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_select = matches!(self.tool, ToolMode::Select);
        let is_wire_ortho = matches!(self.tool, ToolMode::Wire) && !self.wire_diagonal;
        let is_wire_diag = matches!(self.tool, ToolMode::Wire) && self.wire_diagonal;
        let has_sel = !self.selected_components.is_empty() || !self.selected_wires.is_empty();
        let std_label = format!("規格: {}", self.circuit.standard.display_name());
        let zoom_pct = format!("{:.0}%", self.viewport.zoom * 100.0);

        div()
            .flex()
            .flex_col()
            .w_full()
            .bg(rgb(0xF8FAFC))
            .border_b_1()
            .border_color(rgb(0xE2E8F0))
            // Row 1: File, History, View & Export
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(6.0))
                                    .bg(rgb(0x0F172A))
                                    .text_color(rgb(0xFFFFFF))
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child("⚡ Kairozu"),
                            )
                            .child(
                                Button::new("btn-new")
                                    .small()
                                    .ghost()
                                    .label("新規")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.new_circuit(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-open")
                                    .small()
                                    .outline()
                                    .label("開く")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_file_dialog(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-save-krz")
                                    .small()
                                    .outline()
                                    .label("保存(.krz)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_krz_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-save-json")
                                    .small()
                                    .ghost()
                                    .label("JSON保存")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_json_dialog(cx);
                                    })),
                            )
                            .child(div().w(px(1.0)).h(px(18.0)).bg(rgb(0xCBD5E1)))
                            .child(
                                Button::new("btn-undo")
                                    .small()
                                    .ghost()
                                    .disabled(!self.history.can_undo())
                                    .label("↶ 戻す")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.perform_undo(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-redo")
                                    .small()
                                    .ghost()
                                    .disabled(!self.history.can_redo())
                                    .label("↷ やり直し")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.perform_redo(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("btn-standard")
                                    .small()
                                    .info()
                                    .outline()
                                    .label(std_label)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_standard(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-grid")
                                    .small()
                                    .ghost()
                                    .label(if self.viewport.show_grid {
                                        "グリッド: ON"
                                    } else {
                                        "グリッド: OFF"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.viewport.show_grid = !this.viewport.show_grid;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("btn-zoom-out")
                                    .small()
                                    .ghost()
                                    .label("−")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let b = this.canvas_bounds.get();
                                        this.viewport.zoom_around(
                                            1.0 / 1.18,
                                            b.size.width.as_f32() * 0.5,
                                            b.size.height.as_f32() * 0.5,
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("btn-fit")
                                    .small()
                                    .ghost()
                                    .label(zoom_pct)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.fit_view(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-zoom-in")
                                    .small()
                                    .ghost()
                                    .label("＋")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let b = this.canvas_bounds.get();
                                        this.viewport.zoom_around(
                                            1.18,
                                            b.size.width.as_f32() * 0.5,
                                            b.size.height.as_f32() * 0.5,
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(div().w(px(1.0)).h(px(18.0)).bg(rgb(0xCBD5E1)))
                            .child(
                                Button::new("btn-exp-svg")
                                    .small()
                                    .primary()
                                    .label("SVG出力")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_svg_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-exp-png")
                                    .small()
                                    .success()
                                    .label("PNG出力")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_png_dialog(cx);
                                    })),
                            ),
                    ),
            )
            // Row 2: Drawing Tools (Select / Orthogonal Wire / Diagonal Wire / Transform) & Samples
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_1()
                    .gap_2()
                    .bg(rgb(0xF1F5F9))
                    .border_t_1()
                    .border_color(rgb(0xE2E8F0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child({
                                let b = Button::new("tool-select").xsmall().label("選択 (V)");
                                let b = if is_select { b.primary() } else { b.outline() };
                                b.on_click(cx.listener(|this, _, window, cx| {
                                    this.active_wire.clear();
                                    this.wire_drag_start = None;
                                    this.tool = ToolMode::Select;
                                    window.focus(&this.canvas_focus, cx);
                                    cx.notify();
                                }))
                            })
                            .child({
                                let b = Button::new("tool-wire").xsmall().label("直交配線 (W)");
                                let b = if is_wire_ortho {
                                    b.primary()
                                } else {
                                    b.outline()
                                };
                                b.on_click(cx.listener(|this, _, window, cx| {
                                    this.active_wire.clear();
                                    this.wire_drag_start = None;
                                    this.wire_started_from_select = false;
                                    this.wire_diagonal = false;
                                    this.tool = ToolMode::Wire;
                                    this.status_message =
                                        "直交配線ツール (W): ドラッグまたはクリックで配線 (Shiftで一時的に斜め線)"
                                            .to_string();
                                    window.focus(&this.canvas_focus, cx);
                                    cx.notify();
                                }))
                            })
                            .child({
                                let b =
                                    Button::new("tool-wire-diag").xsmall().label("斜め配線 (D)");
                                let b = if is_wire_diag {
                                    b.primary()
                                } else {
                                    b.outline()
                                };
                                b.on_click(cx.listener(|this, _, window, cx| {
                                    this.active_wire.clear();
                                    this.wire_drag_start = None;
                                    this.wire_started_from_select = false;
                                    this.wire_diagonal = true;
                                    this.tool = ToolMode::Wire;
                                    this.status_message =
                                        "斜め配線ツール (D): ドラッグまたはクリックで斜めに導線を引けます (右クリック/ダブルクリックで確定)"
                                            .to_string();
                                    window.focus(&this.canvas_focus, cx);
                                    cx.notify();
                                }))
                            })
                            .child(div().w(px(1.0)).h(px(16.0)).bg(rgb(0xCBD5E1)))
                            .child(
                                Button::new("btn-rot")
                                    .xsmall()
                                    .outline()
                                    .disabled(
                                        self.selected_components.is_empty()
                                            && !matches!(self.tool, ToolMode::Place { .. }),
                                    )
                                    .label("90° (R)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.rotate_selection_or_tool(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-rot-45")
                                    .xsmall()
                                    .outline()
                                    .disabled(
                                        self.selected_components.is_empty()
                                            && !matches!(self.tool, ToolMode::Place { .. }),
                                    )
                                    .label("45° (E)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.rotate_selection_or_tool_45(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-flip")
                                    .xsmall()
                                    .outline()
                                    .disabled(
                                        self.selected_components.is_empty()
                                            && !matches!(self.tool, ToolMode::Place { .. }),
                                    )
                                    .label("反転 (F)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.flip_selection_or_tool(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-dup")
                                    .xsmall()
                                    .ghost()
                                    .disabled(!has_sel)
                                    .label("複製")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_selection(cx);
                                        this.paste_clipboard(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-del")
                                    .xsmall()
                                    .danger()
                                    .outline()
                                    .disabled(!has_sel)
                                    .label("削除")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.delete_selection(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x475569))
                                    .mr_1()
                                    .child("サンプル:"),
                            )
                            .children(SAMPLES.iter().enumerate().map(|(idx, s)| {
                                Button::new(("sample-btn", idx))
                                    .xsmall()
                                    .outline()
                                    .label(s.name)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.load_sample(idx, window, cx);
                                    }))
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_place_kind = match self.tool {
            ToolMode::Place { kind, .. } => Some(kind),
            _ => None,
        };

        let cat_pills = [
            (None, "すべて"),
            (Some(ComponentCategory::Passive), "受動"),
            (Some(ComponentCategory::Sources), "電源"),
            (Some(ComponentCategory::Semiconductors), "半導体"),
            (Some(ComponentCategory::Logic), "論理"),
            (Some(ComponentCategory::Sequence), "シーケンス"),
            (Some(ComponentCategory::SwitchesMeters), "計器・他"),
        ];

        let mut list_items: Vec<AnyElement> = Vec::new();
        for &cat in ComponentCategory::ALL {
            if self.palette_filter.is_some_and(|f| f != cat) {
                continue;
            }
            list_items.push(
                div()
                    .mt_2()
                    .mb_1()
                    .px_2()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x475569))
                    .child(cat.display_name())
                    .into_any_element(),
            );

            for &kind in ComponentKind::ALL {
                if kind.category() != cat {
                    continue;
                }
                let is_active = active_place_kind == Some(kind);
                let row_bg = if is_active {
                    rgb(0xDBEAFE)
                } else {
                    rgb(0xFFFFFF)
                };
                let border_col = if is_active {
                    rgb(0x2563EB)
                } else {
                    rgb(0xE2E8F0)
                };

                list_items.push(
                    div()
                        .id(SharedString::from(format!("pal-{}", kind.dsl_keyword())))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1p5()
                        .mb_1()
                        .rounded(px(6.0))
                        .bg(row_bg)
                        .border_1()
                        .border_color(border_col)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.active_wire.clear();
                            if matches!(this.tool, ToolMode::Place { kind: k, .. } if k == kind) {
                                this.tool = ToolMode::Select;
                            } else {
                                this.tool = ToolMode::Place {
                                    kind,
                                    rotation: Rotation::R0,
                                    flip: false,
                                };
                                this.status_message = format!(
                                    "配置モード: {} — キャンバスをクリックして配置 (R:回転 / F:反転 / Esc:終了)",
                                    kind.display_name()
                                );
                            }
                            window.focus(&this.canvas_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(36.0))
                                        .py_0p5()
                                        .rounded(px(4.0))
                                        .bg(if is_active {
                                            rgb(0x2563EB)
                                        } else {
                                            rgb(0xF1F5F9)
                                        })
                                        .text_color(if is_active {
                                            rgb(0xFFFFFF)
                                        } else {
                                            rgb(0x0F172A)
                                        })
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .flex()
                                        .justify_center()
                                        .child(kind.short_badge()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x1E293B))
                                        .child(kind.display_name()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x64748B))
                                .child(kind.dsl_keyword()),
                        )
                        .into_any_element(),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xF8FAFC))
            .border_r_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(0xE2E8F0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x0F172A))
                            .mb_1p5()
                            .child("素子ライブラリ (クリックで配置)"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(cat_pills.into_iter().enumerate().map(|(i, (cat, lbl))| {
                                let selected = self.palette_filter == cat;
                                let b = Button::new(("cat-pill", i)).xsmall().label(lbl);
                                let b = if selected { b.primary() } else { b.ghost() };
                                b.on_click(cx.listener(move |this, _, _, cx| {
                                    this.palette_filter = cat;
                                    cx.notify();
                                }))
                            })),
                    ),
            )
            .child(
                div()
                    .id("palette-scroll-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_2()
                    .py_1()
                    .children(list_items),
            )
            .into_any_element()
    }

    fn render_center_canvas(&self, cx: &mut Context<Self>) -> AnyElement {
        let marquee_grid = match self.drag {
            DragState::Marquee {
                start_grid,
                cur_grid,
                ..
            } => Some((start_grid.0, start_grid.1, cur_grid.0, cur_grid.1)),
            _ => None,
        };

        let ghost_component = match self.tool {
            ToolMode::Place {
                kind,
                rotation,
                flip,
            } => Some((kind, rotation, flip)),
            _ => None,
        };

        let eff_diag = self.wire_diagonal ^ self.shift_held_for_wire;
        let mode_banner = match self.tool {
            ToolMode::Select => None,
            ToolMode::Wire => Some(if eff_diag {
                "配線モード【斜め直線】: ピンまたはグリッドをクリックして斜め配線 / D・Shift: 直交切替 / ダブルクリック・右クリック: 確定 / Esc: キャンセル"
                    .to_string()
            } else {
                "配線モード【直交】: ピンまたはグリッドをクリックして配線 / D・Shift: 斜め配線切替 / ダブルクリック・右クリック: 確定 / Esc: キャンセル"
                    .to_string()
            }),
            ToolMode::Place {
                kind,
                rotation,
                flip,
            } => Some(format!(
                "配置中: {} (角度 {}°{}) — 左クリックで配置 / R:90°回転 / E:45°斜め回転 / F:反転 / 右クリック・Esc:終了",
                kind.display_name(),
                rotation.degrees(),
                if flip { ", 反転" } else { "" }
            )),
        };

        let render_data = CanvasRenderData {
            circuit: self.circuit.clone(),
            viewport: self.viewport,
            selected_components: self.selected_components.clone(),
            selected_wires: self.selected_wires.clone(),
            active_wire: self.active_wire.clone(),
            wire_diagonal: eff_diag,
            hover_grid: self.hover_grid,
            hover_pin: self.hover_pin,
            ghost_component,
            marquee_grid,
            show_pin_hints: true,
            bounds_sink: self.canvas_bounds.clone(),
        };

        div()
            .id("schematic-canvas-viewport")
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.canvas_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(Self::handle_canvas_mouse_down),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(Self::handle_canvas_mouse_down),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(Self::handle_canvas_mouse_down),
            )
            .on_mouse_move(cx.listener(Self::handle_canvas_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_canvas_mouse_up))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(Self::handle_canvas_mouse_up),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(Self::handle_canvas_mouse_up),
            )
            .on_scroll(cx.listener(Self::handle_canvas_scroll))
            .on_key_down(cx.listener(Self::handle_canvas_key_down))
            .child(render_schematic_canvas(render_data))
            .children(mode_banner.map(|msg| {
                div()
                    .absolute()
                    .top_2()
                    .left_2()
                    .px_3()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(rgba(0x0F172AE6))
                    .text_color(rgb(0xFFFFFF))
                    .text_xs()
                    .child(msg)
            }))
            .into_any_element()
    }

    fn render_code_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let sync_ok = self.dsl_error.is_none();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xFFFFFF))
            .border_l_1()
            .border_color(rgb(0xE2E8F0))
            // Code pane header
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_1p5()
                    .bg(rgb(0xF8FAFC))
                    .border_b_1()
                    .border_color(rgb(0xE2E8F0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0x0F172A))
                                    .child("専用回路コード (.krz)"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(99.0))
                                    .bg(if sync_ok {
                                        rgb(0xDCFCE7)
                                    } else {
                                        rgb(0xFEE2E2)
                                    })
                                    .text_color(if sync_ok {
                                        rgb(0x166534)
                                    } else {
                                        rgb(0x991B1B)
                                    })
                                    .text_xs()
                                    .child(if sync_ok {
                                        "● 双方向同期中"
                                    } else {
                                        "⚠ 構文エラー"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("btn-format-dsl")
                                    .xsmall()
                                    .ghost()
                                    .label("コード整形")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.sync_circuit_to_editor(window, cx);
                                        this.status_message =
                                            "専用コードを整形しました".to_string();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("btn-dsl-help")
                                    .xsmall()
                                    .outline()
                                    .label(if self.show_dsl_help {
                                        "ヘルプを閉じる"
                                    } else {
                                        "? 文法ヘルプ"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_dsl_help = !this.show_dsl_help;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Collapsible DSL Quick Reference
            .children(self.show_dsl_help.then(|| {
                div()
                    .px_3()
                    .py_2()
                    .bg(rgb(0xEFF6FF))
                    .border_b_1()
                    .border_color(rgb(0xBFDBFE))
                    .text_xs()
                    .text_color(rgb(0x1E3A8A))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child("【専用コード (.krz) の書き方】")
                    .child("・規格指定: style jis  または  style ansi")
                    .child("・素子配置: <種別> <ID> (x, y) [rot=0|45|90|135|180|225|270|315] [flip] [\"定数\"] [label=\"名\"]")
                    .child("  例: R R1 (12, 6) rot=315 \"1kΩ\"   /   OPAMP U1 (14, 8) flip \"TL072\"")
                    .child("・配線記述: wire R1.b -> U1.in+ (直交自動)  /  wire (10, 8) -- (14, 4) (斜め直線)")
                    .child("・注釈文字: TEXT (10, 3) \"fc = 1 / (2πRC)\"")
            }))
            // Editor body
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .p_1()
                    .child(
                        Editor::new(&self.code_editor)
                            .size_full()
                            .bordered(false),
                    ),
            )
            // Live Syntax Error Diagnostic Bar
            .children(self.dsl_error.as_ref().map(|err| {
                div()
                    .px_3()
                    .py_1p5()
                    .bg(rgb(0xFEF2F2))
                    .border_t_1()
                    .border_color(rgb(0xFECACA))
                    .text_xs()
                    .text_color(rgb(0xB91C1C))
                    .child(format!("⚠ {err}"))
            }))
            .into_any_element()
    }

    fn render_inspector_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let single_comp = self
            .single_selected_component_id()
            .and_then(|id| self.circuit.get_component(&id).cloned());

        let content: AnyElement = if let Some(comp) = single_comp {
            let pins_summary = comp
                .world_pins()
                .into_iter()
                .map(|(name, _, p, _)| format!("{}.{} = ({}, {})", comp.id, name, p.x, p.y))
                .collect::<Vec<_>>()
                .join("   ");

            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x0F172A))
                                .child(format!(
                                    "{} — 座標 ({}, {}) / 角度 {}°",
                                    comp.kind.display_name(),
                                    comp.pos.x,
                                    comp.pos.y,
                                    comp.rotation.degrees()
                                )),
                        )
                        .child(
                            Button::new("insp-toggle-lbl")
                                .xsmall()
                                .outline()
                                .label(if comp.show_label {
                                    "ラベル表示: ON"
                                } else {
                                    "ラベル表示: OFF"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(cid) = this.single_selected_component_id() {
                                        this.record_undo();
                                        if let Some(c) = this.circuit.get_component_mut(&cid) {
                                            c.show_label = !c.show_label;
                                        }
                                        this.sync_circuit_to_editor(window, cx);
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .w(px(110.0))
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x475569))
                                        .child("素子ID (Enter確定)"),
                                )
                                .child(Input::new(&self.comp_id_input).small()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x475569))
                                        .child("定数・値 / テキスト"),
                                )
                                .child(Input::new(&self.comp_val_input).small()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x475569))
                                .child("表示ラベル名"),
                        )
                        .child(Input::new(&self.comp_lbl_input).small()),
                )
                .children((!pins_summary.is_empty()).then(|| {
                    div()
                        .px_2()
                        .py_1()
                        .rounded(px(4.0))
                        .bg(rgb(0xF1F5F9))
                        .text_xs()
                        .text_color(rgb(0x334155))
                        .child(format!("ピン参照名: {pins_summary}"))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .mt_1()
                        .child(
                            Button::new("insp-rot")
                                .xsmall()
                                .outline()
                                .label("90°回転 (R)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.rotate_selection_or_tool(false, window, cx);
                                })),
                        )
                        .child(
                            Button::new("insp-rot-45")
                                .xsmall()
                                .outline()
                                .label("45°回転 (E)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.rotate_selection_or_tool_45(false, window, cx);
                                })),
                        )
                        .child(
                            Button::new("insp-flip")
                                .xsmall()
                                .outline()
                                .label("反転 (F)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.flip_selection_or_tool(window, cx);
                                })),
                        )
                        .child(
                            Button::new("insp-del")
                                .xsmall()
                                .danger()
                                .outline()
                                .label("素子を削除 (Del)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.delete_selection(window, cx);
                                })),
                        ),
                )
                .into_any_element()
        } else if !self.selected_components.is_empty() || !self.selected_wires.is_empty() {
            let has_wires = !self.selected_wires.is_empty();
            let has_comps = !self.selected_components.is_empty();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0x0F172A))
                        .child(if !has_comps {
                            format!("配線を選択中: {}本", self.selected_wires.len())
                        } else {
                            format!(
                                "複数選択中: 素子 {}個 / 配線 {}本",
                                self.selected_components.len(),
                                self.selected_wires.len()
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .children(has_comps.then(|| {
                            Button::new("multi-rot")
                                .small()
                                .outline()
                                .label("一括90° (R)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.rotate_selection_or_tool(false, window, cx);
                                }))
                        }))
                        .children(has_comps.then(|| {
                            Button::new("multi-rot-45")
                                .small()
                                .outline()
                                .label("一括45° (E)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.rotate_selection_or_tool_45(false, window, cx);
                                }))
                        }))
                        .children(has_wires.then(|| {
                            Button::new("wire-to-diag")
                                .small()
                                .outline()
                                .label("斜め直線にする")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.convert_selected_wires(true, window, cx);
                                }))
                        }))
                        .children(has_wires.then(|| {
                            Button::new("wire-to-ortho")
                                .small()
                                .outline()
                                .label("直交にする")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.convert_selected_wires(false, window, cx);
                                }))
                        }))
                        .child(
                            Button::new("multi-dup")
                                .small()
                                .outline()
                                .label("複製 (Ctrl+D)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.copy_selection(cx);
                                    this.paste_clipboard(window, cx);
                                })),
                        )
                        .child(
                            Button::new("multi-del")
                                .small()
                                .danger()
                                .outline()
                                .label("削除 (Del)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.delete_selection(window, cx);
                                })),
                        ),
                )
                .into_any_element()
        } else {
            let j_cnt = self.circuit.compute_junctions().len();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0x475569))
                                .child("回路図タイトル"),
                        )
                        .child(Input::new(&self.title_input).small()),
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(6.0))
                        .bg(rgb(0xF8FAFC))
                        .border_1()
                        .border_color(rgb(0xE2E8F0))
                        .text_xs()
                        .text_color(rgb(0x334155))
                        .flex()
                        .justify_between()
                        .child(format!("素子: {}個", self.circuit.components.len()))
                        .child(format!("配線: {}本", self.circuit.wires.len()))
                        .child(format!("自動接続点: {}箇所", j_cnt)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748B))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child("操作ヒント: ピンを直接クリックすると素早く配線を開始できます。")
                        .child("ショートカット: [W]配線 [D/Shift]斜め配線切替 [V]選択 [R]90°回転 [E]45°斜め回転 [F]反転 [J]新旧JIS切替"),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xFFFFFF))
            .border_l_1()
            .border_t_1()
            .border_color(rgb(0xE2E8F0))
            .child(
                div()
                    .px_3()
                    .py_1p5()
                    .bg(rgb(0xF8FAFC))
                    .border_b_1()
                    .border_color(rgb(0xE2E8F0))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x0F172A))
                    .child("プロパティ・回路情報"),
            )
            .child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_3()
                    .child(content),
            )
            .into_any_element()
    }

    fn render_status_bar(&self) -> AnyElement {
        let target = self.hover_pin.unwrap_or(self.hover_grid);
        let pin_info = if let Some(&last) = self.active_wire.last() {
            let eff_diag = self.wire_diagonal ^ self.shift_held_for_wire;
            let dx = target.x - last.x;
            let dy = target.y - last.y;
            if eff_diag && (dx != 0 || dy != 0) {
                let deg = (dy as f32).atan2(dx as f32).to_degrees().rem_euclid(360.0);
                format!(
                    "斜め配線: ({},{}) -- ({},{}) [{:.1}°]",
                    last.x, last.y, target.x, target.y, deg
                )
            } else {
                format!("配線中: ({},{}) -> ({},{})", last.x, last.y, target.x, target.y)
            }
        } else {
            match self.hover_pin {
                Some(p) => format!("● ピン吸着 ({}, {})", p.x, p.y),
                None => format!("グリッド ({}, {})", self.hover_grid.x, self.hover_grid.y),
            }
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(26.0))
            .px_3()
            .bg(rgb(0x0F172A))
            .text_color(rgb(0xE2E8F0))
            .text_xs()
            .child(div().truncate().child(self.status_message.clone()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(pin_info)
                    .child(format!("規格: {}", self.circuit.standard.display_name()))
                    .child(format!("ズーム: {:.0}%", self.viewport.zoom * 100.0)),
            )
            .into_any_element()
    }
}

impl Render for KairozuApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.render_palette(cx);
        let center_canvas = self.render_center_canvas(cx);
        let code_pane = self.render_code_pane(cx);
        let inspector_pane = self.render_inspector_pane(cx);

        let right_split = v_resizable("kairozu-right-split")
            .child(resizable_panel().child(code_pane))
            .child(
                resizable_panel()
                    .size(px(250.0))
                    .size_range(px(150.0)..px(480.0))
                    .fixed()
                    .child(inspector_pane),
            );

        let main_split = h_resizable("kairozu-main-split")
            .child(
                resizable_panel()
                    .size(px(242.0))
                    .size_range(px(190.0)..px(360.0))
                    .fixed()
                    .child(palette),
            )
            .child(resizable_panel().child(center_canvas))
            .child(
                resizable_panel()
                    .size(px(430.0))
                    .size_range(px(300.0)..px(760.0))
                    .fixed()
                    .child(right_split),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0xFFFFFF))
            .child(self.render_top_toolbar(cx))
            .child(div().flex_1().w_full().overflow_hidden().child(main_split))
            .child(self.render_status_bar())
    }
}

fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "circuit".to_string()
    } else {
        trimmed.to_string()
    }
}
