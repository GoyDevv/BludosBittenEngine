use std::collections::HashMap;
use crate::bytecode::{HostFn, StdFn};
use crate::bytecode::{
    CompiledModule, Op, decode_a, decode_b, decode_bx, decode_c, decode_op, decode_sbx,
};
use crate::heap::{Heap, ObjKind};
use crate::value::Value;
use std::time::Duration;

const OP_LOAD_NIL: u8 = Op::LoadNil as u8;
const OP_LOAD_BOOL: u8 = Op::LoadBool as u8;
const OP_LOAD_I16: u8 = Op::LoadI16 as u8;
const OP_LOAD_K: u8 = Op::LoadK as u8;
const OP_MOVE: u8 = Op::Move as u8;
const OP_ADD_II: u8 = Op::AddII as u8;
const OP_SUB_II: u8 = Op::SubII as u8;
const OP_MUL_II: u8 = Op::MulII as u8;
const OP_DIV_II: u8 = Op::DivII as u8;
const OP_MOD_II: u8 = Op::ModII as u8;
const OP_NEG_I: u8 = Op::NegI as u8;
const OP_ADD_FF: u8 = Op::AddFF as u8;
const OP_SUB_FF: u8 = Op::SubFF as u8;
const OP_MUL_FF: u8 = Op::MulFF as u8;
const OP_DIV_FF: u8 = Op::DivFF as u8;
const OP_NEG_F: u8 = Op::NegF as u8;
const OP_NOT: u8 = Op::Not as u8;
const OP_EQ_II: u8 = Op::EqII as u8;
const OP_LT_II: u8 = Op::LtII as u8;
const OP_LE_II: u8 = Op::LeII as u8;
const OP_EQ_FF: u8 = Op::EqFF as u8;
const OP_LT_FF: u8 = Op::LtFF as u8;
const OP_LE_FF: u8 = Op::LeFF as u8;
const OP_JMP: u8 = Op::Jmp as u8;
const OP_JMP_IF_FALSE: u8 = Op::JmpIfFalse as u8;
const OP_FOR_STEP_I: u8 = Op::ForStepI as u8;
const OP_CALL: u8 = Op::Call as u8;
const OP_RET: u8 = Op::Ret as u8;
const OP_RET_VOID: u8 = Op::RetVoid as u8;
const OP_NEW_LIST: u8 = Op::NewList as u8;
const OP_LIST_GET: u8 = Op::ListGet as u8;
const OP_LIST_SET: u8 = Op::ListSet as u8;
const OP_LIST_LEN: u8 = Op::ListLen as u8;
const OP_VEC3_NEW: u8 = Op::Vec3New as u8;
const OP_VEC3_ADD: u8 = Op::Vec3Add as u8;
const OP_VEC3_SUB: u8 = Op::Vec3Sub as u8;
const OP_VEC3_MUL_S: u8 = Op::Vec3MulS as u8;
const OP_VEC3_DOT: u8 = Op::Vec3Dot as u8;
const OP_VEC3_FIELD: u8 = Op::Vec3Field as u8;
const OP_BUILTIN_SQRT: u8 = Op::BuiltinSqrt as u8;
const OP_BUILTIN_ABS: u8 = Op::BuiltinAbs as u8;
const OP_FOR_PREP_I: u8 = Op::ForPrepI as u8;
const OP_ADD_IMM_I: u8 = Op::AddImmI as u8;
const OP_LT_JMP_I: u8 = Op::LtJmpI as u8;
const OP_LE_JMP_I: u8 = Op::LeJmpI as u8;
const OP_EQ_JMP_I: u8 = Op::EqJmpI as u8;
const OP_LT_IMM_JMP_I: u8 = Op::LtImmJmpI as u8;
const OP_LE_IMM_JMP_I: u8 = Op::LeImmJmpI as u8;
const OP_BUILTIN_SIN: u8 = Op::BuiltinSin as u8;
const OP_BUILTIN_COS: u8 = Op::BuiltinCos as u8;
const OP_HOST_CALL: u8 = Op::HostCall as u8;
const OP_LOAD_STR: u8 = 51;
const OP_LIST_PUSH: u8 = Op::ListPush as u8;
const OP_LIST_POP: u8 = Op::ListPop as u8;
const OP_STR_LEN: u8 = Op::StrLen as u8;
const OP_STR_CONCAT: u8 = Op::StrConcat as u8;
const OP_EQ_STR: u8 = Op::EqStr as u8;
const OP_LOAD_GLOBAL: u8 = Op::LoadGlobal as u8;
const OP_STORE_GLOBAL: u8 = Op::StoreGlobal as u8;
const OP_NEW_MAP: u8 = Op::NewMap as u8;
const OP_MAP_GET: u8 = Op::MapGet as u8;
const OP_MAP_SET: u8 = Op::MapSet as u8;
const OP_MAP_HAS: u8 = Op::MapHas as u8;
const OP_NEW_STRUCT: u8 = Op::NewStruct as u8;
const OP_STRUCT_GET: u8 = Op::StructGet as u8;
const OP_STRUCT_SET: u8 = Op::StructSet as u8;
const OP_VEC2_NEW: u8 = Op::Vec2New as u8;
const OP_COLOR_NEW: u8 = Op::ColorNew as u8;
const OP_SIMD_FIELD: u8 = Op::SimdField as u8;
const OP_CALL_METHOD: u8 = Op::CallMethod as u8;
const OP_CALL_SUPER: u8 = Op::CallSuper as u8;
const OP_STD_CALL: u8 = Op::StdCall as u8;

fn numeric_f64(v: Value) -> f64 {
    if v.is_f64() {
        v.as_f64_unchecked()
    } else if v.is_i32() {
        f64::from(v.as_i32_unchecked())
    } else {
        0.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HostCommand {
    MoveNode { id: u64, delta: [f32; 3] },
    SetPos { id: u64, pos: [f32; 3] },
    RotateNode { id: u64, delta_deg: [f32; 3] },
    SetRot { id: u64, rot_deg: [f32; 3] },
    SetScale { id: u64, scale: [f32; 3] },
    SetTime { hours: f32 },
    LogValue { value: f64 },
    PlaySound { id: u64 },
    SetUiValue { id: u64, value: f64 },
    SetUiProgress { id: u64, progress: f32 },
    SetVelocity { node_id: u32, vx: f32, vy: f32, vz: f32 },
    ApplyImpulse { node_id: u32, ix: f32, iy: f32, iz: f32 },
    EmitParticles { node_id: u32, count: u32 },
    LoadScene { scene_index: u32 },
    SetVisible { node_id: u32, visible: bool },
    PlayAnim { node_id: u32, clip_name: String, looping: bool },
    StopAnim { node_id: u32 },
    SetAnimSpeed { node_id: u32, speed: f32 },
    MoveAndSlide { node_id: u32, dx: f32, dy: f32, dz: f32 },
    ApplyForce { node_id: u32, fx: f32, fy: f32, fz: f32 },
    ApplyTorque { node_id: u32, tx: f32, ty: f32, tz: f32 },
    SetAngularVelocity { node_id: u32, vx: f32, vy: f32, vz: f32 },
    SetActiveCamera { node_id: u32 },
    SetUiText { id: u64, text: String },
    SetUiColor { id: u64, rgba: [f32; 4] },
    SetUiPos { id: u64, x: f32, y: f32 },
    SetUiChecked { id: u64, checked: bool },
    PlayUiAnim { id: u64, preset: String },
    StopUiAnim { id: u64 },
    LogText { text: String },
    SetVar { key: String, value: f64 },
    SetFov { node_id: u32, fov_deg: f32 },
    NavMoveTo { node_id: u32, x: f32, y: f32, z: f32, speed: f32 },
    NavStop { node_id: u32 },
    PhysicsExplosion { x: f32, y: f32, z: f32, radius: f32, force: f32, lift: f32 },
    JointSetMotor { node_id: u32, target_vel: f32, max_force: f32 },
    HotelGenerate { seed: u64, floors: u32, rooms_per_floor: u8 },
    CoopPlaceProp { prop_id: u32, x: f32, y: f32, z: f32 },
    CoopSnapPhoto { floor_idx: u32, cx: f32, cy: f32, cz: f32, fx: f32, fy: f32, fz: f32 },
    QualitySetPreset { preset_id: u8 },
    SetLightEnabled { node_id: u32, enabled: bool },
    SetLightIntensity { node_id: u32, intensity: f32 },
    SetLightColor { node_id: u32, color: [f32; 3] },
    SetLightRange { node_id: u32, range: f32 },
    RestartScene,
    StopSound { id: u64 },
    PlaySound3d { id: u64, pos: [f32; 3], volume: f32 },
    GrabProp { node_id: u32, cam_pos: [f32; 3] },
    UpdateHeldProp { cam_pos: [f32; 3], cam_fwd: [f32; 3] },
    ReleaseProp { cam_fwd: [f32; 3], throw_prop: bool },
    AiRegister { node_id: u32, view_range: f32, hear_range: f32 },
    AiNotifySound { pos: [f32; 3], loudness: f32 },
    AiSetPeek { node_id: u32, target: [f32; 3] },
    NavAddLink { start: [f32; 3], end: [f32; 3], bidirectional: bool },
    SaveVar { key: String, value: f64 },
    DeleteSaveVar { key: String },
    SaveStr { key: String, value: String },
    TweenPos { node_id: u32, target: [f32; 3], duration: f32, ease: u8 },
    TweenRot { node_id: u32, target_deg: [f32; 3], duration: f32, ease: u8 },
    TweenScale { node_id: u32, target: [f32; 3], duration: f32, ease: u8 },
    StopTweens { node_id: u32 },
    AnimCreate { clip_name: String },
    AnimAddKeyPos { clip_name: String, time: f32, pos: [f32; 3] },
    AnimAddKeyRot { clip_name: String, time: f32, rot_deg: [f32; 3] },
    AnimAddKeyScale { clip_name: String, time: f32, scale: [f32; 3] },
    AnimPlayScripted { node_id: u32, clip_name: String, looping: bool },
    SpawnPrimitive { node_id: u32, kind: String, pos: [f32; 3], scale: [f32; 3] },
    CloneNode { new_node_id: u32, src_node_id: u32, pos: [f32; 3] },
    DestroyNode { node_id: u32 },
    SetParent { child_id: u32, parent_id: u32 },
    SetMaterialColor { node_id: u32, rgba: [f32; 4] },
    SetMaterialPbr { node_id: u32, metallic: f32, roughness: f32 },
    SetEmissive { node_id: u32, color: [f32; 3], strength: f32 },
    SetFog { enabled: bool, density: f32, color: [f32; 3] },
    SetPostfxParam { slot: u32, value: f32 },
    SetSkyExposure { exposure: f32 },
    SetGiParam { slot: u8, value: f32 },
    SetGiPreset { preset: String },
    TimerSet { name: String, duration: f32 },
    EmitSignal { name: String, value: f64 },
    CameraShake { intensity: f32, duration: f32 },
    Vibrate { duration_ms: u32, amplitude: f32 },
    SetBusVolume { bus: String, volume: f32 },
    SetNodeAudioVolume { node_id: u32, volume: f32 },
    LoadSceneName { name: String },
    InstanceScene { name: String, pos: [f32; 3] },
    ProjectSetNum { key: String, value: f64 },
    ProjectSetText { key: String, value: String },
    SetNodePropNum { node_id: u32, key: String, value: f64 },
    SetNodePropText { node_id: u32, key: String, value: String },
    AddNodeTag { node_id: u32, tag: String },
    RemoveNodeTag { node_id: u32, tag: String },
    CallNodeMethod { node_id: u32, method: String },
}

pub type HostRaycastFn<'a> = &'a dyn Fn([f32; 3], [f32; 3], f32, f32) -> Option<(u64, f32)>;

const REG_FRAME_GUARD: usize = 512;

#[derive(Debug)]
pub enum VmError {
    FunctionNotFound(String),
    DivisionByZero,
    IndexOutOfBounds,
    InvalidOpcode(u8),
    FuelExhausted,
    CallDepthExceeded,
    Yielded,
}

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FunctionNotFound(name) => write!(f, "function not found: {name}"),
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::IndexOutOfBounds => write!(f, "index out of bounds"),
            Self::InvalidOpcode(op) => write!(f, "invalid opcode: {op}"),
            Self::FuelExhausted => write!(f, "instruction fuel exhausted"),
            Self::CallDepthExceeded => write!(f, "maximum call depth exceeded"),
            Self::Yielded => write!(f, "script yielded"),
        }
    }
}

impl std::error::Error for VmError {}

#[derive(Copy, Clone)]
struct CallFrame {
    fn_id: usize,
    pc: usize,
    base: usize,
    ret_reg: usize,
}

impl CallFrame {
    const EMPTY: Self = Self {
        fn_id: 0,
        pc: 0,
        base: 0,
        ret_reg: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostGiState {
    pub enabled: bool,
    pub intensity: f32,
    pub bounce_strength: f32,
    pub multi_bounce: bool,
    pub sky_strength: f32,
    pub sun_bounce: f32,
    pub ground_factor: f32,
    pub bounce_albedo: f32,
    pub ambient: f32,
    pub probe_range: f32,
}

impl Default for HostGiState {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 1.0,
            bounce_strength: 0.75,
            multi_bounce: true,
            sky_strength: 1.0,
            sun_bounce: 0.85,
            ground_factor: 0.45,
            bounce_albedo: 0.65,
            ambient: 0.12,
            probe_range: 24.0,
        }
    }
}

impl HostGiState {
    pub fn apply_preset(&mut self, preset: &str) {
        match preset.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" | "none" => {
                self.enabled = false;
            }
            "studio" => {
                self.enabled = true;
                self.intensity = 1.0;
                self.bounce_strength = 0.70;
                self.multi_bounce = true;
                self.sky_strength = 0.55;
                self.sun_bounce = 2.20;
                self.ground_factor = 0.45;
                self.bounce_albedo = 0.68;
                self.ambient = 0.08;
                self.probe_range = 14.0;
            }
            "outdoor" | "daylight" => {
                self.enabled = true;
                self.intensity = 1.15;
                self.bounce_strength = 0.85;
                self.multi_bounce = true;
                self.sky_strength = 1.00;
                self.sun_bounce = 2.50;
                self.ground_factor = 0.55;
                self.bounce_albedo = 0.72;
                self.ambient = 0.10;
                self.probe_range = 24.0;
            }
            "indoor" | "architectural" => {
                self.enabled = true;
                self.intensity = 1.25;
                self.bounce_strength = 1.05;
                self.multi_bounce = true;
                self.sky_strength = 0.35;
                self.sun_bounce = 1.60;
                self.ground_factor = 0.50;
                self.bounce_albedo = 0.80;
                self.ambient = 0.05;
                self.probe_range = 14.0;
            }
            "torchlight" | "torch" | "horror" | "dark" => {
                self.enabled = true;
                self.intensity = 1.35;
                self.bounce_strength = 1.20;
                self.multi_bounce = true;
                self.sky_strength = 0.05;
                self.sun_bounce = 0.25;
                self.ground_factor = 0.30;
                self.bounce_albedo = 0.78;
                self.ambient = 0.02;
                self.probe_range = 12.0;
            }
            "cinematic" => {
                self.enabled = true;
                self.intensity = 1.15;
                self.bounce_strength = 0.95;
                self.multi_bounce = true;
                self.sky_strength = 0.45;
                self.sun_bounce = 2.00;
                self.ground_factor = 0.40;
                self.bounce_albedo = 0.75;
                self.ambient = 0.03;
                self.probe_range = 18.0;
            }
            "performance" | "fast" => {
                self.enabled = true;
                self.intensity = 1.00;
                self.bounce_strength = 0.65;
                self.multi_bounce = false;
                self.sky_strength = 0.60;
                self.sun_bounce = 1.80;
                self.ground_factor = 0.40;
                self.bounce_albedo = 0.60;
                self.ambient = 0.10;
                self.probe_range = 10.0;
            }
            _ => {}
        }
    }
}

pub struct Vm {
    module: CompiledModule,
    regs: Vec<Value>,
    simd_regs: Vec<[f32; 4]>,
    frames: Vec<CallFrame>,
    pub heap: Heap,
    string_handles: Vec<Value>,
    gc_roots: Vec<Value>,
    active_reg_top: usize,
    instruction_limit: u64,
    max_call_depth: usize,
    host_positions: HashMap<u64, [f32; 3]>,
    host_commands: Vec<HostCommand>,
    host_input_x: f32,
    host_input_y: f32,
    host_pressed_mask: u64,
    host_actions_down: HashMap<String, f32>,
    host_actions_just_pressed: std::collections::HashSet<String>,
    host_keys_down: std::collections::HashSet<String>,
    host_keys_just_pressed: std::collections::HashSet<String>,
    elapsed_secs: f32,
    rng_state: u64,
    host_rotations: HashMap<u64, [f32; 3]>,
    host_velocities: HashMap<u64, [f32; 3]>,
    host_ai_states: HashMap<u64, u8>,
    host_char_flags: HashMap<u64, u8>,
    host_node_names: HashMap<String, u64>,
    host_node_parents: HashMap<u64, u64>,
    host_joysticks: HashMap<u64, [f32; 2]>,
    host_buttons: HashMap<u64, bool>,
    host_colliders: Vec<(u64, [f32; 3], [f32; 3])>,
    host_self_id: u64,
    host_scales: HashMap<u64, [f32; 3]>,
    host_vars: HashMap<String, f64>,
    host_save_vars: HashMap<String, f64>,
    host_save_strs: HashMap<String, String>,
    host_button_clicked: HashMap<u64, bool>,
    host_ui_progress: HashMap<u64, f32>,
    host_ui_checked: HashMap<u64, bool>,
    nav_remaining_map: HashMap<u32, f32>,
    host_dt: f64,
    host_gi: HostGiState,
    host_next_spawn_id: u32,
    host_timers: HashMap<String, f64>,
    host_timers_done: std::collections::HashSet<String>,
    host_signals: HashMap<String, f64>,
    host_mouse_dx: f32,
    host_mouse_dy: f32,
    last_error_location: Option<(String, u32)>,
    last_error_stack: Vec<(String, u32)>,
    host_props_num: HashMap<(u64, String), f64>,
    host_props_text: HashMap<(u64, String), String>,
    host_user_data_path: String,
    host_signal_handlers: HashMap<String, String>,
    host_node_tags: HashMap<u64, Vec<String>>,
    globals: Vec<Value>,
    globals_simd: Vec<[f32; 4]>,
    host_mouse: [f32; 4],
    host_mouse_buttons: u8,
    host_mouse_just: u8,
    host_gamepad_axis: [f32; 2],
    host_gamepad_buttons: std::collections::HashSet<String>,
    host_gamepad_connected: bool,
    host_touches: Vec<[f32; 2]>,
    host_touches_down: Vec<bool>,
    host_touches_just: Vec<bool>,
    host_overlap_nodes: Vec<i32>,
    host_project_nums: HashMap<String, f64>,
    host_project_texts: HashMap<String, String>,
    host_bus_volumes: HashMap<String, f32>,
    host_fov: HashMap<u64, f32>,
    host_visible: HashMap<u64, bool>,
    host_light_intensity: HashMap<u64, f32>,
    wait_remaining: f32,
    yielded: bool,
    resume_fn_id: usize,
    resume_pc: usize,
    resume_base: usize,
    resume_sp: usize,
}

impl Vm {
    fn alloc_module_strings(heap: &mut Heap, module: &CompiledModule) -> Vec<Value> {
        module
            .string_constants
            .iter()
            .map(|s| Value::from_handle(heap.alloc_string(s)))
            .collect()
    }

    pub fn new(module: CompiledModule) -> Self {
        let mut heap = Heap::new();
        let string_handles = Self::alloc_module_strings(&mut heap, &module);
        let global_count = module.globals.len();
        let mut vm = Self {
            module,
            regs: vec![Value::NIL; 4096],
            simd_regs: vec![[0.0; 4]; 4096],
            frames: vec![CallFrame::EMPTY; 256],
            heap,
            string_handles,
            gc_roots: Vec::new(),
            active_reg_top: 0,
            instruction_limit: 1_000_000,
            max_call_depth: 256,
            host_positions: HashMap::new(),
            host_commands: Vec::new(),
            host_input_x: 0.0,
            host_input_y: 0.0,
            host_pressed_mask: 0,
            host_actions_down: HashMap::new(),
            host_actions_just_pressed: std::collections::HashSet::new(),
            host_keys_down: std::collections::HashSet::new(),
            host_keys_just_pressed: std::collections::HashSet::new(),
            elapsed_secs: 0.0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            host_rotations: HashMap::new(),
            host_velocities: HashMap::new(),
            host_ai_states: HashMap::new(),
            host_char_flags: HashMap::new(),
            host_node_names: HashMap::new(),
            host_node_parents: HashMap::new(),
            host_joysticks: HashMap::new(),
            host_buttons: HashMap::new(),
            host_colliders: Vec::new(),
            host_self_id: 0,
            host_scales: HashMap::new(),
            host_vars: HashMap::new(),
            host_save_vars: HashMap::new(),
            host_save_strs: HashMap::new(),
            host_button_clicked: HashMap::new(),
            host_ui_progress: HashMap::new(),
            host_ui_checked: HashMap::new(),
            nav_remaining_map: HashMap::new(),
            host_dt: 1.0 / 60.0,
            host_gi: HostGiState::default(),
            host_next_spawn_id: 100_000,
            host_timers: HashMap::new(),
            host_timers_done: std::collections::HashSet::new(),
            host_signals: HashMap::new(),
            host_mouse_dx: 0.0,
            host_mouse_dy: 0.0,
            last_error_location: None,
            last_error_stack: Vec::new(),
            host_props_num: HashMap::new(),
            host_props_text: HashMap::new(),
            host_user_data_path: String::new(),
            host_signal_handlers: HashMap::new(),
            host_node_tags: HashMap::new(),
            globals: vec![Value::NIL; global_count],
            globals_simd: vec![[0.0; 4]; global_count],
            host_mouse: [0.0; 4],
            host_mouse_buttons: 0,
            host_mouse_just: 0,
            host_gamepad_axis: [0.0; 2],
            host_gamepad_buttons: std::collections::HashSet::new(),
            host_gamepad_connected: false,
            host_touches: Vec::new(),
            host_touches_down: Vec::new(),
            host_touches_just: Vec::new(),
            host_overlap_nodes: Vec::new(),
            host_project_nums: HashMap::new(),
            host_project_texts: HashMap::new(),
            host_bus_volumes: HashMap::from([
                ("sfx".into(), 1.0),
                ("music".into(), 1.0),
                ("ambient".into(), 1.0),
                ("voice".into(), 1.0),
            ]),
            host_fov: HashMap::new(),
            host_visible: HashMap::new(),
            host_light_intensity: HashMap::new(),
            wait_remaining: 0.0,
            yielded: false,
            resume_fn_id: 0,
            resume_pc: 0,
            resume_base: 0,
            resume_sp: 0,
        };
        let _ = vm.init_globals();
        vm
    }

    fn init_globals(&mut self) -> Result<(), VmError> {
        if self.function_id("__bb_init_globals").is_some() {
            self.call("__bb_init_globals", &[])?;
        }
        Ok(())
    }

    pub fn set_instruction_limit(&mut self, limit: u64) {
        self.instruction_limit = limit;
    }

    pub fn set_max_call_depth(&mut self, max_depth: usize) {
        self.max_call_depth = max_depth;
    }

    pub fn hot_reload(&mut self, mut new_module: CompiledModule) {
        new_module.version = self.module.version + 1;
        self.string_handles = Self::alloc_module_strings(&mut self.heap, &new_module);
        let mut preserved = HashMap::new();
        for (i, slot) in self.module.globals.iter().enumerate() {
            if let Some(&v) = self.globals.get(i) {
                preserved.insert(slot.name.clone(), (v, self.globals_simd.get(i).copied().unwrap_or([0.0; 4])));
            }
        }
        self.globals = vec![Value::NIL; new_module.globals.len()];
        self.globals_simd = vec![[0.0; 4]; new_module.globals.len()];
        self.module = new_module;
        let _ = self.init_globals();
        for (i, slot) in self.module.globals.iter().enumerate() {
            if let Some(&(v, simd)) = preserved.get(&slot.name) {
                self.globals[i] = v;
                self.globals_simd[i] = simd;
            }
        }
        self.yielded = false;
        self.wait_remaining = 0.0;
    }

    pub fn module_version(&self) -> u64 {
        self.module.version
    }

    /// Returns `(function_name, source_line)` for the most recent runtime `VmError`, if any.
    pub fn last_error_location(&self) -> Option<(&str, u32)> {
        self.last_error_location
            .as_ref()
            .map(|(name, line)| (name.as_str(), *line))
    }

    #[cold]
    fn record_err(&mut self, fn_id: usize, pc: usize, err: VmError) -> VmError {
        if let Some(proto) = self.module.functions.get(fn_id) {
            let line = proto
                .lines
                .get(pc.saturating_sub(1))
                .copied()
                .unwrap_or(0);
            self.last_error_location = Some((proto.name.clone(), line));
            self.last_error_stack = vec![(proto.name.clone(), line)];
        }
        err
    }

    pub fn last_error_report(&self, hook: &str) -> String {
        let file = if self.module.source_name.is_empty() {
            "<script>"
        } else {
            self.module.source_name.as_str()
        };
        let mut out = format!("{file}: runtime error in {hook}");
        if let Some((fn_name, line)) = &self.last_error_location {
            out.push_str(&format!(" at {file}:{line} in `{fn_name}`"));
        }
        if !self.last_error_stack.is_empty() {
            out.push_str(" stack:");
            for (name, line) in &self.last_error_stack {
                out.push_str(&format!(" {name}:{line}"));
            }
        }
        out
    }

    fn read_node_prop_num(&self, id: u64, key: &str) -> f64 {
        if let Some(&v) = self.host_props_num.get(&(id, key.to_string())) {
            return v;
        }
        match key {
            "position.x" => self.host_positions.get(&id).map(|p| f64::from(p[0])).unwrap_or(0.0),
            "position.y" => self.host_positions.get(&id).map(|p| f64::from(p[1])).unwrap_or(0.0),
            "position.z" => self.host_positions.get(&id).map(|p| f64::from(p[2])).unwrap_or(0.0),
            "rotation.x" => self.host_rotations.get(&id).map(|p| f64::from(p[0])).unwrap_or(0.0),
            "rotation.y" => self.host_rotations.get(&id).map(|p| f64::from(p[1])).unwrap_or(0.0),
            "rotation.z" => self.host_rotations.get(&id).map(|p| f64::from(p[2])).unwrap_or(0.0),
            "scale.x" => self.host_scales.get(&id).map(|p| f64::from(p[0])).unwrap_or(1.0),
            "scale.y" => self.host_scales.get(&id).map(|p| f64::from(p[1])).unwrap_or(1.0),
            "scale.z" => self.host_scales.get(&id).map(|p| f64::from(p[2])).unwrap_or(1.0),
            "visible" => {
                if self.host_visible.get(&id).copied().unwrap_or(true) {
                    1.0
                } else {
                    0.0
                }
            }
            "camera.fov" => f64::from(self.host_fov.get(&id).copied().unwrap_or(60.0)),
            "light.intensity" => f64::from(self.host_light_intensity.get(&id).copied().unwrap_or(1.0)),
            other => crate::fields::default_field_num(other),
        }
    }

    fn write_node_prop_num(&mut self, id: u64, key: &str, value: f64) {
        self.host_props_num.insert((id, key.to_string()), value);
        match key {
            "position.x" | "position.y" | "position.z" => {
                let mut pos = self.host_positions.get(&id).copied().unwrap_or([0.0; 3]);
                match key {
                    "position.x" => pos[0] = value as f32,
                    "position.y" => pos[1] = value as f32,
                    _ => pos[2] = value as f32,
                }
                self.host_positions.insert(id, pos);
                self.host_commands.push(HostCommand::SetPos { id, pos });
            }
            "visible" => {
                self.host_visible.insert(id, value != 0.0);
                self.host_commands.push(HostCommand::SetVisible {
                    node_id: id as u32,
                    visible: value != 0.0,
                });
            }
            "camera.fov" => {
                self.host_fov.insert(id, value as f32);
                self.host_commands.push(HostCommand::SetFov {
                    node_id: id as u32,
                    fov_deg: value as f32,
                });
            }
            "light.intensity" => {
                self.host_light_intensity.insert(id, value as f32);
                self.host_commands.push(HostCommand::SetLightIntensity {
                    node_id: id as u32,
                    intensity: value as f32,
                });
            }
            "light.range" => {
                self.host_commands.push(HostCommand::SetLightRange {
                    node_id: id as u32,
                    range: value as f32,
                });
            }
            "audio.volume" => {
                self.host_commands.push(HostCommand::SetNodeAudioVolume {
                    node_id: id as u32,
                    volume: value as f32,
                });
            }
            key if key.starts_with("collider.")
                || key.starts_with("particle.")
                || key.starts_with("ui.") =>
            {
                self.host_commands.push(HostCommand::SetNodePropNum {
                    node_id: id as u32,
                    key: key.to_string(),
                    value,
                });
            }
            "material.metallic" | "material.roughness" => {
                let metallic = self
                    .host_props_num
                    .get(&(id, "material.metallic".into()))
                    .copied()
                    .unwrap_or(0.0) as f32;
                let roughness = self
                    .host_props_num
                    .get(&(id, "material.roughness".into()))
                    .copied()
                    .unwrap_or(0.5) as f32;
                self.host_commands.push(HostCommand::SetMaterialPbr {
                    node_id: id as u32,
                    metallic,
                    roughness,
                });
            }
            _ => {}
        }
    }

    pub fn set_host_user_data_path(&mut self, path: impl Into<String>) {
        self.host_user_data_path = path.into();
    }

    pub fn add_host_node_tag(&mut self, id: u64, tag: impl Into<String>) {
        let tag = tag.into();
        if tag.is_empty() {
            return;
        }
        let tags = self.host_node_tags.entry(id).or_default();
        if !tags.iter().any(|t| t == &tag) {
            tags.push(tag);
        }
    }

    pub fn remove_host_node_tag(&mut self, id: u64, tag: &str) {
        if let Some(tags) = self.host_node_tags.get_mut(&id) {
            tags.retain(|t| t != tag);
            if tags.is_empty() {
                self.host_node_tags.remove(&id);
            }
        }
    }

    pub fn clear_host_node_tags(&mut self) {
        self.host_node_tags.clear();
    }

    fn resolve_sandboxed_user_path(&self, rel: &str, allow_root: bool) -> Option<std::path::PathBuf> {
        if self.host_user_data_path.is_empty() {
            return None;
        }
        let trimmed = rel.trim();
        if trimmed.contains('\0') || trimmed.contains('\\') || trimmed.contains(':') || trimmed.starts_with('/') {
            return None;
        }
        let mut out = std::path::PathBuf::from(&self.host_user_data_path);
        let mut depth = 0usize;
        for part in trimmed.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." {
                return None;
            }
            out.push(part);
            depth += 1;
        }
        if depth == 0 && !allow_root {
            return None;
        }
        Some(out)
    }

    pub fn set_host_prop_num(&mut self, id: u64, key: impl Into<String>, value: f64) {
        self.host_props_num.insert((id, key.into()), value);
    }

    pub fn set_host_prop_text(&mut self, id: u64, key: impl Into<String>, value: impl Into<String>) {
        self.host_props_text.insert((id, key.into()), value.into());
    }

    pub fn host_signal_handler(&self, name: &str) -> Option<&str> {
        self.host_signal_handlers.get(name).map(|s| s.as_str())
    }

    pub fn gc_step(&mut self, budget: Duration) {
        let top = self.active_reg_top.min(self.regs.len());
        self.gc_roots.clear();
        self.gc_roots.extend_from_slice(&self.regs[..top]);
        self.gc_roots.extend_from_slice(&self.string_handles);
        self.gc_roots.extend_from_slice(&self.globals);
        self.heap.gc_step(&self.gc_roots, budget);
    }

    pub fn set_host_position(&mut self, id: u64, pos: [f32; 3]) {
        self.host_positions.insert(id, pos);
    }

    pub fn set_host_rotation(&mut self, id: u64, rot_deg: [f32; 3]) {
        self.host_rotations.insert(id, rot_deg);
    }

    pub fn set_host_velocity(&mut self, id: u64, vel: [f32; 3]) {
        self.host_velocities.insert(id, vel);
    }

    pub fn set_host_ai_state(&mut self, id: u64, state: u8) {
        self.host_ai_states.insert(id, state);
    }

    pub fn set_host_char_flags(&mut self, id: u64, on_floor: bool, on_wall: bool, on_ceiling: bool) {
        let mut flags = 0u8;
        if on_floor {
            flags |= 1;
        }
        if on_wall {
            flags |= 2;
        }
        if on_ceiling {
            flags |= 4;
        }
        self.host_char_flags.insert(id, flags);
    }

    pub fn set_host_node_name(&mut self, name: String, id: u64) {
        self.host_node_names.insert(name, id);
    }

    pub fn set_host_node_parent(&mut self, id: u64, parent_id: u64) {
        self.host_node_parents.insert(id, parent_id);
    }

    pub fn set_host_joystick(&mut self, id: u64, x: f32, y: f32) {
        self.host_joysticks.insert(id, [x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0)]);
    }

    pub fn set_host_button(&mut self, id: u64, pressed: bool) {
        self.host_buttons.insert(id, pressed);
    }

    pub fn set_host_colliders(&mut self, colliders: Vec<(u64, [f32; 3], [f32; 3])>) {
        self.host_colliders = colliders;
    }

    pub fn set_host_self_id(&mut self, id: u64) {
        self.host_self_id = id;
    }

    pub fn set_host_scale(&mut self, id: u64, scale: [f32; 3]) {
        self.host_scales.insert(id, scale);
    }

    pub fn set_host_var(&mut self, key: String, value: f64) {
        self.host_vars.insert(key, value);
    }

    pub fn set_host_save_var(&mut self, key: String, value: f64) {
        self.host_save_vars.insert(key, value);
    }

    pub fn set_host_save_str(&mut self, key: String, value: String) {
        self.host_save_strs.insert(key, value);
    }

    pub fn remove_host_save_var(&mut self, key: &str) {
        self.host_save_vars.remove(key);
        self.host_save_strs.remove(key);
    }

    pub fn clear_host_save_vars(&mut self) {
        self.host_save_vars.clear();
        self.host_save_strs.clear();
    }

    pub fn set_host_button_clicked(&mut self, id: u64, clicked: bool) {
        self.host_button_clicked.insert(id, clicked);
    }

    pub fn set_host_ui_progress(&mut self, id: u64, value: f32) {
        self.host_ui_progress.insert(id, value);
    }

    pub fn set_host_ui_checked(&mut self, id: u64, checked: bool) {
        self.host_ui_checked.insert(id, checked);
    }

    pub fn set_nav_remaining(&mut self, node_id: u32, dist: f32) {
        self.nav_remaining_map.insert(node_id, dist.max(0.0));
    }

    pub fn clear_nav_remaining(&mut self) {
        self.nav_remaining_map.clear();
    }

    pub fn clear_host_button_clicks(&mut self) {
        self.host_button_clicked.clear();
    }

    pub fn set_host_dt(&mut self, dt: f64) {
        self.host_dt = dt.max(0.0);
    }

    pub fn set_host_gi(&mut self, gi: HostGiState) {
        self.host_gi = gi;
    }

    pub fn host_gi(&self) -> HostGiState {
        self.host_gi
    }

    pub fn set_host_next_spawn_id(&mut self, next_id: u32) {
        self.host_next_spawn_id = next_id;
    }

    pub fn host_next_spawn_id(&self) -> u32 {
        self.host_next_spawn_id
    }

    pub fn set_host_timers(
        &mut self,
        timers: HashMap<String, f64>,
        done: std::collections::HashSet<String>,
    ) {
        self.host_timers = timers;
        self.host_timers_done = done;
    }

    pub fn set_host_signals(&mut self, signals: HashMap<String, f64>) {
        self.host_signals = signals;
    }

    pub fn remove_host_node(&mut self, id: u64) {
        self.host_positions.remove(&id);
        self.host_rotations.remove(&id);
        self.host_scales.remove(&id);
        self.host_velocities.remove(&id);
        self.host_node_parents.remove(&id);
        self.host_node_parents.retain(|_, parent| *parent != id);
    }

    pub fn clear_host_node_parent(&mut self, id: u64) {
        self.host_node_parents.remove(&id);
    }

    fn up_from_euler_deg(rot_deg: [f32; 3]) -> [f64; 3] {
        let rx = f64::from(rot_deg[0]).to_radians();
        let ry = f64::from(rot_deg[1]).to_radians();
        let sp = rx.sin();
        let cp = rx.cos();
        [ry.sin() * sp, cp, ry.cos() * sp]
    }

    fn forward_from_euler_deg(rot_deg: [f32; 3]) -> [f64; 3] {
        let rx = f64::from(rot_deg[0]).to_radians();
        let ry = f64::from(rot_deg[1]).to_radians();
        let cp = rx.cos();
        [-ry.sin() * cp, rx.sin(), -ry.cos() * cp]
    }

    fn right_from_euler_deg(rot_deg: [f32; 3]) -> [f64; 3] {
        let ry = f64::from(rot_deg[1]).to_radians();
        [ry.cos(), 0.0, -ry.sin()]
    }

    fn cast_aabb_query(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        radius: f32,
        max_dist: f32,
    ) -> Option<(u64, f32)> {
        let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
        if len_sq < 1.0e-12 || !max_dist.is_finite() || max_dist <= 0.0 {
            return None;
        }
        let inv_len = len_sq.sqrt().recip();
        let d = [dir[0] * inv_len, dir[1] * inv_len, dir[2] * inv_len];
        let pad = radius.max(0.0);
        let mut best: Option<(u64, f32)> = None;
        for &(nid, bmin, bmax) in &self.host_colliders {
            if nid == self.host_self_id && self.host_self_id != 0 {
                continue;
            }
            let min = [bmin[0] - pad, bmin[1] - pad, bmin[2] - pad];
            let max = [bmax[0] + pad, bmax[1] + pad, bmax[2] + pad];
            let mut tmin = 0.0_f32;
            let mut tmax = max_dist;
            let mut hit = true;
            for axis in 0..3 {
                if d[axis].abs() < 1.0e-8 {
                    if origin[axis] < min[axis] || origin[axis] > max[axis] {
                        hit = false;
                        break;
                    }
                } else {
                    let inv = 1.0 / d[axis];
                    let mut t1 = (min[axis] - origin[axis]) * inv;
                    let mut t2 = (max[axis] - origin[axis]) * inv;
                    if t1 > t2 {
                        std::mem::swap(&mut t1, &mut t2);
                    }
                    tmin = tmin.max(t1);
                    tmax = tmax.min(t2);
                    if tmin > tmax {
                        hit = false;
                        break;
                    }
                }
            }
            if hit && tmin >= 0.0 && tmin <= max_dist {
                if best.map(|(_, bd)| tmin < bd).unwrap_or(true) {
                    best = Some((nid, tmin));
                }
            }
        }
        best
    }

    pub fn set_host_input(&mut self, input_x: f32, input_y: f32, pressed_mask: u64) {
        self.host_input_x = input_x.clamp(-1.0, 1.0);
        self.host_input_y = input_y.clamp(-1.0, 1.0);
        self.host_pressed_mask = pressed_mask;
    }

    fn host_string_at(&self, reg: usize) -> String {
        let v = self.regs.get(reg).copied().unwrap_or(Value::NIL);
        match v.as_handle().and_then(|h| self.heap.get(h)) {
            Some(ObjKind::String(s)) => s.clone(),
            _ => String::new(),
        }
    }

    pub fn set_host_mouse(&mut self, x: f32, y: f32, dx: f32, dy: f32, buttons: u8, just: u8) {
        self.host_mouse = [x, y, dx, dy];
        self.host_mouse_buttons = buttons;
        self.host_mouse_just = just;
    }

    pub fn set_host_gamepad(
        &mut self,
        axis_x: f32,
        axis_y: f32,
        buttons: std::collections::HashSet<String>,
        connected: bool,
    ) {
        self.host_gamepad_axis = [axis_x, axis_y];
        self.host_gamepad_buttons = buttons;
        self.host_gamepad_connected = connected;
    }

    pub fn set_host_touches(&mut self, touches: Vec<[f32; 2]>, just: Vec<bool>) {
        self.host_touches_down = vec![true; touches.len()];
        self.host_touches_just = just;
        self.host_touches = touches;
    }

    pub fn set_host_overlap_nodes(&mut self, nodes: Vec<i32>) {
        self.host_overlap_nodes = nodes;
    }

    pub fn set_host_project_num(&mut self, key: impl Into<String>, value: f64) {
        self.host_project_nums.insert(key.into(), value);
    }

    pub fn set_host_project_text(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.host_project_texts.insert(key.into(), value.into());
    }

    pub fn set_host_fov(&mut self, id: u64, fov: f32) {
        self.host_fov.insert(id, fov);
    }

    pub fn set_host_visible(&mut self, id: u64, visible: bool) {
        self.host_visible.insert(id, visible);
    }

    pub fn set_host_light_intensity(&mut self, id: u64, intensity: f32) {
        self.host_light_intensity.insert(id, intensity);
    }

    fn overlap_sphere_nodes(&self, cx: f32, cy: f32, cz: f32, radius: f32) -> Vec<i32> {
        let r2 = radius * radius;
        let mut out = Vec::new();
        for &(id, min, max) in &self.host_colliders {
            let qx = cx.clamp(min[0], max[0]);
            let qy = cy.clamp(min[1], max[1]);
            let qz = cz.clamp(min[2], max[2]);
            let dx = cx - qx;
            let dy = cy - qy;
            let dz = cz - qz;
            if dx * dx + dy * dy + dz * dz <= r2 {
                out.push(id.min(i32::MAX as u64) as i32);
            }
        }
        out
    }

    fn overlap_box_nodes(
        &self,
        cx: f32,
        cy: f32,
        cz: f32,
        hx: f32,
        hy: f32,
        hz: f32,
    ) -> Vec<i32> {
        let amin = [cx - hx, cy - hy, cz - hz];
        let amax = [cx + hx, cy + hy, cz + hz];
        let mut out = Vec::new();
        for &(id, min, max) in &self.host_colliders {
            if amin[0] <= max[0]
                && amax[0] >= min[0]
                && amin[1] <= max[1]
                && amax[1] >= min[1]
                && amin[2] <= max[2]
                && amax[2] >= min[2]
            {
                out.push(id.min(i32::MAX as u64) as i32);
            }
        }
        out
    }

    pub fn is_yielded(&self) -> bool {
        self.yielded
    }

    pub fn resume_function_id(&self) -> u16 {
        self.resume_fn_id as u16
    }

    pub fn tick_wait(&mut self, dt: f32) {
        if self.wait_remaining > 0.0 {
            self.wait_remaining = (self.wait_remaining - dt.max(0.0)).max(0.0);
        }
    }

    pub fn wait_remaining(&self) -> f32 {
        self.wait_remaining
    }

    pub fn set_host_mouse_delta(&mut self, dx: f32, dy: f32) {
        self.host_mouse_dx = if dx.is_finite() { dx } else { 0.0 };
        self.host_mouse_dy = if dy.is_finite() { dy } else { 0.0 };
    }

    pub fn set_host_input_actions(
        &mut self,
        actions_down: HashMap<String, f32>,
        actions_just_pressed: std::collections::HashSet<String>,
        keys_down: std::collections::HashSet<String>,
        keys_just_pressed: std::collections::HashSet<String>,
    ) {
        self.host_actions_down = actions_down;
        self.host_actions_just_pressed = actions_just_pressed;
        self.host_keys_down = keys_down;
        self.host_keys_just_pressed = keys_just_pressed;
    }

    pub fn set_elapsed_secs(&mut self, secs: f32) {
        self.elapsed_secs = if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            0.0
        };
    }

    fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn clear_host_positions(&mut self) {
        self.host_positions.clear();
    }

    pub fn drain_host_commands(&mut self) -> Vec<HostCommand> {
        std::mem::take(&mut self.host_commands)
    }

    pub fn drain_host_commands_into(&mut self, out: &mut Vec<HostCommand>) {
        out.extend(self.host_commands.drain(..));
    }

    pub fn has_function(&self, name: &str) -> bool {
        self.module.fn_lookup.contains_key(name)
    }

    pub fn function_id(&self, name: &str) -> Option<u16> {
        self.module.fn_lookup.get(name).copied()
    }

    pub fn function_arity(&self, name: &str) -> Option<u8> {
        let &id = self.module.fn_lookup.get(name)?;
        Some(self.module.functions[id as usize].arity)
    }

    pub fn call_id(&mut self, fn_id: u16, args: &[Value]) -> Result<Value, VmError> {
        self.call_id_inner(fn_id, args, None)
    }

    pub fn call_id_with_raycast(
        &mut self,
        fn_id: u16,
        args: &[Value],
        host_raycast: HostRaycastFn<'_>,
    ) -> Result<Value, VmError> {
        self.call_id_inner(fn_id, args, Some(host_raycast))
    }

    fn call_id_inner(
        &mut self,
        fn_id: u16,
        args: &[Value],
        host_raycast: Option<HostRaycastFn<'_>>,
    ) -> Result<Value, VmError> {
        let idx = fn_id as usize;
        if idx >= self.module.functions.len() {
            return Err(VmError::IndexOutOfBounds);
        }
        let needed = REG_FRAME_GUARD.max(args.len());
        if self.regs.len() < needed {
            self.regs.resize(needed, Value::NIL);
            self.simd_regs.resize(needed, [0.0; 4]);
        }
        if self.frames.len() < 256 {
            self.frames.resize(256, CallFrame::EMPTY);
        }
        for (i, &arg) in args.iter().enumerate() {
            self.regs[i] = arg;
        }
        let entry_regs = (self.module.functions[idx].max_regs as usize).max(args.len());
        self.active_reg_top = entry_regs;
        let res = self.run_loop(idx, host_raycast);
        if !matches!(res, Err(VmError::Yielded)) {
            self.active_reg_top = 0;
        }
        res
    }

    pub fn call(&mut self, fn_name: &str, args: &[Value]) -> Result<Value, VmError> {
        let fn_id = self
            .function_id(fn_name)
            .ok_or_else(|| VmError::FunctionNotFound(fn_name.to_string()))?;
        self.call_id(fn_id, args)
    }

    fn run_loop(
        &mut self,
        entry_fn_id: usize,
        host_raycast: Option<HostRaycastFn<'_>>,
    ) -> Result<Value, VmError> {
        let funcs = self.module.functions.as_ptr();
        let consts = self.module.constants.as_ptr();
        let mut regs = self.regs.as_mut_ptr();
        let mut simd = self.simd_regs.as_mut_ptr();
        let mut frames_ptr = self.frames.as_mut_ptr();
        let mut frames_cap = self.frames.len();

        let num_funcs = self.module.functions.len();
        let max_call_depth = self.max_call_depth;
        let mut fuel = self.instruction_limit;

        let mut fn_id = entry_fn_id;
        let mut base: usize = 0;
        let mut pc: usize = 0;
        let mut sp: usize = 0;
        if self.yielded && self.resume_fn_id == entry_fn_id && self.wait_remaining <= 0.0 {
            fn_id = self.resume_fn_id;
            pc = self.resume_pc;
            base = self.resume_base;
            sp = self.resume_sp;
            self.yielded = false;
        }
        let mut code = unsafe { (*funcs.add(fn_id)).code.as_ptr() };

        loop {
            if fuel == 0 {
                self.active_reg_top = 0;
                return Err(self.record_err(fn_id, pc, VmError::FuelExhausted));
            }
            fuel -= 1;
            debug_assert!(pc < unsafe { (*funcs.add(fn_id)).code.len() });
            let ins = unsafe { *code.add(pc) };
            pc += 1;

            let op = decode_op(ins);
            let a = decode_a(ins);
            let b = decode_b(ins);
            let c = decode_c(ins);

            match op {
                OP_LOAD_NIL => unsafe {
                    *regs.add(base + a) = Value::NIL;
                },
                OP_LOAD_BOOL => unsafe {
                    *regs.add(base + a) = Value::from_bool(b != 0);
                },
                OP_LOAD_I16 => unsafe {
                    let sbx = decode_sbx(ins) as i32;
                    *regs.add(base + a) = Value::from_i32(sbx);
                },
                OP_LOAD_K => unsafe {
                    let bx = decode_bx(ins);
                    *regs.add(base + a) = *consts.add(bx);
                },
                OP_LOAD_STR => {
                    let bx = decode_bx(ins);
                    let val = *self
                        .string_handles
                        .get(bx)
                        .ok_or(VmError::IndexOutOfBounds)?;
                    unsafe {
                        *regs.add(base + a) = val;
                    }
                }
                OP_MOVE => unsafe {
                    *regs.add(base + a) = *regs.add(base + b);
                    if c != 0 {
                        *simd.add(base + a) = *simd.add(base + b);
                    }
                },
                OP_ADD_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_add(rv));
                },
                OP_ADD_IMM_I => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let imm = c as u8 as i8 as i32;
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_add(imm));
                },
                OP_SUB_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_sub(rv));
                },
                OP_MUL_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_mul(rv));
                },
                OP_DIV_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    if rv == 0 {
                        return Err(self.record_err(fn_id, pc, VmError::DivisionByZero));
                    }
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_div(rv));
                },
                OP_MOD_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    if rv == 0 {
                        return Err(self.record_err(fn_id, pc, VmError::DivisionByZero));
                    }
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_rem(rv));
                },
                OP_NEG_I => unsafe {
                    let v = (*regs.add(base + b)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(v.wrapping_neg());
                },
                OP_ADD_FF => unsafe {
                    let lv = numeric_f64(*regs.add(base + b));
                    let rv = numeric_f64(*regs.add(base + c));
                    *regs.add(base + a) = Value::from_f64(lv + rv);
                },
                OP_SUB_FF => unsafe {
                    let lv = numeric_f64(*regs.add(base + b));
                    let rv = numeric_f64(*regs.add(base + c));
                    *regs.add(base + a) = Value::from_f64(lv - rv);
                },
                OP_MUL_FF => unsafe {
                    let lv = numeric_f64(*regs.add(base + b));
                    let rv = numeric_f64(*regs.add(base + c));
                    *regs.add(base + a) = Value::from_f64(lv * rv);
                },
                OP_DIV_FF => unsafe {
                    let lv = numeric_f64(*regs.add(base + b));
                    let rv = numeric_f64(*regs.add(base + c));
                    *regs.add(base + a) = Value::from_f64(lv / rv);
                },
                OP_NEG_F => unsafe {
                    let v = (*regs.add(base + b)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(-v);
                },
                OP_NOT => unsafe {
                    let v = (*regs.add(base + b)).as_bool_unchecked();
                    *regs.add(base + a) = Value::from_bool(!v);
                },
                OP_EQ_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv == rv);
                },
                OP_LT_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv < rv);
                },
                OP_LE_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv <= rv);
                },
                OP_EQ_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv == rv);
                },
                OP_LT_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv < rv);
                },
                OP_LE_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_bool(lv <= rv);
                },
                OP_JMP => {
                    let sbx = decode_sbx(ins);
                    pc = (pc as isize + sbx) as usize;
                }
                OP_JMP_IF_FALSE => unsafe {
                    let cond = (*regs.add(base + a)).as_bool_unchecked();
                    if !cond {
                        let sbx = decode_sbx(ins);
                        pc = (pc as isize + sbx) as usize;
                    }
                },
                OP_FOR_PREP_I => unsafe {
                    let cur = (*regs.add(base + a)).as_i32_unchecked();
                    let limit = (*regs.add(base + a + 1)).as_i32_unchecked();
                    if cur >= limit {
                        let sbx = decode_sbx(ins);
                        pc = (pc as isize + sbx) as usize;
                    }
                },
                OP_FOR_STEP_I => unsafe {
                    let next = (*regs.add(base + a)).as_i32_unchecked().wrapping_add(1);
                    let limit = (*regs.add(base + a + 1)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(next);
                    if next < limit {
                        let sbx = decode_sbx(ins);
                        pc = (pc as isize + sbx) as usize;
                    }
                },
                OP_LT_JMP_I => unsafe {
                    let lv = (*regs.add(base + a)).as_i32_unchecked();
                    let rv = (*regs.add(base + b)).as_i32_unchecked();
                    if (lv < rv) == (c != 0) {
                        let jmp_ins = *code.add(pc);
                        pc = ((pc + 1) as isize + decode_sbx(jmp_ins)) as usize;
                    } else {
                        pc += 1;
                    }
                },
                OP_LE_JMP_I => unsafe {
                    let lv = (*regs.add(base + a)).as_i32_unchecked();
                    let rv = (*regs.add(base + b)).as_i32_unchecked();
                    if (lv <= rv) == (c != 0) {
                        let jmp_ins = *code.add(pc);
                        pc = ((pc + 1) as isize + decode_sbx(jmp_ins)) as usize;
                    } else {
                        pc += 1;
                    }
                },
                OP_EQ_JMP_I => unsafe {
                    let lv = (*regs.add(base + a)).as_i32_unchecked();
                    let rv = (*regs.add(base + b)).as_i32_unchecked();
                    if (lv == rv) == (c != 0) {
                        let jmp_ins = *code.add(pc);
                        pc = ((pc + 1) as isize + decode_sbx(jmp_ins)) as usize;
                    } else {
                        pc += 1;
                    }
                },
                OP_LT_IMM_JMP_I => unsafe {
                    let lv = (*regs.add(base + a)).as_i32_unchecked();
                    let rv = b as u8 as i8 as i32;
                    if (lv < rv) == (c != 0) {
                        let jmp_ins = *code.add(pc);
                        pc = ((pc + 1) as isize + decode_sbx(jmp_ins)) as usize;
                    } else {
                        pc += 1;
                    }
                },
                OP_LE_IMM_JMP_I => unsafe {
                    let lv = (*regs.add(base + a)).as_i32_unchecked();
                    let rv = b as u8 as i8 as i32;
                    if (lv <= rv) == (c != 0) {
                        let jmp_ins = *code.add(pc);
                        pc = ((pc + 1) as isize + decode_sbx(jmp_ins)) as usize;
                    } else {
                        pc += 1;
                    }
                },
                OP_CALL => {
                    let new_base = base + b;
                    let callee_id = c;
                    if sp >= max_call_depth {
                        self.active_reg_top = 0;
                        return Err(self.record_err(fn_id, pc, VmError::CallDepthExceeded));
                    }
                    if callee_id >= num_funcs {
                        self.active_reg_top = 0;
                        return Err(VmError::IndexOutOfBounds);
                    }
                    if new_base + REG_FRAME_GUARD > self.regs.len() {
                        let new_len = (new_base + REG_FRAME_GUARD).max(self.regs.len() * 2);
                        self.regs.resize(new_len, Value::NIL);
                        self.simd_regs.resize(new_len, [0.0; 4]);
                        regs = self.regs.as_mut_ptr();
                        simd = self.simd_regs.as_mut_ptr();
                    }
                    if sp >= frames_cap {
                        self.frames.resize(frames_cap * 2, CallFrame::EMPTY);
                        frames_ptr = self.frames.as_mut_ptr();
                        frames_cap = self.frames.len();
                    }
                    unsafe {
                        *frames_ptr.add(sp) = CallFrame {
                            fn_id,
                            pc,
                            base,
                            ret_reg: base + a,
                        };
                    }
                    sp += 1;
                    fn_id = callee_id;
                    base = new_base;
                    pc = 0;
                    let callee_max = unsafe { (*funcs.add(callee_id)).max_regs as usize };
                    self.active_reg_top = (new_base + callee_max).min(self.regs.len());
                    code = unsafe { (*funcs.add(callee_id)).code.as_ptr() };
                }
                OP_CALL_METHOD | OP_CALL_SUPER => {
                    let from_super = decode_op(ins) == OP_CALL_SUPER;
                    let name_idx = unsafe { *code.add(pc) } as usize;
                    pc += 1;
                    let arg_base = unsafe { *code.add(pc) } as usize;
                    pc += 1;
                    let obj = unsafe { *regs.add(base + b) };
                    let Some(handle) = obj.as_handle() else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    let proto = match self.heap.get(handle) {
                        Some(ObjKind::Struct { proto, .. }) => *proto,
                        _ => return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds)),
                    };
                    let method_name = self
                        .module
                        .string_constants
                        .get(name_idx)
                        .cloned()
                        .unwrap_or_default();
                    let mut cursor = if from_super {
                        self.module.structs.get(proto as usize).and_then(|s| s.parent)
                    } else {
                        Some(proto)
                    };
                    let mut callee_id = None;
                    while let Some(pid) = cursor {
                        if let Some(found) = self
                            .module
                            .structs
                            .get(pid as usize)
                            .and_then(|s| s.methods.get(&method_name).copied())
                        {
                            callee_id = Some(found as usize);
                            break;
                        }
                        cursor = self.module.structs.get(pid as usize).and_then(|s| s.parent);
                    }
                    let Some(callee_id) = callee_id else {
                        return Err(self.record_err(
                            fn_id,
                            pc,
                            VmError::FunctionNotFound(method_name),
                        ));
                    };
                    let new_base = base + arg_base;
                    if new_base + REG_FRAME_GUARD > self.regs.len() {
                        let new_len = (new_base + REG_FRAME_GUARD).max(self.regs.len() * 2);
                        self.regs.resize(new_len, Value::NIL);
                        self.simd_regs.resize(new_len, [0.0; 4]);
                        regs = self.regs.as_mut_ptr();
                        simd = self.simd_regs.as_mut_ptr();
                    }
                    unsafe {
                        for i in (0..c).rev() {
                            *regs.add(new_base + 1 + i) = *regs.add(base + arg_base + i);
                        }
                        *regs.add(new_base) = obj;
                        *frames_ptr.add(sp) = CallFrame {
                            fn_id,
                            pc,
                            base,
                            ret_reg: base + a,
                        };
                    }
                    if sp >= max_call_depth {
                        return Err(self.record_err(fn_id, pc, VmError::CallDepthExceeded));
                    }
                    sp += 1;
                    fn_id = callee_id;
                    base = new_base;
                    pc = 0;
                    let callee_max = unsafe { (*funcs.add(callee_id)).max_regs as usize };
                    self.active_reg_top = (new_base + callee_max).min(self.regs.len());
                    code = unsafe { (*funcs.add(callee_id)).code.as_ptr() };
                }
                OP_RET => unsafe {
                    let ret_val = *regs.add(base + a);
                    if sp == 0 {
                        self.active_reg_top = 0;
                        return Ok(ret_val);
                    }
                    let ret_simd = if b != 0 { *simd.add(base + a) } else { [0.0; 4] };
                    sp -= 1;
                    let prev = *frames_ptr.add(sp);
                    *regs.add(prev.ret_reg) = ret_val;
                    if b != 0 {
                        *simd.add(prev.ret_reg) = ret_simd;
                    }
                    fn_id = prev.fn_id;
                    base = prev.base;
                    pc = prev.pc;
                    let prev_max = (*funcs.add(fn_id)).max_regs as usize;
                    self.active_reg_top = (base + prev_max).max(prev.ret_reg + 1);
                    code = (*funcs.add(fn_id)).code.as_ptr();
                },
                OP_RET_VOID => {
                    if sp == 0 {
                        self.active_reg_top = 0;
                        return Ok(Value::NIL);
                    }
                    sp -= 1;
                    let prev = unsafe { *frames_ptr.add(sp) };
                    fn_id = prev.fn_id;
                    base = prev.base;
                    pc = prev.pc;
                    let prev_max = unsafe { (*funcs.add(fn_id)).max_regs as usize };
                    self.active_reg_top = base + prev_max;
                    code = unsafe { (*funcs.add(fn_id)).code.as_ptr() };
                }
                OP_NEW_LIST => {
                    let items = self.regs[base + b..base + b + c].to_vec();
                    let h = self.heap.alloc_list(items);
                    unsafe {
                        *regs.add(base + a) = Value::from_handle(h);
                    }
                }
                OP_LIST_GET => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let idx = unsafe { (*regs.add(base + c)).as_i32_unchecked() as usize };
                    let Some(ObjKind::List(items)) = self.heap.get(h) else {
                        return Err(VmError::IndexOutOfBounds);
                    };
                    let val = *items.get(idx).ok_or(VmError::IndexOutOfBounds)?;
                    unsafe {
                        *regs.add(base + a) = val;
                    }
                }
                OP_LIST_SET => {
                    let h = unsafe { *regs.add(base + a) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let idx = unsafe { (*regs.add(base + b)).as_i32_unchecked() as usize };
                    let val = unsafe { *regs.add(base + c) };
                    self.heap.write_barrier(h, val);
                    let list = self
                        .heap
                        .get_list_mut(h)
                        .ok_or(VmError::IndexOutOfBounds)?;
                    if idx >= list.len() {
                        return Err(VmError::IndexOutOfBounds);
                    }
                    list[idx] = val;
                }
                OP_LIST_LEN => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let Some(ObjKind::List(items)) = self.heap.get(h) else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    unsafe {
                        *regs.add(base + a) = Value::from_i32(items.len() as i32);
                    }
                }
                OP_LIST_PUSH => {
                    let h = unsafe { *regs.add(base + a) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let val = unsafe { *regs.add(base + b) };
                    self.heap.write_barrier(h, val);
                    let Some(list) = self.heap.get_list_mut(h) else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    list.push(val);
                }
                OP_LIST_POP => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let Some(list) = self.heap.get_list_mut(h) else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    let Some(val) = list.pop() else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    unsafe {
                        *regs.add(base + a) = val;
                    }
                }
                OP_STR_LEN => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let Some(ObjKind::String(s)) = self.heap.get(h) else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    unsafe {
                        *regs.add(base + a) = Value::from_i32(s.len() as i32);
                    }
                }
                OP_STR_CONCAT => {
                    let h1 = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let h2 = unsafe { *regs.add(base + c) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let (Some(ObjKind::String(s1)), Some(ObjKind::String(s2))) =
                        (self.heap.get(h1), self.heap.get(h2))
                    else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    let mut combined = String::with_capacity(s1.len() + s2.len());
                    combined.push_str(s1);
                    combined.push_str(s2);
                    let out_h = self.heap.alloc_string(&combined);
                    unsafe {
                        *regs.add(base + a) = Value::from_handle(out_h);
                    }
                }
                OP_EQ_STR => {
                    let h1 = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let h2 = unsafe { *regs.add(base + c) }
                        .as_handle()
                        .ok_or_else(|| self.record_err(fn_id, pc, VmError::IndexOutOfBounds))?;
                    let (Some(ObjKind::String(s1)), Some(ObjKind::String(s2))) =
                        (self.heap.get(h1), self.heap.get(h2))
                    else {
                        return Err(self.record_err(fn_id, pc, VmError::IndexOutOfBounds));
                    };
                    let eq = s1 == s2;
                    unsafe {
                        *regs.add(base + a) = Value::from_bool(eq);
                    }
                }
                OP_VEC3_NEW => unsafe {
                    let vx = (*regs.add(base + b)).as_f64_unchecked() as f32;
                    let vy = (*regs.add(base + b + 1)).as_f64_unchecked() as f32;
                    let vz = (*regs.add(base + b + 2)).as_f64_unchecked() as f32;
                    *simd.add(base + a) = [vx, vy, vz, 0.0];
                },
                OP_VEC3_ADD => unsafe {
                    let l = *simd.add(base + b);
                    let r = *simd.add(base + c);
                    *simd.add(base + a) = [l[0] + r[0], l[1] + r[1], l[2] + r[2], 0.0];
                },
                OP_VEC3_SUB => unsafe {
                    let l = *simd.add(base + b);
                    let r = *simd.add(base + c);
                    *simd.add(base + a) = [l[0] - r[0], l[1] - r[1], l[2] - r[2], 0.0];
                },
                OP_VEC3_MUL_S => unsafe {
                    let l = *simd.add(base + b);
                    let s = (*regs.add(base + c)).as_f64_unchecked() as f32;
                    *simd.add(base + a) = [l[0] * s, l[1] * s, l[2] * s, 0.0];
                },
                OP_VEC3_DOT => unsafe {
                    let l = *simd.add(base + b);
                    let r = *simd.add(base + c);
                    let dot = (l[0] * r[0] + l[1] * r[1] + l[2] * r[2]) as f64;
                    *regs.add(base + a) = Value::from_f64(dot);
                },
                OP_VEC3_FIELD => unsafe {
                    let v = (*simd.add(base + b))[c];
                    *regs.add(base + a) = Value::from_f64(v as f64);
                },
                OP_BUILTIN_SQRT => unsafe {
                    let v = (*regs.add(base + b)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(v.sqrt());
                },
                OP_BUILTIN_ABS => unsafe {
                    let v = (*regs.add(base + b)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(v.abs());
                },
                OP_BUILTIN_SIN => unsafe {
                    let v = (*regs.add(base + b)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(v.sin());
                },
                OP_BUILTIN_COS => unsafe {
                    let v = (*regs.add(base + b)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(v.cos());
                },
                OP_STD_CALL => unsafe {
                    let a = decode_a(ins);
                    let b = decode_b(ins);
                    let c = decode_c(ins);
                    let f64_at = |offset: usize| -> f64 {
                        let v = *regs.add(base + b + offset);
                        if v.is_i32() {
                            f64::from(v.as_i32_unchecked())
                        } else if v.is_f64() {
                            v.as_f64_unchecked()
                        } else {
                            0.0
                        }
                    };
                    match c as u8 {
                        x if x == StdFn::StrSplit as u8 => {
                            let s = self.host_string_at(base + b);
                            let sep = self.host_string_at(base + b + 1);
                            let parts: Vec<String> = if sep.is_empty() {
                                s.chars().map(|ch| ch.to_string()).collect()
                            } else {
                                s.split(&sep).map(|p| p.to_string()).collect()
                            };
                            let mut vals = Vec::with_capacity(parts.len());
                            for part in parts {
                                let sh = self.heap.alloc_string(&part);
                                vals.push(Value::from_handle(sh));
                            }
                            let lh = self.heap.alloc_list(vals);
                            *regs.add(base + a) = Value::from_handle(lh);
                        }
                        x if x == StdFn::StrTrim as u8 => {
                            let s = self.host_string_at(base + b);
                            let h = self.heap.alloc_string(s.trim());
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::StrReplace as u8 => {
                            let s = self.host_string_at(base + b);
                            let from = self.host_string_at(base + b + 1);
                            let to = self.host_string_at(base + b + 2);
                            let out = if from.is_empty() { s } else { s.replace(&from, &to) };
                            let h = self.heap.alloc_string(&out);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::StrLower as u8 => {
                            let s = self.host_string_at(base + b).to_lowercase();
                            let h = self.heap.alloc_string(&s);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::StrUpper as u8 => {
                            let s = self.host_string_at(base + b).to_uppercase();
                            let h = self.heap.alloc_string(&s);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::StrStartsWith as u8 => {
                            let s = self.host_string_at(base + b);
                            let pref = self.host_string_at(base + b + 1);
                            *regs.add(base + a) = Value::from_i32(if s.starts_with(&pref) { 1 } else { 0 });
                        }
                        x if x == StdFn::StrEndsWith as u8 => {
                            let s = self.host_string_at(base + b);
                            let suf = self.host_string_at(base + b + 1);
                            *regs.add(base + a) = Value::from_i32(if s.ends_with(&suf) { 1 } else { 0 });
                        }
                        x if x == StdFn::StrSub as u8 => {
                            let s = self.host_string_at(base + b);
                            let start = (f64_at(1) as i32).max(0) as usize;
                            let len = (f64_at(2) as i32).max(0) as usize;
                            let out: String = s.chars().skip(start).take(len).collect();
                            let h = self.heap.alloc_string(&out);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::StrIndexOf as u8 => {
                            let s = self.host_string_at(base + b);
                            let needle = self.host_string_at(base + b + 1);
                            let idx = s
                                .find(&needle)
                                .map(|byte_idx| s[..byte_idx].chars().count() as i32)
                                .unwrap_or(-1);
                            *regs.add(base + a) = Value::from_i32(idx);
                        }
                        x if x == StdFn::StrJoin as u8 => {
                            let list_val = *regs.add(base + b);
                            let sep = self.host_string_at(base + b + 1);
                            let items: Vec<Value> = list_val
                                .as_handle()
                                .and_then(|hh| match self.heap.get(hh) {
                                    Some(ObjKind::List(v)) => Some(v.clone()),
                                    _ => None,
                                })
                                .unwrap_or_default();
                            let mut parts = Vec::with_capacity(items.len());
                            for item in items {
                                let part = item
                                    .as_handle()
                                    .and_then(|sh| match self.heap.get(sh) {
                                        Some(ObjKind::String(st)) => Some(st.clone()),
                                        _ => None,
                                    })
                                    .unwrap_or_default();
                                parts.push(part);
                            }
                            let joined = parts.join(&sep);
                            let h = self.heap.alloc_string(&joined);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::ParseNum as u8 => {
                            let s = self.host_string_at(base + b);
                            let v = s.trim().parse::<f64>().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(if v.is_finite() { v } else { 0.0 });
                        }
                        x if x == StdFn::ParseInt as u8 => {
                            let s = self.host_string_at(base + b);
                            let v = s
                                .trim()
                                .parse::<i32>()
                                .or_else(|_| s.trim().parse::<f64>().map(|f| f as i32))
                                .unwrap_or(0);
                            *regs.add(base + a) = Value::from_i32(v);
                        }
                        x if x == StdFn::IntToStr as u8 => {
                            let v = f64_at(0) as i32;
                            let h = self.heap.alloc_string(&v.to_string());
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == StdFn::MapRemove as u8 => {
                            let map_val = *regs.add(base + b);
                            let key = self.host_string_at(base + b + 1);
                            let mut removed = false;
                            if let Some(mh) = map_val.as_handle() {
                                let matching_idx = match self.heap.get(mh) {
                                    Some(ObjKind::Map(entries)) => entries.iter().position(|(k, _)| {
                                        k.as_handle()
                                            .and_then(|kh| match self.heap.get(kh) {
                                                Some(ObjKind::String(ks)) => Some(ks == &key),
                                                _ => None,
                                            })
                                            .unwrap_or(false)
                                    }),
                                    _ => None,
                                };
                                if let Some(idx) = matching_idx {
                                    if let Some(entries) = self.heap.get_map_mut(mh) {
                                        entries.remove(idx);
                                        removed = true;
                                    }
                                }
                            }
                            *regs.add(base + a) = Value::from_i32(if removed { 1 } else { 0 });
                        }
                        x if x == StdFn::MapClear as u8 => {
                            let map_val = *regs.add(base + b);
                            if let Some(mh) = map_val.as_handle() {
                                if let Some(entries) = self.heap.get_map_mut(mh) {
                                    entries.clear();
                                }
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == StdFn::LerpAngle as u8 => {
                            let a_deg = f64_at(0);
                            let b_deg = f64_at(1);
                            let t = f64_at(2).clamp(0.0, 1.0);
                            let mut diff = (b_deg - a_deg) % 360.0;
                            if diff > 180.0 {
                                diff -= 360.0;
                            } else if diff < -180.0 {
                                diff += 360.0;
                            }
                            *regs.add(base + a) = Value::from_f64(a_deg + diff * t);
                        }
                        x if x == StdFn::MoveToward as u8 => {
                            let cur = f64_at(0);
                            let target = f64_at(1);
                            let max_d = f64_at(2).abs();
                            let diff = target - cur;
                            let out = if diff.abs() <= max_d {
                                target
                            } else {
                                cur + diff.signum() * max_d
                            };
                            *regs.add(base + a) = Value::from_f64(out);
                        }
                        x if x == StdFn::Smoothstep as u8 => {
                            let e0 = f64_at(0);
                            let e1 = f64_at(1);
                            let x_val = f64_at(2);
                            let t = if (e1 - e0).abs() < 1e-12 {
                                if x_val < e0 { 0.0 } else { 1.0 }
                            } else {
                                ((x_val - e0) / (e1 - e0)).clamp(0.0, 1.0)
                            };
                            *regs.add(base + a) = Value::from_f64(t * t * (3.0 - 2.0 * t));
                        }
                        x if x == StdFn::UnixTime as u8 => {
                            let secs = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs_f64())
                                .unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(secs);
                        }
                        _ => return Err(VmError::InvalidOpcode(OP_STD_CALL)),
                    }
                }
                OP_HOST_CALL => unsafe {
                    let arg0 = *regs.add(base + b);
                    let id_u64 = if arg0.is_i32() {
                        arg0.as_i32_unchecked().max(0) as u64
                    } else if arg0.is_f64() {
                        arg0.as_f64_unchecked().max(0.0) as u64
                    } else {
                        0
                    };
                    let f64_at = |offset: usize| -> f64 {
                        let v = *regs.add(base + b + offset);
                        if v.is_f64() {
                            v.as_f64_unchecked()
                        } else if v.is_i32() {
                            f64::from(v.as_i32_unchecked())
                        } else {
                            0.0
                        }
                    };
                    let f32_at = |offset: usize| -> f32 {
                        let v = *regs.add(base + b + offset);
                        if v.is_f64() {
                            v.as_f64_unchecked() as f32
                        } else if v.is_i32() {
                            v.as_i32_unchecked() as f32
                        } else {
                            0.0
                        }
                    };
                    match c as u8 {
                        x if x == HostFn::MoveNode as u8 => {
                            let delta = [f32_at(1), f32_at(2), f32_at(3)];
                            let entry = self.host_positions.entry(id_u64).or_insert([0.0; 3]);
                            entry[0] += delta[0];
                            entry[1] += delta[1];
                            entry[2] += delta[2];
                            self.host_commands.push(HostCommand::MoveNode { id: id_u64, delta });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetPos as u8 => {
                            let pos = [f32_at(1), f32_at(2), f32_at(3)];
                            self.host_positions.insert(id_u64, pos);
                            self.host_commands.push(HostCommand::SetPos { id: id_u64, pos });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::RotateNode as u8 => {
                            let delta_deg = [f32_at(1), f32_at(2), f32_at(3)];
                            self.host_commands.push(HostCommand::RotateNode { id: id_u64, delta_deg });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetRot as u8 => {
                            let rot_deg = [f32_at(1), f32_at(2), f32_at(3)];
                            self.host_commands.push(HostCommand::SetRot { id: id_u64, rot_deg });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetScale as u8 => {
                            let scale = [f32_at(1), f32_at(2), f32_at(3)];
                            self.host_commands.push(HostCommand::SetScale { id: id_u64, scale });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetPosX as u8 => {
                            let p = self.host_positions.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(p[0] as f64);
                        }
                        x if x == HostFn::GetPosY as u8 => {
                            let p = self.host_positions.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(p[1] as f64);
                        }
                        x if x == HostFn::GetPosZ as u8 => {
                            let p = self.host_positions.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(p[2] as f64);
                        }
                        x if x == HostFn::SetTime as u8 => {
                            let hours = f32_at(0);
                            self.host_commands.push(HostCommand::SetTime { hours });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::LogValue as u8 => {
                            let value = if arg0.is_f64() {
                                arg0.as_f64_unchecked()
                            } else if arg0.is_i32() {
                                arg0.as_i32_unchecked() as f64
                            } else {
                                0.0
                            };
                            self.host_commands.push(HostCommand::LogValue { value });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::PlaySound as u8 => {
                            self.host_commands.push(HostCommand::PlaySound { id: id_u64 });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::InputX as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_input_x));
                        }
                        x if x == HostFn::InputY as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_input_y));
                        }
                        x if x == HostFn::IsPressed as u8 => {
                            let bit = id_u64.min(63);
                            let pressed = ((self.host_pressed_mask >> bit) & 1) != 0;
                            *regs.add(base + a) = Value::from_f64(if pressed { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::SetUiValue as u8 => {
                            let val = f64::from(f32_at(1));
                            self.host_commands.push(HostCommand::SetUiValue { id: id_u64, value: val });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetUiProgress as u8 => {
                            let prog = f32_at(1).clamp(0.0, 1.0);
                            self.host_ui_progress.insert(id_u64, prog);
                            self.host_commands.push(HostCommand::SetUiProgress { id: id_u64, progress: prog });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetVelocity as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::SetVelocity {
                                node_id,
                                vx: f32_at(1),
                                vy: f32_at(2),
                                vz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::ApplyImpulse as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::ApplyImpulse {
                                node_id,
                                ix: f32_at(1),
                                iy: f32_at(2),
                                iz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::EmitParticles as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let arg1 = *regs.add(base + b + 1);
                            let raw_count = if arg1.is_i32() {
                                arg1.as_i32_unchecked()
                            } else if arg1.is_f64() {
                                arg1.as_f64_unchecked() as i32
                            } else {
                                1
                            };
                            let count = raw_count.clamp(1, 256) as u32;
                            self.host_commands.push(HostCommand::EmitParticles { node_id, count });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::LoadScene as u8 => {
                            let scene_index = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::LoadScene { scene_index });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetVisible as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let arg1 = *regs.add(base + b + 1);
                            let visible = if arg1.is_i32() {
                                arg1.as_i32_unchecked() != 0
                            } else if arg1.is_f64() {
                                arg1.as_f64_unchecked() != 0.0
                            } else if arg1.is_bool() {
                                arg1.as_bool_unchecked()
                            } else {
                                false
                            };
                            self.host_commands.push(HostCommand::SetVisible { node_id, visible });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::Elapsed as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.elapsed_secs));
                        }
                        x if x == HostFn::Rand as u8 => {
                            let r = self.next_rand_f32();
                            *regs.add(base + a) = Value::from_f64(f64::from(r));
                        }
                        x if x == HostFn::PlayAnim as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let arg1 = *regs.add(base + b + 1);
                            let clip_name = match arg1.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(s)) => s.clone(),
                                _ => String::new(),
                            };
                            let arg2 = *regs.add(base + b + 2);
                            let looping = if arg2.is_bool() {
                                arg2.as_bool_unchecked()
                            } else if arg2.is_i32() {
                                arg2.as_i32_unchecked() != 0
                            } else if arg2.is_f64() {
                                arg2.as_f64_unchecked() != 0.0
                            } else {
                                false
                            };
                            self.host_commands.push(HostCommand::PlayAnim {
                                node_id,
                                clip_name,
                                looping,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::StopAnim as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::StopAnim { node_id });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetAnimSpeed as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let arg1 = *regs.add(base + b + 1);
                            let raw_f64 = if arg1.is_f64() {
                                arg1.as_f64_unchecked()
                            } else if arg1.is_i32() {
                                f64::from(arg1.as_i32_unchecked())
                            } else {
                                1.0
                            };
                            let speed = if raw_f64.is_finite() {
                                raw_f64.clamp(-10.0, 10.0) as f32
                            } else {
                                1.0
                            };
                            self.host_commands.push(HostCommand::SetAnimSpeed { node_id, speed });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::MathTan as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).tan());
                        }
                        x if x == HostFn::MathAtan2 as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).atan2(f64::from(f32_at(1))));
                        }
                        x if x == HostFn::MathAsin as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).clamp(-1.0, 1.0).asin());
                        }
                        x if x == HostFn::MathAcos as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).clamp(-1.0, 1.0).acos());
                        }
                        x if x == HostFn::MathFloor as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).floor());
                        }
                        x if x == HostFn::MathCeil as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).ceil());
                        }
                        x if x == HostFn::MathRound as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).round());
                        }
                        x if x == HostFn::MathMin as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).min(f64::from(f32_at(1))));
                        }
                        x if x == HostFn::MathMax as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).max(f64::from(f32_at(1))));
                        }
                        x if x == HostFn::MathClamp as u8 => {
                            let lo = f64::from(f32_at(1));
                            let hi = f64::from(f32_at(2));
                            let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).clamp(min_v, max_v));
                        }
                        x if x == HostFn::MathLerp as u8 => {
                            let av = f64::from(f32_at(0));
                            let bv = f64::from(f32_at(1));
                            let tv = f64::from(f32_at(2));
                            *regs.add(base + a) = Value::from_f64(av + (bv - av) * tv);
                        }
                        x if x == HostFn::MathPow as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).powf(f64::from(f32_at(1))));
                        }
                        x if x == HostFn::MathDegToRad as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).to_radians());
                        }
                        x if x == HostFn::MathRadToDeg as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(f32_at(0)).to_degrees());
                        }
                        x if x == HostFn::MathSign as u8 => {
                            let v = f64::from(f32_at(0));
                            let s = if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
                            *regs.add(base + a) = Value::from_f64(s);
                        }
                        x if x == HostFn::MoveAndSlide as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::MoveAndSlide {
                                node_id,
                                dx: f32_at(1),
                                dy: f32_at(2),
                                dz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::IsOnFloor as u8 => {
                            let flags = self.host_char_flags.get(&id_u64).copied().unwrap_or(0);
                            *regs.add(base + a) = Value::from_f64(if (flags & 1) != 0 { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::IsOnWall as u8 => {
                            let flags = self.host_char_flags.get(&id_u64).copied().unwrap_or(0);
                            *regs.add(base + a) = Value::from_f64(if (flags & 2) != 0 { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::IsOnCeiling as u8 => {
                            let flags = self.host_char_flags.get(&id_u64).copied().unwrap_or(0);
                            *regs.add(base + a) = Value::from_f64(if (flags & 4) != 0 { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::ApplyForce as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::ApplyForce {
                                node_id,
                                fx: f32_at(1),
                                fy: f32_at(2),
                                fz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::ApplyTorque as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::ApplyTorque {
                                node_id,
                                tx: f32_at(1),
                                ty: f32_at(2),
                                tz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetAngularVelocity as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::SetAngularVelocity {
                                node_id,
                                vx: f32_at(1),
                                vy: f32_at(2),
                                vz: f32_at(3),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetVelX as u8 => {
                            let v = self.host_velocities.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(v[0]));
                        }
                        x if x == HostFn::GetVelY as u8 => {
                            let v = self.host_velocities.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(v[1]));
                        }
                        x if x == HostFn::GetVelZ as u8 => {
                            let v = self.host_velocities.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(v[2]));
                        }
                        x if x == HostFn::RaycastDist as u8 => {
                            let origin = [f32_at(0), f32_at(1), f32_at(2)];
                            let dir = [f32_at(3), f32_at(4), f32_at(5)];
                            let max_dist = f32_at(6);
                            let hit = match host_raycast {
                                Some(cb) => cb(origin, dir, 0.0, max_dist),
                                None => self.cast_aabb_query(origin, dir, 0.0, max_dist),
                            };
                            let dist = hit.map(|(_, d)| f64::from(d)).unwrap_or(-1.0);
                            *regs.add(base + a) = Value::from_f64(dist);
                        }
                        x if x == HostFn::RaycastNode as u8 => {
                            let origin = [f32_at(0), f32_at(1), f32_at(2)];
                            let dir = [f32_at(3), f32_at(4), f32_at(5)];
                            let max_dist = f32_at(6);
                            let hit = match host_raycast {
                                Some(cb) => cb(origin, dir, 0.0, max_dist),
                                None => self.cast_aabb_query(origin, dir, 0.0, max_dist),
                            };
                            let hit_id = hit
                                .map(|(nid, _)| nid.min(i32::MAX as u64) as i32)
                                .unwrap_or(0);
                            *regs.add(base + a) = Value::from_i32(hit_id);
                        }
                        x if x == HostFn::SpherecastDist as u8 => {
                            let origin = [f32_at(0), f32_at(1), f32_at(2)];
                            let dir = [f32_at(3), f32_at(4), f32_at(5)];
                            let radius = f32_at(6);
                            let max_dist = f32_at(7);
                            let hit = match host_raycast {
                                Some(cb) => cb(origin, dir, radius.max(0.001), max_dist),
                                None => self.cast_aabb_query(origin, dir, radius, max_dist),
                            };
                            let dist = hit.map(|(_, d)| f64::from(d)).unwrap_or(-1.0);
                            *regs.add(base + a) = Value::from_f64(dist);
                        }
                        x if x == HostFn::GetRotX as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(r[0]));
                        }
                        x if x == HostFn::GetRotY as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(r[1]));
                        }
                        x if x == HostFn::GetRotZ as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(r[2]));
                        }
                        x if x == HostFn::GetForwardX as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::forward_from_euler_deg(r)[0]);
                        }
                        x if x == HostFn::GetForwardY as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::forward_from_euler_deg(r)[1]);
                        }
                        x if x == HostFn::GetForwardZ as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::forward_from_euler_deg(r)[2]);
                        }
                        x if x == HostFn::GetRightX as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::right_from_euler_deg(r)[0]);
                        }
                        x if x == HostFn::GetRightY as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::right_from_euler_deg(r)[1]);
                        }
                        x if x == HostFn::GetRightZ as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::right_from_euler_deg(r)[2]);
                        }
                        x if x == HostFn::FindNode as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(s)) => s.as_str(),
                                _ => "",
                            };
                            let found = self
                                .host_node_names
                                .get(name)
                                .copied()
                                .unwrap_or(0)
                                .min(i32::MAX as u64) as i32;
                            *regs.add(base + a) = Value::from_i32(found);
                        }
                        x if x == HostFn::GetParent as u8 => {
                            let parent = self
                                .host_node_parents
                                .get(&id_u64)
                                .copied()
                                .unwrap_or(0)
                                .min(i32::MAX as u64) as i32;
                            *regs.add(base + a) = Value::from_i32(parent);
                        }
                        x if x == HostFn::SetActiveCamera as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::SetActiveCamera { node_id });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetJoystickX as u8 => {
                            let j = self.host_joysticks.get(&id_u64).copied().unwrap_or([0.0, 0.0]);
                            *regs.add(base + a) = Value::from_f64(f64::from(j[0]));
                        }
                        x if x == HostFn::GetJoystickY as u8 => {
                            let j = self.host_joysticks.get(&id_u64).copied().unwrap_or([0.0, 0.0]);
                            *regs.add(base + a) = Value::from_f64(f64::from(j[1]));
                        }
                        x if x == HostFn::IsButtonPressed as u8 => {
                            let p = self.host_buttons.get(&id_u64).copied().unwrap_or(false);
                            *regs.add(base + a) = Value::from_f64(if p { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::SetUiText as u8 => {
                            let arg1 = *regs.add(base + b + 1);
                            let text = match arg1.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(s)) => s.clone(),
                                _ => String::new(),
                            };
                            self.host_commands.push(HostCommand::SetUiText { id: id_u64, text });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetUiColor as u8 => {
                            let rgba = [
                                f32_at(1).clamp(0.0, 1.0),
                                f32_at(2).clamp(0.0, 1.0),
                                f32_at(3).clamp(0.0, 1.0),
                                f32_at(4).clamp(0.0, 1.0),
                            ];
                            self.host_commands.push(HostCommand::SetUiColor { id: id_u64, rgba });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetUiPos as u8 => {
                            self.host_commands.push(HostCommand::SetUiPos {
                                id: id_u64,
                                x: f32_at(1),
                                y: f32_at(2),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::LogText as u8 => {
                            let text = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(s)) => s.clone(),
                                _ => String::new(),
                            };
                            self.host_commands.push(HostCommand::LogText { text });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetSelfId as u8 => {
                            *regs.add(base + a) = Value::from_i32(self.host_self_id.min(i32::MAX as u64) as i32);
                        }
                        x if x == HostFn::SetVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let val = f64_at(1);
                            self.host_vars.insert(key.clone(), val);
                            self.host_commands.push(HostCommand::SetVar { key, value: val });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let val = self.host_vars.get(key).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(val);
                        }
                        x if x == HostFn::GetUpX as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::up_from_euler_deg(r)[0]);
                        }
                        x if x == HostFn::GetUpY as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::up_from_euler_deg(r)[1]);
                        }
                        x if x == HostFn::GetUpZ as u8 => {
                            let r = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            *regs.add(base + a) = Value::from_f64(Self::up_from_euler_deg(r)[2]);
                        }
                        x if x == HostFn::GetScaleX as u8 => {
                            let sc = self.host_scales.get(&id_u64).copied().unwrap_or([1.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(sc[0]));
                        }
                        x if x == HostFn::GetScaleY as u8 => {
                            let sc = self.host_scales.get(&id_u64).copied().unwrap_or([1.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(sc[1]));
                        }
                        x if x == HostFn::GetScaleZ as u8 => {
                            let sc = self.host_scales.get(&id_u64).copied().unwrap_or([1.0; 3]);
                            *regs.add(base + a) = Value::from_f64(f64::from(sc[2]));
                        }
                        x if x == HostFn::Dist3D as u8 => {
                            let dx = f64_at(3) - f64_at(0);
                            let dy = f64_at(4) - f64_at(1);
                            let dz = f64_at(5) - f64_at(2);
                            *regs.add(base + a) = Value::from_f64((dx * dx + dy * dy + dz * dz).sqrt());
                        }
                        x if x == HostFn::LookAt as u8 => {
                            let pos = self.host_positions.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            let dx = f64_at(1) - f64::from(pos[0]);
                            let dy = f64_at(2) - f64::from(pos[1]);
                            let dz = f64_at(3) - f64::from(pos[2]);
                            let horiz = (dx * dx + dz * dz).sqrt();
                            let yaw = (-dx).atan2(-dz).to_degrees() as f32;
                            let pitch = dy.atan2(horiz.max(1e-6)).to_degrees().clamp(-89.0, 89.0) as f32;
                            let rot_deg = [pitch, yaw, 0.0];
                            self.host_rotations.insert(id_u64, rot_deg);
                            self.host_commands.push(HostCommand::SetRot { id: id_u64, rot_deg });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::IsButtonClicked as u8 => {
                            let c = self.host_button_clicked.get(&id_u64).copied().unwrap_or(false);
                            *regs.add(base + a) = Value::from_f64(if c { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::SetFov as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let fov_deg = f32_at(1).clamp(20.0, 120.0);
                            self.host_commands.push(HostCommand::SetFov { node_id, fov_deg });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::NavMoveTo as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let x_pos = f32_at(1);
                            let y_pos = f32_at(2);
                            let z_pos = f32_at(3);
                            let speed = f32_at(4);
                            self.host_commands.push(HostCommand::NavMoveTo {
                                node_id,
                                x: x_pos,
                                y: y_pos,
                                z: z_pos,
                                speed: if speed.is_finite() && speed > 0.0 { speed } else { 3.5 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::NavStop as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::NavStop { node_id });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::NavRemaining as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let rem = self.nav_remaining_map.get(&node_id).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(rem));
                        }
                        x if x == HostFn::PhysicsExplosion as u8 => {
                            let x_p = f32_at(0);
                            let y_p = f32_at(1);
                            let z_p = f32_at(2);
                            let rad = f32_at(3);
                            let frc = f32_at(4);
                            let lft = f32_at(5);
                            self.host_commands.push(HostCommand::PhysicsExplosion {
                                x: x_p,
                                y: y_p,
                                z: z_p,
                                radius: if rad.is_finite() && rad > 0.1 { rad } else { 4.0 },
                                force: if frc.is_finite() { frc } else { 10.0 },
                                lift: if lft.is_finite() { lft } else { 2.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::JointSetMotor as u8 => {
                            let node_id = id_u64.min(u32::MAX as u64) as u32;
                            let target_vel = f32_at(1);
                            let max_force = f32_at(2);
                            self.host_commands.push(HostCommand::JointSetMotor {
                                node_id,
                                target_vel: if target_vel.is_finite() { target_vel } else { 0.0 },
                                max_force: if max_force.is_finite() && max_force > 0.0 { max_force } else { 100.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::HotelGenerate as u8 => {
                            let seed = id_u64;
                            let floors = f32_at(1).max(1.0).min(20.0) as u32;
                            let rooms_per_floor = f32_at(2).max(1.0).min(2.0) as u8;
                            self.host_commands.push(HostCommand::HotelGenerate {
                                seed,
                                floors,
                                rooms_per_floor,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::CoopPlaceProp as u8 => {
                            let prop_id = id_u64.min(u32::MAX as u64) as u32;
                            let px = f32_at(1);
                            let py = f32_at(2);
                            let pz = f32_at(3);
                            self.host_commands.push(HostCommand::CoopPlaceProp {
                                prop_id,
                                x: if px.is_finite() { px } else { 0.0 },
                                y: if py.is_finite() { py } else { 0.0 },
                                z: if pz.is_finite() { pz } else { 0.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::CoopSnapPhoto as u8 => {
                            let floor_idx = id_u64.min(u32::MAX as u64) as u32;
                            self.host_commands.push(HostCommand::CoopSnapPhoto {
                                floor_idx,
                                cx: f32_at(1),
                                cy: f32_at(2),
                                cz: f32_at(3),
                                fx: f32_at(4),
                                fy: f32_at(5),
                                fz: f32_at(6),
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::QualitySetPreset as u8 => {
                            self.host_commands.push(HostCommand::QualitySetPreset {
                                preset_id: id_u64.min(3) as u8,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetLightEnabled as u8 => {
                            self.host_commands.push(HostCommand::SetLightEnabled {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                enabled: f32_at(1) != 0.0,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetLightIntensity as u8 => {
                            let intensity = f32_at(1);
                            self.host_commands.push(HostCommand::SetLightIntensity {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                intensity: if intensity.is_finite() { intensity.max(0.0) } else { 0.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetLightColor as u8 => {
                            let r = f32_at(1);
                            let g = f32_at(2);
                            let b = f32_at(3);
                            self.host_commands.push(HostCommand::SetLightColor {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                color: [
                                    if r.is_finite() { r.clamp(0.0, 4.0) } else { 1.0 },
                                    if g.is_finite() { g.clamp(0.0, 4.0) } else { 1.0 },
                                    if b.is_finite() { b.clamp(0.0, 4.0) } else { 1.0 },
                                ],
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetLightRange as u8 => {
                            let range = f32_at(1);
                            self.host_commands.push(HostCommand::SetLightRange {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                range: if range.is_finite() { range.max(0.1) } else { 10.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::RestartScene as u8 => {
                            self.host_commands.push(HostCommand::RestartScene);
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::StopSound as u8 => {
                            self.host_commands.push(HostCommand::StopSound { id: id_u64 });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::PlaySound3d as u8 => {
                            let px = f32_at(1);
                            let py = f32_at(2);
                            let pz = f32_at(3);
                            let vol = f32_at(4);
                            self.host_commands.push(HostCommand::PlaySound3d {
                                id: id_u64,
                                pos: [
                                    if px.is_finite() { px } else { 0.0 },
                                    if py.is_finite() { py } else { 0.0 },
                                    if pz.is_finite() { pz } else { 0.0 },
                                ],
                                volume: if vol.is_finite() { vol.clamp(0.0, 2.0) } else { 1.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GrabProp as u8 => {
                            self.host_commands.push(HostCommand::GrabProp {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                cam_pos: [f32_at(1), f32_at(2), f32_at(3)],
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::UpdateHeldProp as u8 => {
                            self.host_commands.push(HostCommand::UpdateHeldProp {
                                cam_pos: [f32_at(0), f32_at(1), f32_at(2)],
                                cam_fwd: [f32_at(3), f32_at(4), f32_at(5)],
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::ReleaseProp as u8 => {
                            self.host_commands.push(HostCommand::ReleaseProp {
                                cam_fwd: [f32_at(0), f32_at(1), f32_at(2)],
                                throw_prop: f32_at(3) != 0.0,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AiRegister as u8 => {
                            let vr = f32_at(1);
                            let hr = f32_at(2);
                            self.host_commands.push(HostCommand::AiRegister {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                view_range: if vr.is_finite() { vr.max(1.0) } else { 16.0 },
                                hear_range: if hr.is_finite() { hr.max(1.0) } else { 12.0 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AiNotifySound as u8 => {
                            let loud = f32_at(3);
                            self.host_commands.push(HostCommand::AiNotifySound {
                                pos: [f32_at(0), f32_at(1), f32_at(2)],
                                loudness: if loud.is_finite() { loud.clamp(0.0, 2.0) } else { 0.5 },
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AiSetPeek as u8 => {
                            self.host_commands.push(HostCommand::AiSetPeek {
                                node_id: id_u64.min(u32::MAX as u64) as u32,
                                target: [f32_at(1), f32_at(2), f32_at(3)],
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AiGetState as u8 => {
                            let st = self.host_ai_states.get(&id_u64).copied().unwrap_or(0);
                            *regs.add(base + a) = Value::from_i32(i32::from(st));
                        }
                        x if x == HostFn::IsActionDown as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.to_ascii_lowercase(),
                                _ => String::new(),
                            };
                            let down = self.host_actions_down.get(&name).copied().unwrap_or(0.0) > 0.0;
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::IsActionJustPressed as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.to_ascii_lowercase(),
                                _ => String::new(),
                            };
                            let jp = self.host_actions_just_pressed.contains(&name);
                            *regs.add(base + a) = Value::from_f64(if jp { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::ActionStrength as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.to_ascii_lowercase(),
                                _ => String::new(),
                            };
                            let val = self.host_actions_down.get(&name).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(val));
                        }
                        x if x == HostFn::IsKeyDown as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.to_ascii_lowercase(),
                                _ => String::new(),
                            };
                            let down = self.host_keys_down.contains(&key);
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::IsKeyJustPressed as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.to_ascii_lowercase(),
                                _ => String::new(),
                            };
                            let jp = self.host_keys_just_pressed.contains(&key);
                            *regs.add(base + a) = Value::from_f64(if jp { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::NavAddLink as u8 => {
                            let bidir = f32_at(6) != 0.0;
                            self.host_commands.push(HostCommand::NavAddLink {
                                start: [f32_at(0), f32_at(1), f32_at(2)],
                                end: [f32_at(3), f32_at(4), f32_at(5)],
                                bidirectional: bidir,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SaveVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let val = f64_at(1);
                            if !key.is_empty() && val.is_finite() {
                                self.host_save_vars.insert(key.clone(), val);
                                self.host_commands.push(HostCommand::SaveVar { key, value: val });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::LoadVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let default_val = f64_at(1);
                            let out = self.host_save_vars.get(key).copied().unwrap_or(default_val);
                            *regs.add(base + a) = Value::from_f64(out);
                        }
                        x if x == HostFn::HasSaveVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let exists = self.host_save_vars.contains_key(key)
                                || self.host_save_strs.contains_key(key);
                            *regs.add(base + a) = Value::from_f64(if exists { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::DeleteSaveVar as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            if !key.is_empty() {
                                self.host_save_vars.remove(&key);
                                self.host_save_strs.remove(&key);
                                self.host_commands.push(HostCommand::DeleteSaveVar { key });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SaveStr as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let val = match (*regs.add(base + b + 1)).as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            if !key.is_empty() {
                                self.host_save_strs.insert(key.clone(), val.clone());
                                self.host_commands.push(HostCommand::SaveStr { key, value: val });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::LoadStr as u8 => {
                            let key = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let val = if let Some(found) = self.host_save_strs.get(key) {
                                found.clone()
                            } else {
                                match (*regs.add(base + b + 1)).as_handle().and_then(|h| self.heap.get(h)) {
                                    Some(ObjKind::String(st)) => st.clone(),
                                    _ => String::new(),
                                }
                            };
                            let handle = self.heap.alloc_string(&val);
                            *regs.add(base + a) = Value::from_handle(handle);
                        }
                        x if x == HostFn::TweenPos as u8 => {
                            let node_id = id_u64 as u32;
                            let target = [f64_at(1) as f32, f64_at(2) as f32, f64_at(3) as f32];
                            let duration = (f64_at(4) as f32).max(0.0);
                            let ease = (f64_at(5).round() as i32).clamp(0, 4) as u8;
                            self.host_commands.push(HostCommand::TweenPos {
                                node_id,
                                target,
                                duration,
                                ease,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::TweenRot as u8 => {
                            let node_id = id_u64 as u32;
                            let target_deg = [f64_at(1) as f32, f64_at(2) as f32, f64_at(3) as f32];
                            let duration = (f64_at(4) as f32).max(0.0);
                            let ease = (f64_at(5).round() as i32).clamp(0, 4) as u8;
                            self.host_commands.push(HostCommand::TweenRot {
                                node_id,
                                target_deg,
                                duration,
                                ease,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::TweenScale as u8 => {
                            let node_id = id_u64 as u32;
                            let target = [f64_at(1) as f32, f64_at(2) as f32, f64_at(3) as f32];
                            let duration = (f64_at(4) as f32).max(0.0);
                            let ease = (f64_at(5).round() as i32).clamp(0, 4) as u8;
                            self.host_commands.push(HostCommand::TweenScale {
                                node_id,
                                target,
                                duration,
                                ease,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::StopTweens as u8 => {
                            self.host_commands.push(HostCommand::StopTweens {
                                node_id: id_u64 as u32,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AnimCreate as u8 => {
                            let clip_name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            if !clip_name.is_empty() {
                                self.host_commands.push(HostCommand::AnimCreate { clip_name });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AnimAddKeyPos as u8 => {
                            let clip_name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let time = (f64_at(1) as f32).max(0.0);
                            let pos = [f64_at(2) as f32, f64_at(3) as f32, f64_at(4) as f32];
                            if !clip_name.is_empty() {
                                self.host_commands.push(HostCommand::AnimAddKeyPos {
                                    clip_name,
                                    time,
                                    pos,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AnimAddKeyRot as u8 => {
                            let clip_name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let time = (f64_at(1) as f32).max(0.0);
                            let rot_deg = [f64_at(2) as f32, f64_at(3) as f32, f64_at(4) as f32];
                            if !clip_name.is_empty() {
                                self.host_commands.push(HostCommand::AnimAddKeyRot {
                                    clip_name,
                                    time,
                                    rot_deg,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AnimAddKeyScale as u8 => {
                            let clip_name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let time = (f64_at(1) as f32).max(0.0);
                            let scale = [f64_at(2) as f32, f64_at(3) as f32, f64_at(4) as f32];
                            if !clip_name.is_empty() {
                                self.host_commands.push(HostCommand::AnimAddKeyScale {
                                    clip_name,
                                    time,
                                    scale,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::AnimPlayScripted as u8 => {
                            let node_id = id_u64 as u32;
                            let clip_name = match (*regs.add(base + b + 1))
                                .as_handle()
                                .and_then(|h| self.heap.get(h))
                            {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let looping = f64_at(2) != 0.0;
                            if !clip_name.is_empty() {
                                self.host_commands.push(HostCommand::AnimPlayScripted {
                                    node_id,
                                    clip_name,
                                    looping,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SpawnPrimitive as u8 => {
                            let kind = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => "box".to_string(),
                            };
                            let pos = [f64_at(1) as f32, f64_at(2) as f32, f64_at(3) as f32];
                            let scale = [
                                (f64_at(4) as f32).max(0.001),
                                (f64_at(5) as f32).max(0.001),
                                (f64_at(6) as f32).max(0.001),
                            ];
                            let node_id = self.host_next_spawn_id;
                            self.host_next_spawn_id = self.host_next_spawn_id.saturating_add(1);
                            self.host_positions.insert(u64::from(node_id), pos);
                            self.host_rotations.insert(u64::from(node_id), [0.0, 0.0, 0.0]);
                            self.host_scales.insert(u64::from(node_id), scale);
                            self.host_commands.push(HostCommand::SpawnPrimitive {
                                node_id,
                                kind,
                                pos,
                                scale,
                            });
                            *regs.add(base + a) = Value::from_i32(node_id as i32);
                        }
                        x if x == HostFn::CloneNode as u8 => {
                            let src_node_id = id_u64 as u32;
                            let pos = [f64_at(1) as f32, f64_at(2) as f32, f64_at(3) as f32];
                            let new_node_id = self.host_next_spawn_id;
                            self.host_next_spawn_id = self.host_next_spawn_id.saturating_add(1);
                            let rot = self.host_rotations.get(&id_u64).copied().unwrap_or([0.0; 3]);
                            let scale = self.host_scales.get(&id_u64).copied().unwrap_or([1.0; 3]);
                            self.host_positions.insert(u64::from(new_node_id), pos);
                            self.host_rotations.insert(u64::from(new_node_id), rot);
                            self.host_scales.insert(u64::from(new_node_id), scale);
                            self.host_commands.push(HostCommand::CloneNode {
                                new_node_id,
                                src_node_id,
                                pos,
                            });
                            *regs.add(base + a) = Value::from_i32(new_node_id as i32);
                        }
                        x if x == HostFn::DestroyNode as u8 => {
                            let node_id = id_u64 as u32;
                            self.remove_host_node(id_u64);
                            self.host_commands.push(HostCommand::DestroyNode { node_id });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetParent as u8 => {
                            let child_id = id_u64 as u32;
                            let parent_id = f64_at(1).max(0.0) as u32;
                            if parent_id == 0 {
                                self.host_node_parents.remove(&u64::from(child_id));
                            } else {
                                self.host_node_parents.insert(u64::from(child_id), u64::from(parent_id));
                            }
                            self.host_commands.push(HostCommand::SetParent {
                                child_id,
                                parent_id,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetChildCount as u8 => {
                            let parent_u64 = id_u64;
                            let count = self
                                .host_node_parents
                                .values()
                                .filter(|&&p| p == parent_u64)
                                .count() as i32;
                            *regs.add(base + a) = Value::from_i32(count);
                        }
                        x if x == HostFn::GetChild as u8 => {
                            let parent_u64 = id_u64;
                            let idx = f64_at(1) as i32;
                            let mut children: Vec<u64> = self
                                .host_node_parents
                                .iter()
                                .filter_map(|(&c, &p)| if p == parent_u64 { Some(c) } else { None })
                                .collect();
                            children.sort_unstable();
                            let found = if idx >= 0 {
                                children.get(idx as usize).copied().map(|v| v as i32).unwrap_or(-1)
                            } else {
                                -1
                            };
                            *regs.add(base + a) = Value::from_i32(found);
                        }
                        x if x == HostFn::SetMaterialColor as u8 => {
                            let node_id = id_u64 as u32;
                            let rgba = [
                                (f64_at(1) as f32).clamp(0.0, 1.0),
                                (f64_at(2) as f32).clamp(0.0, 1.0),
                                (f64_at(3) as f32).clamp(0.0, 1.0),
                                (f64_at(4) as f32).clamp(0.0, 1.0),
                            ];
                            self.host_commands.push(HostCommand::SetMaterialColor { node_id, rgba });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetMaterialPbr as u8 => {
                            let node_id = id_u64 as u32;
                            let metallic = (f64_at(1) as f32).clamp(0.0, 1.0);
                            let roughness = (f64_at(2) as f32).clamp(0.0, 1.0);
                            self.host_commands.push(HostCommand::SetMaterialPbr {
                                node_id,
                                metallic,
                                roughness,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetEmissive as u8 => {
                            let node_id = id_u64 as u32;
                            let color = [
                                (f64_at(1) as f32).clamp(0.0, 1.0),
                                (f64_at(2) as f32).clamp(0.0, 1.0),
                                (f64_at(3) as f32).clamp(0.0, 1.0),
                            ];
                            let strength = (f64_at(4) as f32).max(0.0);
                            self.host_commands.push(HostCommand::SetEmissive {
                                node_id,
                                color,
                                strength,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetFog as u8 => {
                            let enabled = id_u64 != 0;
                            let density = (f64_at(1) as f32).max(0.0);
                            let color = [
                                (f64_at(2) as f32).clamp(0.0, 1.0),
                                (f64_at(3) as f32).clamp(0.0, 1.0),
                                (f64_at(4) as f32).clamp(0.0, 1.0),
                            ];
                            self.host_commands.push(HostCommand::SetFog {
                                enabled,
                                density,
                                color,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetPostfxParam as u8 => {
                            let slot = id_u64 as u32;
                            let value = f64_at(1) as f32;
                            self.host_commands.push(HostCommand::SetPostfxParam { slot, value });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetSkyExposure as u8 => {
                            let exposure = (f64_at(0) as f32).max(0.0);
                            self.host_commands.push(HostCommand::SetSkyExposure { exposure });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::ToStr as u8 => {
                            let formatted = if arg0.is_i32() {
                                format!("{}", arg0.as_i32_unchecked())
                            } else if arg0.is_f64() {
                                let v = arg0.as_f64_unchecked();
                                if v.fract() == 0.0 && v.abs() < 1e15 {
                                    format!("{}", v as i64)
                                } else {
                                    format!("{v}")
                                }
                            } else if arg0.is_bool() {
                                if arg0.as_bool_unchecked() { "true".to_string() } else { "false".to_string() }
                            } else if let Some(h) = arg0.as_handle() {
                                match self.heap.get(h) {
                                    Some(ObjKind::String(s)) => s.clone(),
                                    _ => String::new(),
                                }
                            } else {
                                String::new()
                            };
                            let handle = self.heap.alloc_string(&formatted);
                            *regs.add(base + a) = Value::from_handle(handle);
                        }
                        x if x == HostFn::StrContains as u8 => {
                            let hay = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let needle = match (*regs.add(base + b + 1))
                                .as_handle()
                                .and_then(|h| self.heap.get(h))
                            {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            *regs.add(base + a) =
                                Value::from_f64(if hay.contains(needle) { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::RandRange as u8 => {
                            let lo = f64_at(0);
                            let hi = f64_at(1);
                            let mut s = self.rng_state;
                            s ^= s << 13;
                            s ^= s >> 7;
                            s ^= s << 17;
                            self.rng_state = s;
                            let unit = ((s >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
                            let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                            *regs.add(base + a) = Value::from_f64(min_v + (max_v - min_v) * unit);
                        }
                        x if x == HostFn::TimerSet as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let duration = (f64_at(1) as f32).max(0.0);
                            if !name.is_empty() {
                                self.host_timers.insert(name.clone(), f64::from(duration));
                                self.host_timers_done.remove(&name);
                                self.host_commands.push(HostCommand::TimerSet { name, duration });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::TimerLeft as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let left = self.host_timers.get(name).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(left);
                        }
                        x if x == HostFn::TimerDone as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let done = self.host_timers_done.contains(name);
                            *regs.add(base + a) = Value::from_f64(if done { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::EmitSignal as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            let value = f64_at(1);
                            if !name.is_empty() {
                                self.host_signals.insert(name.clone(), value);
                                self.host_commands.push(HostCommand::EmitSignal { name, value });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::HasSignal as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let has = self.host_signals.contains_key(name);
                            *regs.add(base + a) = Value::from_f64(if has { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::GetSignal as u8 => {
                            let name = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.as_str(),
                                _ => "",
                            };
                            let val = self.host_signals.get(name).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(val);
                        }
                        x if x == HostFn::CameraShake as u8 => {
                            let intensity = (f64_at(0) as f32).max(0.0);
                            let duration = (f64_at(1) as f32).max(0.0);
                            self.host_commands.push(HostCommand::CameraShake {
                                intensity,
                                duration,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::Vibrate as u8 => {
                            let duration_ms = id_u64.min(10_000) as u32;
                            let amplitude = (f64_at(1) as f32).clamp(0.0, 1.0);
                            self.host_commands.push(HostCommand::Vibrate {
                                duration_ms,
                                amplitude,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetDt as u8 => {
                            *regs.add(base + a) = Value::from_f64(self.host_dt);
                        }
                        x if x == HostFn::GetUiProgress as u8 => {
                            let val = self.host_ui_progress.get(&id_u64).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(val));
                        }
                        x if x == HostFn::GetUiChecked as u8 => {
                            let chk = self.host_ui_checked.get(&id_u64).copied().unwrap_or(false);
                            *regs.add(base + a) = Value::from_f64(if chk { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::SetUiChecked as u8 => {
                            let arg1 = *regs.add(base + b + 1);
                            let checked = if arg1.is_bool() {
                                arg1.as_bool_unchecked()
                            } else if arg1.is_i32() {
                                arg1.as_i32_unchecked() != 0
                            } else if arg1.is_f64() {
                                arg1.as_f64_unchecked() != 0.0
                            } else {
                                false
                            };
                            self.host_ui_checked.insert(id_u64, checked);
                            self.host_commands.push(HostCommand::SetUiChecked { id: id_u64, checked });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::PlayUiAnim as u8 => {
                            let arg1 = *regs.add(base + b + 1);
                            let preset = match arg1.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(s)) => s.clone(),
                                _ => String::new(),
                            };
                            self.host_commands.push(HostCommand::PlayUiAnim { id: id_u64, preset });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::StopUiAnim as u8 => {
                            self.host_commands.push(HostCommand::StopUiAnim { id: id_u64 });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetGiEnabled as u8 => {
                            let en = id_u64 != 0;
                            self.host_gi.enabled = en;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 0, value: if en { 1.0 } else { 0.0 } });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiEnabled as u8 => {
                            *regs.add(base + a) = Value::from_i32(if self.host_gi.enabled { 1 } else { 0 });
                        }
                        x if x == HostFn::SetGiPreset as u8 => {
                            let arg0 = *regs.add(base + b);
                            let preset = match arg0.as_handle().and_then(|h| self.heap.get(h)) {
                                Some(ObjKind::String(st)) => st.clone(),
                                _ => String::new(),
                            };
                            self.host_gi.apply_preset(&preset);
                            self.host_commands.push(HostCommand::SetGiPreset { preset });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetGiIntensity as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 3.0);
                            self.host_gi.intensity = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 1, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiIntensity as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.intensity));
                        }
                        x if x == HostFn::SetGiBounce as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 2.0);
                            self.host_gi.bounce_strength = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 2, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiBounce as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.bounce_strength));
                        }
                        x if x == HostFn::SetGiMultiBounce as u8 => {
                            let en = id_u64 != 0;
                            self.host_gi.multi_bounce = en;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 3, value: if en { 1.0 } else { 0.0 } });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiMultiBounce as u8 => {
                            *regs.add(base + a) = Value::from_i32(if self.host_gi.multi_bounce { 1 } else { 0 });
                        }
                        x if x == HostFn::SetGiSky as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 2.5);
                            self.host_gi.sky_strength = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 4, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiSky as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.sky_strength));
                        }
                        x if x == HostFn::SetGiSunBounce as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 2.5);
                            self.host_gi.sun_bounce = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 5, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiSunBounce as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.sun_bounce));
                        }
                        x if x == HostFn::SetGiGround as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 1.5);
                            self.host_gi.ground_factor = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 6, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiGround as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.ground_factor));
                        }
                        x if x == HostFn::SetGiAlbedo as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 1.0);
                            self.host_gi.bounce_albedo = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 7, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiAlbedo as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.bounce_albedo));
                        }
                        x if x == HostFn::SetGiAmbient as u8 => {
                            let v = (f64_at(0) as f32).clamp(0.0, 1.5);
                            self.host_gi.ambient = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 8, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiAmbient as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.ambient));
                        }
                        x if x == HostFn::SetGiRange as u8 => {
                            let v = (f64_at(0) as f32).clamp(6.0, 64.0);
                            self.host_gi.probe_range = v;
                            self.host_commands.push(HostCommand::SetGiParam { slot: 9, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetGiRange as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gi.probe_range));
                        }
                        x if x == HostFn::Wait as u8 => {
                            self.wait_remaining = f32_at(0).max(0.0);
                            self.yielded = true;
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::MouseX as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_mouse[0]));
                        }
                        x if x == HostFn::MouseY as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_mouse[1]));
                        }
                        x if x == HostFn::MouseDx as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_mouse[2]));
                        }
                        x if x == HostFn::MouseDy as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_mouse[3]));
                        }
                        x if x == HostFn::IsMouseDown as u8 => {
                            let bit = (id_u64 as u8).min(7);
                            let down = (self.host_mouse_buttons & (1 << bit)) != 0;
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::IsMouseJustPressed as u8 => {
                            let bit = (id_u64 as u8).min(7);
                            let down = (self.host_mouse_just & (1 << bit)) != 0;
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::GamepadAxisX as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gamepad_axis[0]));
                        }
                        x if x == HostFn::GamepadAxisY as u8 => {
                            *regs.add(base + a) = Value::from_f64(f64::from(self.host_gamepad_axis[1]));
                        }
                        x if x == HostFn::IsGamepadPressed as u8 => {
                            let name = self.host_string_at(base + b);
                            let down = self.host_gamepad_buttons.contains(&name.to_ascii_lowercase());
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::GamepadConnected as u8 => {
                            *regs.add(base + a) =
                                Value::from_f64(if self.host_gamepad_connected { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::TouchCount as u8 => {
                            *regs.add(base + a) = Value::from_i32(self.host_touches.len() as i32);
                        }
                        x if x == HostFn::TouchX as u8 => {
                            let i = id_u64 as usize;
                            let v = self.host_touches.get(i).map(|p| p[0]).unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(v));
                        }
                        x if x == HostFn::TouchY as u8 => {
                            let i = id_u64 as usize;
                            let v = self.host_touches.get(i).map(|p| p[1]).unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(v));
                        }
                        x if x == HostFn::TouchDown as u8 => {
                            let i = id_u64 as usize;
                            let down = self.host_touches_down.get(i).copied().unwrap_or(false);
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::TouchJustPressed as u8 => {
                            let i = id_u64 as usize;
                            let down = self.host_touches_just.get(i).copied().unwrap_or(false);
                            *regs.add(base + a) = Value::from_f64(if down { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::OverlapSphereCount as u8 => {
                            let hits = self.overlap_sphere_nodes(
                                f32_at(0),
                                f32_at(1),
                                f32_at(2),
                                f32_at(3).max(0.0),
                            );
                            self.host_overlap_nodes = hits;
                            *regs.add(base + a) =
                                Value::from_i32(self.host_overlap_nodes.len() as i32);
                        }
                        x if x == HostFn::OverlapBoxCount as u8 => {
                            let hits = self.overlap_box_nodes(
                                f32_at(0),
                                f32_at(1),
                                f32_at(2),
                                f32_at(3).max(0.0),
                                f32_at(4).max(0.0),
                                f32_at(5).max(0.0),
                            );
                            self.host_overlap_nodes = hits;
                            *regs.add(base + a) =
                                Value::from_i32(self.host_overlap_nodes.len() as i32);
                        }
                        x if x == HostFn::OverlapSphereNode as u8 => {
                            let hits = self.overlap_sphere_nodes(
                                f32_at(0),
                                f32_at(1),
                                f32_at(2),
                                f32_at(3).max(0.0),
                            );
                            self.host_overlap_nodes = hits;
                            let i = f32_at(4).max(0.0) as usize;
                            let id = self.host_overlap_nodes.get(i).copied().unwrap_or(-1);
                            *regs.add(base + a) = Value::from_i32(id);
                        }
                        x if x == HostFn::OverlapBoxNode as u8 => {
                            let hits = self.overlap_box_nodes(
                                f32_at(0),
                                f32_at(1),
                                f32_at(2),
                                f32_at(3).max(0.0),
                                f32_at(4).max(0.0),
                                f32_at(5).max(0.0),
                            );
                            self.host_overlap_nodes = hits;
                            let i = f32_at(6).max(0.0) as usize;
                            let id = self.host_overlap_nodes.get(i).copied().unwrap_or(-1);
                            *regs.add(base + a) = Value::from_i32(id);
                        }
                        x if x == HostFn::ProjectGetNum as u8 => {
                            let key = self.host_string_at(base + b);
                            let v = self.host_project_nums.get(&key).copied().unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::ProjectGetText as u8 => {
                            let key = self.host_string_at(base + b);
                            let v = self
                                .host_project_texts
                                .get(&key)
                                .cloned()
                                .unwrap_or_default();
                            let h = self.heap.alloc_string(&v);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::ProjectSetNum as u8 => {
                            let key = self.host_string_at(base + b);
                            let v = f64_at(1);
                            self.host_project_nums.insert(key.clone(), v);
                            self.host_commands
                                .push(HostCommand::ProjectSetNum { key, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::ProjectSetText as u8 => {
                            let key = self.host_string_at(base + b);
                            let v = self.host_string_at(base + b + 1);
                            self.host_project_texts.insert(key.clone(), v.clone());
                            self.host_commands
                                .push(HostCommand::ProjectSetText { key, value: v });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::SetBusVolume as u8 => {
                            let bus = self.host_string_at(base + b).to_ascii_lowercase();
                            let vol = f32_at(1).clamp(0.0, 4.0);
                            self.host_bus_volumes.insert(bus.clone(), vol);
                            self.host_commands
                                .push(HostCommand::SetBusVolume { bus, volume: vol });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetBusVolume as u8 => {
                            let bus = self.host_string_at(base + b).to_ascii_lowercase();
                            let v = self.host_bus_volumes.get(&bus).copied().unwrap_or(1.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(v));
                        }
                        x if x == HostFn::SetNodeAudioVolume as u8 => {
                            let vol = f32_at(1).clamp(0.0, 4.0);
                            self.host_commands.push(HostCommand::SetNodeAudioVolume {
                                node_id: id_u64 as u32,
                                volume: vol,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetFov as u8 => {
                            let v = self.host_fov.get(&id_u64).copied().unwrap_or(60.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(v));
                        }
                        x if x == HostFn::GetVisible as u8 => {
                            let v = self.host_visible.get(&id_u64).copied().unwrap_or(true);
                            *regs.add(base + a) = Value::from_f64(if v { 1.0 } else { 0.0 });
                        }
                        x if x == HostFn::GetLightIntensity as u8 => {
                            let v = self.host_light_intensity.get(&id_u64).copied().unwrap_or(1.0);
                            *regs.add(base + a) = Value::from_f64(f64::from(v));
                        }
                        x if x == HostFn::Vec3Len as u8 => {
                            let v = *simd.add(base + b);
                            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                            *regs.add(base + a) = Value::from_f64(f64::from(len));
                        }
                        x if x == HostFn::LoadSceneName as u8 => {
                            let name = self.host_string_at(base + b);
                            self.host_commands.push(HostCommand::LoadSceneName { name });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::InstanceScene as u8 => {
                            let name = self.host_string_at(base + b);
                            let pos = [f32_at(1), f32_at(2), f32_at(3)];
                            let id = self.host_next_spawn_id;
                            self.host_next_spawn_id = self.host_next_spawn_id.saturating_add(1);
                            self.host_commands
                                .push(HostCommand::InstanceScene { name, pos });
                            *regs.add(base + a) = Value::from_i32(id as i32);
                        }
                        x if x == HostFn::RandInt as u8 => {
                            let lo = f64_at(0) as i32;
                            let hi = f64_at(1) as i32;
                            let (a0, b0) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                            self.rng_state = self.rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
                            let span = (b0 as i64 - a0 as i64 + 1).max(1) as u64;
                            let v = a0 + ((self.rng_state >> 33) as u64 % span) as i32;
                            *regs.add(base + a) = Value::from_i32(v);
                        }
                        x if x == HostFn::MapLen as u8 => {
                            let h = arg0.as_handle();
                            let n = h
                                .and_then(|hh| match self.heap.get(hh) {
                                    Some(ObjKind::Map(e)) => Some(e.len() as i32),
                                    _ => None,
                                })
                                .unwrap_or(0);
                            *regs.add(base + a) = Value::from_i32(n);
                        }
                        x if x == HostFn::GetPropNum as u8 => {
                            let key = self.host_string_at(base + b + 1);
                            let v = self.read_node_prop_num(id_u64, &key);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::SetPropNum as u8 => {
                            let key = self.host_string_at(base + b + 1);
                            let v = f64_at(2);
                            self.write_node_prop_num(id_u64, &key, v);
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::GetPropText as u8 => {
                            let key = self.host_string_at(base + b + 1);
                            let v = self
                                .host_props_text
                                .get(&(id_u64, key))
                                .cloned()
                                .unwrap_or_default();
                            let h = self.heap.alloc_string(&v);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::SetPropText as u8 => {
                            let key = self.host_string_at(base + b + 1);
                            let v = self.host_string_at(base + b + 2);
                            self.host_props_text.insert((id_u64, key.clone()), v.clone());
                            self.host_commands.push(HostCommand::SetNodePropText {
                                node_id: id_u64 as u32,
                                key,
                                value: v,
                            });
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::CreateNode as u8 => {
                            let kind = self.host_string_at(base + b);
                            let name = self.host_string_at(base + b + 1);
                            let id = self.host_next_spawn_id;
                            self.host_next_spawn_id = self.host_next_spawn_id.saturating_add(1);
                            if !name.is_empty() {
                                self.host_node_names.insert(name, u64::from(id));
                            }
                            self.host_commands.push(HostCommand::SpawnPrimitive {
                                node_id: id,
                                kind,
                                pos: [0.0; 3],
                                scale: [1.0; 3],
                            });
                            *regs.add(base + a) = Value::from_i32(id as i32);
                        }
                        x if x == HostFn::UserDataPath as u8 => {
                            let h = self.heap.alloc_string(&self.host_user_data_path);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::GetMaterialMetallic as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "material.metallic".into()))
                                .copied()
                                .unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::GetMaterialRoughness as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "material.roughness".into()))
                                .copied()
                                .unwrap_or(0.5);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::GetLightRange as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "light.range".into()))
                                .copied()
                                .unwrap_or(8.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::GetLightEnabled as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "light.enabled".into()))
                                .copied()
                                .unwrap_or(1.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::GetAudioVolume as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "audio.volume".into()))
                                .copied()
                                .unwrap_or(1.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::GetAnimPlaying as u8 => {
                            let v = self
                                .host_props_num
                                .get(&(id_u64, "anim.playing".into()))
                                .copied()
                                .unwrap_or(0.0);
                            *regs.add(base + a) = Value::from_f64(v);
                        }
                        x if x == HostFn::ConnectSignal as u8 => {
                            let sig = self.host_string_at(base + b);
                            let handler = self.host_string_at(base + b + 1);
                            self.host_signal_handlers.insert(sig, handler);
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::FileWrite as u8 => {
                            let rel = self.host_string_at(base + b);
                            let content = self.host_string_at(base + b + 1);
                            let ok = if let Some(path) = self.resolve_sandboxed_user_path(&rel, false) {
                                if let Some(parent) = path.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                std::fs::write(&path, content.as_bytes()).is_ok()
                            } else {
                                false
                            };
                            *regs.add(base + a) = Value::from_i32(if ok { 1 } else { 0 });
                        }
                        x if x == HostFn::FileAppend as u8 => {
                            let rel = self.host_string_at(base + b);
                            let content = self.host_string_at(base + b + 1);
                            let ok = if let Some(path) = self.resolve_sandboxed_user_path(&rel, false) {
                                if let Some(parent) = path.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                use std::io::Write;
                                std::fs::OpenOptions::new()
                                    .create(true)
                                    .append(true)
                                    .open(&path)
                                    .and_then(|mut f| f.write_all(content.as_bytes()))
                                    .is_ok()
                            } else {
                                false
                            };
                            *regs.add(base + a) = Value::from_i32(if ok { 1 } else { 0 });
                        }
                        x if x == HostFn::FileRead as u8 => {
                            let rel = self.host_string_at(base + b);
                            let text = self
                                .resolve_sandboxed_user_path(&rel, false)
                                .and_then(|p| std::fs::read_to_string(p).ok())
                                .unwrap_or_default();
                            let h = self.heap.alloc_string(&text);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::FileExists as u8 => {
                            let rel = self.host_string_at(base + b);
                            let exists = self
                                .resolve_sandboxed_user_path(&rel, false)
                                .map(|p| p.exists())
                                .unwrap_or(false);
                            *regs.add(base + a) = Value::from_i32(if exists { 1 } else { 0 });
                        }
                        x if x == HostFn::FileDelete as u8 => {
                            let rel = self.host_string_at(base + b);
                            let ok = if let Some(path) = self.resolve_sandboxed_user_path(&rel, false) {
                                if path.is_dir() {
                                    std::fs::remove_dir(&path).is_ok()
                                } else {
                                    std::fs::remove_file(&path).is_ok()
                                }
                            } else {
                                false
                            };
                            *regs.add(base + a) = Value::from_i32(if ok { 1 } else { 0 });
                        }
                        x if x == HostFn::DirCreate as u8 => {
                            let rel = self.host_string_at(base + b);
                            let ok = self
                                .resolve_sandboxed_user_path(&rel, false)
                                .map(|p| std::fs::create_dir_all(p).is_ok())
                                .unwrap_or(false);
                            *regs.add(base + a) = Value::from_i32(if ok { 1 } else { 0 });
                        }
                        x if x == HostFn::DirList as u8 => {
                            let rel = self.host_string_at(base + b);
                            let listing = if let Some(path) = self.resolve_sandboxed_user_path(&rel, true) {
                                match std::fs::read_dir(&path) {
                                    Ok(rd) => {
                                        let mut names: Vec<String> = rd
                                            .filter_map(|e| e.ok())
                                            .map(|e| e.file_name().to_string_lossy().into_owned())
                                            .collect();
                                        names.sort();
                                        names.join("\n")
                                    }
                                    Err(_) => String::new(),
                                }
                            } else {
                                String::new()
                            };
                            let h = self.heap.alloc_string(&listing);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::NodeExists as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let exists = nid != 0
                                && (self.host_positions.contains_key(&nid)
                                    || self.host_node_parents.contains_key(&nid)
                                    || self.host_node_names.values().any(|&v| v == nid));
                            *regs.add(base + a) = Value::from_i32(if exists { 1 } else { 0 });
                        }
                        x if x == HostFn::GetNodeName as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let name = self
                                .host_node_names
                                .iter()
                                .find_map(|(k, &v)| if v == nid { Some(k.as_str()) } else { None })
                                .unwrap_or("");
                            let h = self.heap.alloc_string(name);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        x if x == HostFn::FindChild as u8 => {
                            let parent_u64 = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let target_name = self.host_string_at(base + b + 1);
                            let mut found: i32 = -1;
                            if !target_name.is_empty() {
                                for (name, &cid) in &self.host_node_names {
                                    if self.host_node_parents.get(&cid).copied() == Some(parent_u64)
                                        && name == &target_name
                                    {
                                        found = cid as i32;
                                        break;
                                    }
                                }
                                if found < 0 {
                                    let lower = target_name.to_ascii_lowercase();
                                    for (name, &cid) in &self.host_node_names {
                                        if self.host_node_parents.get(&cid).copied() == Some(parent_u64)
                                            && name.to_ascii_lowercase() == lower
                                        {
                                            found = cid as i32;
                                            break;
                                        }
                                    }
                                }
                            }
                            *regs.add(base + a) = Value::from_i32(found);
                        }
                        x if x == HostFn::AddTag as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let tag = self.host_string_at(base + b + 1);
                            if !tag.is_empty() {
                                self.add_host_node_tag(nid, tag.clone());
                                self.host_commands.push(HostCommand::AddNodeTag {
                                    node_id: nid as u32,
                                    tag,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::RemoveTag as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let tag = self.host_string_at(base + b + 1);
                            if !tag.is_empty() {
                                self.remove_host_node_tag(nid, &tag);
                                self.host_commands.push(HostCommand::RemoveNodeTag {
                                    node_id: nid as u32,
                                    tag,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::HasTag as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let tag = self.host_string_at(base + b + 1);
                            let has = self
                                .host_node_tags
                                .get(&nid)
                                .map(|tags| tags.iter().any(|t| t == &tag))
                                .unwrap_or(false);
                            *regs.add(base + a) = Value::from_i32(if has { 1 } else { 0 });
                        }
                        x if x == HostFn::GetTagCount as u8 => {
                            let tag = self.host_string_at(base + b);
                            let count = self
                                .host_node_tags
                                .values()
                                .filter(|tags| tags.iter().any(|t| t == &tag))
                                .count() as i32;
                            *regs.add(base + a) = Value::from_i32(count);
                        }
                        x if x == HostFn::GetNodeByTag as u8 => {
                            let tag = self.host_string_at(base + b);
                            let idx = f64_at(1) as i32;
                            let mut ids: Vec<u64> = self
                                .host_node_tags
                                .iter()
                                .filter_map(|(&nid, tags)| {
                                    if tags.iter().any(|t| t == &tag) {
                                        Some(nid)
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            ids.sort_unstable();
                            let found = if idx >= 0 {
                                ids.get(idx as usize).copied().map(|v| v as i32).unwrap_or(-1)
                            } else {
                                -1
                            };
                            *regs.add(base + a) = Value::from_i32(found);
                        }
                        x if x == HostFn::HasProp as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let key = self.host_string_at(base + b + 1);
                            let exists = self.host_props_num.contains_key(&(nid, key.clone()))
                                || self.host_props_text.contains_key(&(nid, key));
                            *regs.add(base + a) = Value::from_i32(if exists { 1 } else { 0 });
                        }
                        x if x == HostFn::CallNode as u8 => {
                            let nid = if id_u64 == 0 && self.host_self_id != 0 {
                                self.host_self_id
                            } else {
                                id_u64
                            };
                            let method = self.host_string_at(base + b + 1);
                            if !method.is_empty() {
                                self.host_commands.push(crate::HostCommand::CallNodeMethod {
                                    node_id: nid as u32,
                                    method,
                                });
                            }
                            *regs.add(base + a) = Value::NIL;
                        }
                        x if x == HostFn::MapKeys as u8 => {
                            let keys: Vec<Value> = arg0
                                .as_handle()
                                .and_then(|hh| match self.heap.get(hh) {
                                    Some(ObjKind::Map(e)) => {
                                        Some(e.iter().map(|(k, _)| *k).collect())
                                    }
                                    _ => None,
                                })
                                .unwrap_or_default();
                            let h = self.heap.alloc_list(keys);
                            *regs.add(base + a) = Value::from_handle(h);
                        }
                        _ => return Err(VmError::InvalidOpcode(OP_HOST_CALL)),
                    }
                    if self.yielded {
                        self.resume_fn_id = fn_id;
                        self.resume_pc = pc;
                        self.resume_base = base;
                        self.resume_sp = sp;
                        self.active_reg_top = (base + (*funcs.add(fn_id)).max_regs as usize)
                            .max(self.active_reg_top);
                        return Err(VmError::Yielded);
                    }
                },
                OP_LOAD_GLOBAL => {
                    let idx = decode_bx(ins);
                    let val = self.globals.get(idx).copied().unwrap_or(Value::NIL);
                    unsafe {
                        *regs.add(base + a) = val;
                        if let Some(simd_v) = self.globals_simd.get(idx) {
                            *simd.add(base + a) = *simd_v;
                        }
                    }
                }
                OP_STORE_GLOBAL => {
                    let idx = decode_bx(ins);
                    if idx < self.globals.len() {
                        unsafe {
                            self.globals[idx] = *regs.add(base + a);
                            self.globals_simd[idx] = *simd.add(base + a);
                        }
                    }
                }
                OP_NEW_MAP => {
                    let h = self.heap.alloc_map(Vec::new());
                    unsafe {
                        *regs.add(base + a) = Value::from_handle(h);
                    }
                }
                OP_MAP_GET => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let key = unsafe { *regs.add(base + c) };
                    let val = self.map_get(h, key).unwrap_or(Value::NIL);
                    unsafe {
                        *regs.add(base + a) = val;
                    }
                }
                OP_MAP_SET => {
                    let h = unsafe { *regs.add(base + a) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let key = unsafe { *regs.add(base + b) };
                    let val = unsafe { *regs.add(base + c) };
                    self.heap.write_barrier(h, key);
                    self.heap.write_barrier(h, val);
                    self.map_set(h, key, val)?;
                }
                OP_MAP_HAS => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let key = unsafe { *regs.add(base + c) };
                    let found = self.map_get(h, key).is_some();
                    unsafe {
                        *regs.add(base + a) = Value::from_bool(found);
                    }
                }
                OP_NEW_STRUCT => {
                    let proto = c as u16;
                    let field_count = self
                        .module
                        .structs
                        .get(proto as usize)
                        .map(|s| s.fields.len())
                        .unwrap_or(0);
                    let mut fields = Vec::with_capacity(field_count);
                    for i in 0..field_count {
                        fields.push(unsafe { *regs.add(base + b + i) });
                    }
                    let h = self.heap.alloc_struct(proto, fields);
                    unsafe {
                        *regs.add(base + a) = Value::from_handle(h);
                    }
                }
                OP_STRUCT_GET => {
                    let h = unsafe { *regs.add(base + b) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let Some(ObjKind::Struct { fields, .. }) = self.heap.get(h) else {
                        return Err(VmError::IndexOutOfBounds);
                    };
                    let val = *fields.get(c).ok_or(VmError::IndexOutOfBounds)?;
                    unsafe {
                        *regs.add(base + a) = val;
                    }
                }
                OP_STRUCT_SET => {
                    let h = unsafe { *regs.add(base + a) }
                        .as_handle()
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let val = unsafe { *regs.add(base + c) };
                    self.heap.write_barrier(h, val);
                    let fields = self
                        .heap
                        .get_struct_mut(h)
                        .ok_or(VmError::IndexOutOfBounds)?;
                    if b >= fields.len() {
                        return Err(VmError::IndexOutOfBounds);
                    }
                    fields[b] = val;
                }
                OP_VEC2_NEW => unsafe {
                    let x = (*regs.add(base + b)).as_f64_unchecked() as f32;
                    let y = (*regs.add(base + b + 1)).as_f64_unchecked() as f32;
                    *simd.add(base + a) = [x, y, 0.0, 0.0];
                    *regs.add(base + a) = Value::from_f64(f64::from(x));
                },
                OP_COLOR_NEW => unsafe {
                    let r = (*regs.add(base + b)).as_f64_unchecked() as f32;
                    let g = (*regs.add(base + b + 1)).as_f64_unchecked() as f32;
                    let bl = (*regs.add(base + b + 2)).as_f64_unchecked() as f32;
                    let al = (*regs.add(base + b + 3)).as_f64_unchecked() as f32;
                    *simd.add(base + a) = [r, g, bl, al];
                    *regs.add(base + a) = Value::from_f64(f64::from(r));
                },
                OP_SIMD_FIELD => unsafe {
                    let v = *simd.add(base + b);
                    let comp = v.get(c).copied().unwrap_or(0.0);
                    *regs.add(base + a) = Value::from_f64(f64::from(comp));
                },
                other => return Err(VmError::InvalidOpcode(other)),
            }
        }
    }

    fn values_equal_keys(&self, a: Value, b: Value) -> bool {
        if a == b {
            return true;
        }
        match (a.as_handle(), b.as_handle()) {
            (Some(ha), Some(hb)) => match (self.heap.get(ha), self.heap.get(hb)) {
                (Some(ObjKind::String(sa)), Some(ObjKind::String(sb))) => sa == sb,
                _ => false,
            },
            _ => {
                let af = if a.is_f64() {
                    Some(a.as_f64_unchecked())
                } else if a.is_i32() {
                    Some(f64::from(a.as_i32_unchecked()))
                } else {
                    None
                };
                let bf = if b.is_f64() {
                    Some(b.as_f64_unchecked())
                } else if b.is_i32() {
                    Some(f64::from(b.as_i32_unchecked()))
                } else {
                    None
                };
                matches!((af, bf), (Some(x), Some(y)) if (x - y).abs() < 1e-12)
            }
        }
    }

    fn map_get(&self, h: crate::value::ObjHandle, key: Value) -> Option<Value> {
        let Some(ObjKind::Map(entries)) = self.heap.get(h) else {
            return None;
        };
        entries
            .iter()
            .find(|(k, _)| self.values_equal_keys(*k, key))
            .map(|(_, v)| *v)
    }

    fn map_set(
        &mut self,
        h: crate::value::ObjHandle,
        key: Value,
        val: Value,
    ) -> Result<(), VmError> {
        let existing = {
            let Some(ObjKind::Map(entries)) = self.heap.get(h) else {
                return Err(VmError::IndexOutOfBounds);
            };
            entries
                .iter()
                .position(|(k, _)| self.values_equal_keys(*k, key))
        };
        let entries = self.heap.get_map_mut(h).ok_or(VmError::IndexOutOfBounds)?;
        if let Some(i) = existing {
            entries[i].1 = val;
        } else {
            entries.push((key, val));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Vm;
    use crate::bytecode::{Op, decode_op};
    use crate::compiler::{compile_source, compile_source_named};
    use crate::fmt::format_source;
    use crate::span::LineIndex;
    use crate::value::Value;

    #[test]
    fn bb_compiles_and_executes_fib_and_vec3() {
        let src = r#"
fn fib(n: i32) -> i32 {
    if n <= 1 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

fn vec_test() -> f64 {
    let a = Vec3(1.0, 2.0, 3.0)
    let b = Vec3(4.0, 5.0, 6.0)
    let c = (a + b) * 2.0
    return vec3_dot(c, Vec3(1.0, 0.0, 0.0))
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        let res = vm.call("fib", &[Value::from_i32(15)]).unwrap();
        assert_eq!(res.as_i32_unchecked(), 610);

        let vres = vm.call("vec_test", &[]).unwrap();
        assert!((vres.as_f64_unchecked() - 10.0).abs() < 1e-6);
    }

    #[test]
    fn bb_fused_for_and_while_loops() {
        let src = r#"
fn sum_for(n: i32) -> i32 {
    var s = 0
    for i in 0..n {
        s = s + i
    }
    return s
}

fn sum_while(n: i32) -> i32 {
    var s = 0
    var i = 0
    while i < n {
        s = s + i
        i = i + 1
    }
    return s
}

fn countdown(n: i32) -> i32 {
    var s = 0
    var i = n
    while i > 0 {
        s = s + i
        i = i - 1
    }
    return s
}

fn nested_for(a: i32, b: i32) -> i32 {
    var total = 0
    for i in 0..a {
        for j in 0..b {
            total = total + 1
        }
    }
    return total
}
"#;
        let module = compile_source(src).unwrap();
        let for_ops: Vec<u8> = module.functions[0].code.iter().map(|&ins| decode_op(ins)).collect();
        assert!(for_ops.contains(&(Op::ForPrepI as u8)));
        assert!(for_ops.contains(&(Op::ForStepI as u8)));
        assert!(!for_ops.contains(&(Op::LtII as u8)));

        let while_ops: Vec<u8> = module.functions[1].code.iter().map(|&ins| decode_op(ins)).collect();
        assert!(while_ops.contains(&(Op::AddImmI as u8)));
        assert!(while_ops.contains(&(Op::LtJmpI as u8)));

        let mut vm = Vm::new(module);
        assert_eq!(vm.call("sum_for", &[Value::from_i32(0)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("sum_for", &[Value::from_i32(-5)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("sum_for", &[Value::from_i32(100)]).unwrap().as_i32_unchecked(), 4950);

        assert_eq!(vm.call("sum_while", &[Value::from_i32(0)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("sum_while", &[Value::from_i32(-3)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("sum_while", &[Value::from_i32(100)]).unwrap().as_i32_unchecked(), 4950);

        assert_eq!(vm.call("countdown", &[Value::from_i32(0)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("countdown", &[Value::from_i32(10)]).unwrap().as_i32_unchecked(), 55);

        assert_eq!(
            vm.call("nested_for", &[Value::from_i32(7), Value::from_i32(9)])
                .unwrap()
                .as_i32_unchecked(),
            63
        );
    }

    #[test]
    fn bb_type_error_reports_line_col_and_ariadne() {
        let bad = "fn main() -> i32 {\n    let x: i32 = 3.14\n    return x\n}\n";
        let diags = compile_source(bad).unwrap_err();
        assert!(!diags.is_empty());
        let li = LineIndex::new(bad);
        let (line, col) = li.line_col(diags[0].span.start);
        assert_eq!(line, 2);
        assert!(col >= 1);
        let rendered = diags[0].render_ariadne("test.bb", bad);
        assert!(rendered.contains("type mismatch"));
    }

    #[test]
    fn bb_hot_reload_and_formatter() {
        let v1 = "act tick(): int {\n    give 1\n}\n";
        let formatted = format_source(v1).unwrap();
        assert!(formatted.contains("act tick(): int {"));
        assert!(formatted.contains("give 1"));
        assert!(formatted.contains("}"));
        assert_eq!(format_source(&formatted).unwrap(), formatted);

        let m1 = compile_source(v1).unwrap();
        let mut vm = Vm::new(m1);
        assert_eq!(vm.call("tick", &[]).unwrap().as_i32_unchecked(), 1);

        let v2 = "act tick()\n    give 42\nend\n";
        let m2 = compile_source(v2).unwrap();
        vm.hot_reload(m2);
        assert_eq!(vm.module_version(), 2);
        assert_eq!(vm.call("tick", &[]).unwrap().as_i32_unchecked(), 42);
    }

    #[test]
    fn bb_bite_and_lock_bindings() {
        let src = r#"
# BludosBitten variables: bite is mutable, lock is constant
act calc(start: int)
    lock step = 4
    bite acc = start
    acc += step
    acc += 6
    give acc
end
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        assert_eq!(vm.call("calc", &[Value::from_i32(10)]).unwrap().as_i32_unchecked(), 20);

        let bad = r#"
act locked_err()
    lock max_hp = 100
    max_hp = 200
    give max_hp
end
"#;
        let diags = compile_source(bad).unwrap_err();
        assert!(!diags.is_empty());
        assert!(diags[0].message.contains("cannot change locked constant"));
        assert!(diags[0].help.as_deref().unwrap_or("").contains("use `bite` instead of `lock`"));
    }

    #[test]
    fn bb_logical_keywords_and_symbolic_aliases() {
        let src = r#"
fn logic_words(a: bool, b: bool) -> bool {
    bite both = a and b
    bite either = a or b
    return (either and not both) or (a and b)
}

fn logic_symbols(a: bool, b: bool) -> bool {
    return (a || b) && !(!a && !b)
}

fn short_circuit_safe() -> bool {
    bite a = false and (1 / 0 == 0)
    bite b = true or (1 / 0 == 0)
    return not a and b
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        for (a, b, expected) in [
            (false, false, false),
            (false, true, true),
            (true, false, true),
            (true, true, true),
        ] {
            let w = vm
                .call("logic_words", &[Value::from_bool(a), Value::from_bool(b)])
                .unwrap();
            assert!(w.is_bool());
            assert_eq!(w.as_bool_unchecked(), expected);

            let s = vm
                .call("logic_symbols", &[Value::from_bool(a), Value::from_bool(b)])
                .unwrap();
            assert!(s.is_bool());
            assert_eq!(s.as_bool_unchecked(), expected);
        }
        let sc = vm.call("short_circuit_safe", &[]).unwrap();
        assert!(sc.is_bool());
        assert!(sc.as_bool_unchecked());
    }

    #[test]
    fn bb_repeat_times_lowers_to_for_bytecode() {
        let src = r#"
fn repeat_add(n: i32) -> i32 {
    bite mut total = 0
    repeat n times {
        total = total + 3
    }
    return total
}

fn repeat_nested(a: i32, b: i32) -> i32 {
    bite mut hits = 0
    repeat a + 1 times {
        repeat b times {
            hits = hits + 1
        }
    }
    return hits
}
"#;
        let module = compile_source(src).unwrap();
        let ops: Vec<u8> = module.functions[0].code.iter().map(|&ins| decode_op(ins)).collect();
        assert!(ops.contains(&(Op::ForPrepI as u8)));
        assert!(ops.contains(&(Op::ForStepI as u8)));
        assert!(!ops.contains(&(Op::LtII as u8)));

        let mut vm = Vm::new(module);
        assert_eq!(vm.call("repeat_add", &[Value::from_i32(0)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("repeat_add", &[Value::from_i32(-4)]).unwrap().as_i32_unchecked(), 0);
        assert_eq!(vm.call("repeat_add", &[Value::from_i32(7)]).unwrap().as_i32_unchecked(), 21);
        assert_eq!(
            vm.call("repeat_nested", &[Value::from_i32(4), Value::from_i32(6)])
                .unwrap()
                .as_i32_unchecked(),
            30
        );

        let bad = r#"
fn bad_repeat() -> i32 {
    repeat true times {
        return 1
    }
    return 0
}
"#;
        let diags = compile_source(bad).unwrap_err();
        assert!(diags[0].message.contains("repeat count must be `i32`"));
    }

    #[test]
    fn bb_canonical_formatter_emits_v1_syntax() {
        let raw = r#"
fn on_play(a: bool, b: bool, n: i32) -> i32 {
    let base = 10
    var total = 0
    if (a && !b) || b {
        repeat n times {
            total = total + base
        }
    }
    return total
}
"#;
        let formatted = format_source(raw).unwrap();
        assert!(formatted.contains("on play(a: bool, b: bool, n: int): int {
"));
        assert!(formatted.contains("    lock base = 10
"));
        assert!(formatted.contains("    bite total = 0
"));
        assert!(formatted.contains("((a and not b) or b)"));
        assert!(formatted.contains("        repeat n times {
"));
        assert!(formatted.contains("    give total
"));
        assert!(formatted.contains("}
"));
        assert!(!formatted.contains("fn "));
        assert!(!formatted.contains("let "));
        assert!(!formatted.contains("var "));
        assert_eq!(format_source(&formatted).unwrap(), formatted);
    }

    #[test]
    fn bb_v1_clean_syntax_on_act_elif_compound_and_inferred_return() {
        let src = r#"
# Clean BludosBitten v1.0 script (clear braces, no mut, no mandatory types)
act grade(score: int) {
    if score >= 90 {
        give 3
    } elif score >= 60 {
        give 2
    } else {
        give 1
    }
}

on update(dt) {
    bite speed = 30.0
    bite spin = 0.0
    lock boost = 2.0
    if boost is 2.0 and speed isnt 0.0 {
        repeat 2 times {
            spin += speed * dt
        }
        spin *= boost
    }
    give spin
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        assert_eq!(vm.call("grade", &[Value::from_i32(95)]).unwrap().as_i32_unchecked(), 3);
        assert_eq!(vm.call("grade", &[Value::from_i32(72)]).unwrap().as_i32_unchecked(), 2);
        assert_eq!(vm.call("grade", &[Value::from_i32(10)]).unwrap().as_i32_unchecked(), 1);
        let spin = vm.call("on_update", &[Value::from_f64(0.5)]).unwrap().as_f64_unchecked();
        assert!((spin - 60.0).abs() < 1e-6);
    }

    #[test]
    fn bb_on_once_on_repeat_and_engine_host_calls() {
        let src = r#"
on once {
    set_pos(1, 0.0, 2.0, 0.0)
    set_time(14.5)
    play_sound(3)
}

on repeat(dt) {
    bite y = get_pos_y(1)
    bite bob = sin(y) * dt
    move(1, 0.0, bob, 0.0)
    rotate(1, 0.0, 45.0 * dt, 0.0)
    log(y)
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        assert!(vm.has_function("on_once"));
        assert!(vm.has_function("on_repeat"));
        assert_eq!(vm.function_arity("on_once"), Some(0));
        assert_eq!(vm.function_arity("on_repeat"), Some(1));

        vm.call("on_once", &[]).unwrap();
        let cmds_once = vm.drain_host_commands();
        assert_eq!(cmds_once.len(), 3);
        assert_eq!(cmds_once[0], super::HostCommand::SetPos { id: 1, pos: [0.0, 2.0, 0.0] });
        assert_eq!(cmds_once[1], super::HostCommand::SetTime { hours: 14.5 });
        assert_eq!(cmds_once[2], super::HostCommand::PlaySound { id: 3 });

        vm.call("on_repeat", &[Value::from_f64(0.5)]).unwrap();
        let cmds_rep = vm.drain_host_commands();
        assert_eq!(cmds_rep.len(), 3);
        assert!(matches!(cmds_rep[0], super::HostCommand::MoveNode { id: 1, .. }));
        assert!(matches!(cmds_rep[1], super::HostCommand::RotateNode { id: 1, .. }));
        assert_eq!(cmds_rep[2], super::HostCommand::LogValue { value: 2.0 });
    }

    #[test]
    fn bb_physics_host_calls_emit_velocity_and_impulse_commands() {
        let src = r#"
on once {
    set_velocity(4, 12.5, -3.0, 0.25)
    apply_impulse(4, 0.0, -400.0, 1.5)
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.call("on_once", &[]).unwrap();
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 2);
        assert_eq!(
            cmds[0],
            super::HostCommand::SetVelocity {
                node_id: 4,
                vx: 12.5,
                vy: -3.0,
                vz: 0.25,
            }
        );
        assert_eq!(
            cmds[1],
            super::HostCommand::ApplyImpulse {
                node_id: 4,
                ix: 0.0,
                iy: -400.0,
                iz: 1.5,
            }
        );
    }

    #[test]
    fn bb_emit_particles_host_call_compiles_and_clamps() {
        let src = r#"
on once {
    emit_particles(7, 24)
    emit_particles(7, 0)
    emit_particles(7, 999)
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.call("on_once", &[]).unwrap();
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 3);
        assert_eq!(
            cmds[0],
            super::HostCommand::EmitParticles {
                node_id: 7,
                count: 24,
            }
        );
        assert_eq!(
            cmds[1],
            super::HostCommand::EmitParticles {
                node_id: 7,
                count: 1,
            }
        );
        assert_eq!(
            cmds[2],
            super::HostCommand::EmitParticles {
                node_id: 7,
                count: 256,
            }
        );
    }

    #[test]
    fn bb_scene_visibility_elapsed_and_rand_host_calls() {
        let src = r#"
on once {
    set_visible(5, 0)
    set_visible(5, 1)
    load_scene(2)
}

act sample_elapsed() {
    give elapsed()
}

act sample_rand() {
    give rand()
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.set_elapsed_secs(3.25);

        vm.call("on_once", &[]).unwrap();
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 3);
        assert_eq!(
            cmds[0],
            super::HostCommand::SetVisible {
                node_id: 5,
                visible: false,
            }
        );
        assert_eq!(
            cmds[1],
            super::HostCommand::SetVisible {
                node_id: 5,
                visible: true,
            }
        );
        assert_eq!(cmds[2], super::HostCommand::LoadScene { scene_index: 2 });

        let t = vm.call("sample_elapsed", &[]).unwrap().as_f64_unchecked();
        assert!((t - 3.25).abs() < 1e-6);

        let r1 = vm.call("sample_rand", &[]).unwrap().as_f64_unchecked();
        let r2 = vm.call("sample_rand", &[]).unwrap().as_f64_unchecked();
        assert!((0.0..1.0).contains(&r1));
        assert!((0.0..1.0).contains(&r2));
        assert!((r1 - r2).abs() > 1e-9);
    }

    #[test]
    fn bb_fuel_exhaustion_on_infinite_while() {
        let src = r#"
fn spin() -> i32 {
    while true {
    }
    return 0
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.set_instruction_limit(1_000);
        let err = vm.call("spin", &[]).unwrap_err();
        assert!(matches!(err, super::VmError::FuelExhausted));
    }

    #[test]
    fn bb_call_depth_exhaustion_on_infinite_recursion() {
        let src = r#"
fn recurse(n: i32) -> i32 {
    return recurse(n + 1)
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.set_max_call_depth(32);
        let err = vm.call("recurse", &[Value::from_i32(0)]).unwrap_err();
        assert!(matches!(err, super::VmError::CallDepthExceeded));
    }

    #[test]
    fn bb_string_literal_loading() {
        let src = r#"
fn greet() -> str {
    return "hello_bbe"
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        let val = vm.call("greet", &[]).unwrap();
        let h = val.as_handle().unwrap();
        match vm.heap.get(h) {
            Some(crate::heap::ObjKind::String(s)) => assert_eq!(s, "hello_bbe"),
            _ => panic!("expected interned string handle"),
        }
    }

    #[test]
    fn bb_unary_neg_precedence() {
        let src = r#"
fn neg_add(a: i32, b: i32) -> i32 {
    return -a + b
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        let res = vm
            .call("neg_add", &[Value::from_i32(3), Value::from_i32(10)])
            .unwrap();
        assert_eq!(res.as_i32_unchecked(), 7);
    }

    #[test]
    fn bb_gc_preserves_live_register_and_string_roots() {
        let src = r#"
fn greet() -> str {
    return "rooted_str"
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        let str_handle = vm.string_handles[0].as_handle().unwrap();
        let live_list = vm.heap.alloc_list(vec![Value::from_i32(42)]);
        vm.regs[0] = Value::from_handle(live_list);
        vm.active_reg_top = 1;
        for i in 0..1500 {
            let _ = vm.heap.alloc_list(vec![Value::from_i32(i)]);
        }
        vm.gc_step(std::time::Duration::from_secs(1));
        vm.gc_step(std::time::Duration::from_secs(1));
        assert!(matches!(
            vm.heap.get(live_list),
            Some(crate::heap::ObjKind::List(items))
                if items.len() == 1 && items[0].as_i32_unchecked() == 42
        ));
        assert!(matches!(
            vm.heap.get(str_handle),
            Some(crate::heap::ObjKind::String(s)) if s == "rooted_str"
        ));
        assert!(vm.heap.live_objects() < 50);
    }

    #[test]
    fn bb_anim_host_calls_emit_and_sanitize() {
        let src = r#"
fn drive_anim() {
    play_anim(5, "Walk", true)
    set_anim_speed(5, 1.5)
    stop_anim(5)
    stop_anim(-3)
}

fn drive_speed(s: f64) {
    set_anim_speed(5, s)
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.call("drive_anim", &[]).unwrap();
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 4);
        assert_eq!(
            cmds[0],
            super::HostCommand::PlayAnim {
                node_id: 5,
                clip_name: "Walk".to_string(),
                looping: true,
            }
        );
        assert_eq!(
            cmds[1],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: 1.5,
            }
        );
        assert_eq!(cmds[2], super::HostCommand::StopAnim { node_id: 5 });
        assert_eq!(cmds[3], super::HostCommand::StopAnim { node_id: 0 });

        vm.call("drive_speed", &[Value::from_f64(f64::NAN)]).unwrap();
        vm.call("drive_speed", &[Value::from_f64(f64::INFINITY)]).unwrap();
        vm.call("drive_speed", &[Value::from_f64(f64::NEG_INFINITY)]).unwrap();
        vm.call("drive_speed", &[Value::from_f64(25.0)]).unwrap();
        vm.call("drive_speed", &[Value::from_f64(-42.0)]).unwrap();
        let speed_cmds = vm.drain_host_commands();
        assert_eq!(speed_cmds.len(), 5);
        assert_eq!(
            speed_cmds[0],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: 1.0,
            }
        );
        assert_eq!(
            speed_cmds[1],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: 1.0,
            }
        );
        assert_eq!(
            speed_cmds[2],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: 1.0,
            }
        );
        assert_eq!(
            speed_cmds[3],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: 10.0,
            }
        );
        assert_eq!(
            speed_cmds[4],
            super::HostCommand::SetAnimSpeed {
                node_id: 5,
                speed: -10.0,
            }
        );
    }

    #[test]
    fn list_push_pop_and_string_builtins_work() {
        let src = r#"
fn test_ops() -> int {
    let items: List<int> = [10, 20];
    list_push(items, 30);
    let last: int = list_pop(items);
    let a: str = "hotel_";
    let b: str = "404";
    let c: str = str_concat(a, b);
    return last + list_len(items) + str_len(c);
}
"#;
        let module = crate::compile_source(src).expect("compile");
        let mut vm = Vm::new(module);
        let res = vm.call("test_ops", &[]).expect("run");
        assert_eq!(res.as_i32_unchecked(), 41);
    }

    #[test]
    fn runtime_error_records_function_name_and_source_line() {
        let src = r#"
fn bad_div(x: int) -> int {
    let z: int = 0;
    return x / z;
}
"#;
        let module = crate::compile_source(src).expect("compile");
        let mut vm = Vm::new(module);
        let err = vm.call("bad_div", &[Value::from_i32(10)]).unwrap_err();
        assert!(matches!(err, super::VmError::DivisionByZero));
        let (fn_name, line) = vm.last_error_location().expect("error location");
        assert_eq!(fn_name, "bad_div");
        assert_eq!(line, 4);
    }

    #[test]
    fn bb_light_audio_and_restart_host_commands_compile_and_emit() {
        let src = r#"
fn main() {
    set_light_enabled(7, 0)
    set_light_intensity(7, 3.5)
    set_light_color(7, 1.0, 0.2, 0.1)
    set_light_range(7, 18.0)
    play_sound_3d(4, 1.0, 2.0, -3.0, 0.75)
    stop_sound(0)
    restart_scene()
}
"#;
        let module = compile_source(src).unwrap();
        let mut vm = Vm::new(module);
        vm.call("main", &[]).unwrap();
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 7);
        assert_eq!(cmds[0], super::HostCommand::SetLightEnabled { node_id: 7, enabled: false });
        assert_eq!(cmds[1], super::HostCommand::SetLightIntensity { node_id: 7, intensity: 3.5 });
        assert_eq!(cmds[2], super::HostCommand::SetLightColor { node_id: 7, color: [1.0, 0.2, 0.1] });
        assert_eq!(cmds[3], super::HostCommand::SetLightRange { node_id: 7, range: 18.0 });
        assert_eq!(cmds[4], super::HostCommand::PlaySound3d { id: 4, pos: [1.0, 2.0, -3.0], volume: 0.75 });
        assert_eq!(cmds[5], super::HostCommand::StopSound { id: 0 });
        assert_eq!(cmds[6], super::HostCommand::RestartScene);
    }

    #[test]
    fn bb_script_emits_hotel_and_coop_host_commands() {
        let src = r#"
on once {
    hotel_generate(1337, 3, 2)
    coop_place_prop(1001, 1.5, 2.0, -3.5)
    coop_snap_photo(0, 0.0, 1.5, 0.0, 0.0, 0.0, -1.0)
}
"#;
        let module = crate::compile_source(src).expect("compile hotel/coop script");
        let mut vm = Vm::new(module);
        vm.call("on_once", &[]).expect("run hotel/coop script");
        let cmds = vm.drain_host_commands();
        assert_eq!(cmds.len(), 3);
        assert_eq!(
            cmds[0],
            super::HostCommand::HotelGenerate {
                seed: 1337,
                floors: 3,
                rooms_per_floor: 2
            }
        );
        assert_eq!(
            cmds[1],
            super::HostCommand::CoopPlaceProp {
                prop_id: 1001,
                x: 1.5,
                y: 2.0,
                z: -3.5
            }
        );
        assert_eq!(
            cmds[2],
            super::HostCommand::CoopSnapPhoto {
                floor_idx: 0,
                cx: 0.0,
                cy: 1.5,
                cz: 0.0,
                fx: 0.0,
                fy: 0.0,
                fz: -1.0
            }
        );
    }

    #[test]
    fn bb_string_eq_neq_concat_to_str_contains_and_rand_range() {
        let src = r#"
fn main() -> f64 {
    let a: str = "hotel" + "_" + to_str(402.0)
    bite eq_ok: f64 = 0.0
    if a == "hotel_402" {
        eq_ok = 1.0
    }
    bite neq_ok: f64 = 0.0
    if a != "hotel_403" {
        neq_ok = 1.0
    }
    let has_sub: f64 = str_contains(a, "402")
    let r: f64 = rand_range(10.0, 20.0)
    bite r_ok: f64 = 0.0
    if r >= 10.0 and r <= 20.0 {
        r_ok = 1.0
    }
    let dt: f64 = get_dt()
    return eq_ok + neq_ok + has_sub + r_ok + dt
}
"#;
        let module = crate::compile_source(src).expect("compile string & math helpers");
        let mut vm = Vm::new(module);
        vm.set_host_dt(0.25);
        let res = vm.call("main", &[]).expect("run main").as_f64_unchecked();
        assert!((res - 4.25).abs() < 1e-6, "expected 4.25, got {res}");
    }

    #[test]
    fn bb_scripted_anim_tweens_spawn_hierarchy_materials_timers_signals_and_fx() {
        let src = r#"
fn main() -> i32 {
    tween_pos(1, 5.0, 6.0, 7.0, 1.5, 3)
    tween_rot(1, 0.0, 90.0, 0.0, 1.0, 2)
    tween_scale(1, 2.0, 2.0, 2.0, 0.5, 4)
    stop_tweens(1)
    anim_create("flicker")
    anim_add_key_pos("flicker", 0.0, 0.0, 0.0, 0.0)
    anim_add_key_rot("flicker", 1.0, 0.0, 180.0, 0.0)
    anim_add_key_scale("flicker", 1.0, 1.5, 1.5, 1.5)
    anim_play_scripted(1, "flicker", 1)
    let p: i32 = spawn_primitive("cube", 1.0, 2.0, 3.0, 1.0, 1.0, 1.0)
    let c: i32 = clone_node(p, 4.0, 5.0, 6.0)
    set_parent(c, p)
    let cnt: i32 = get_child_count(p)
    let first: i32 = get_child(p, 0)
    set_material_color(p, 0.8, 0.1, 0.1, 1.0)
    set_material_pbr(p, 0.5, 0.3)
    set_emissive(p, 1.0, 0.2, 0.0, 3.5)
    set_fog(1, 0.08, 0.05, 0.06, 0.07)
    set_postfx_param(3, 0.75)
    set_sky_exposure(0.6)
    timer_set("chase", 2.5)
    emit_signal("door_open", 7.0)
    camera_shake(0.35, 0.4)
    vibrate(120, 0.8)
    destroy_node(c)
    if cnt == 1 and first == c {
        return p
    }
    return -1
}
"#;
        let module = crate::compile_source(src).expect("compile all 33 new builtins");
        let mut vm = Vm::new(module);
        let ret = vm.call("main", &[]).expect("run main").as_i32_unchecked();
        assert_eq!(ret, 100_000);
        let cmds = vm.drain_host_commands();
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::TweenPos { node_id: 1, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::AnimPlayScripted { node_id: 1, looping: true, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SpawnPrimitive { node_id: 100_000, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::CloneNode { new_node_id: 100_001, src_node_id: 100_000, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetMaterialColor { node_id: 100_000, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetFog { enabled: true, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::CameraShake { .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::Vibrate { duration_ms: 120, .. })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::DestroyNode { node_id: 100_001 })));
    }

    #[test]
    fn ui_progress_checked_and_anim_host_functions() {
        let src = r#"
fn main() -> f64 {
    bite p0: f64 = get_ui_progress(10)
    set_ui_progress(10, 0.75)
    bite p1: f64 = get_ui_progress(10)
    bite c0: f64 = get_ui_checked(11)
    set_ui_checked(11, 1)
    bite c1: f64 = get_ui_checked(11)
    play_ui_anim(12, "bounce")
    stop_ui_anim(12)
    return p0 + p1 * 10.0 + c0 * 100.0 + c1 * 1000.0
}
"#;
        let module = compile_source(src).expect("compile ui host fns");
        let mut vm = Vm::new(module);
        vm.set_host_ui_progress(10, 0.25);
        vm.set_host_ui_checked(11, false);
        let ret = vm.call("main", &[]).expect("run main").as_f64_unchecked();
        // 0.25 + 7.5 + 0.0 + 1000.0 = 1007.75
        assert!((ret - 1007.75).abs() < 1e-6, "unexpected ret: {ret}");
        let cmds = vm.drain_host_commands();
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetUiProgress { id: 10, progress } if (*progress - 0.75).abs() < 1e-5)));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetUiChecked { id: 11, checked: true })));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::PlayUiAnim { id: 12, preset } if preset == "bounce")));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::StopUiAnim { id: 12 })));
    }

    #[test]
    fn gi_preset_and_all_properties_host_functions() {
        let src = r#"
fn main() -> f64 {
    set_gi_preset("torchlight")
    bite i0: f64 = get_gi_intensity()
    bite b0: f64 = get_gi_bounce()
    bite mb0: i32 = get_gi_multi_bounce()
    set_gi_enabled(1)
    set_gi_intensity(1.8)
    set_gi_bounce(1.1)
    set_gi_multi_bounce(0)
    set_gi_sky(0.25)
    set_gi_sun_bounce(0.5)
    set_gi_ground(0.4)
    set_gi_albedo(0.85)
    set_gi_ambient(0.06)
    set_gi_range(16.0)
    bite en: i32 = get_gi_enabled()
    bite mb1: i32 = get_gi_multi_bounce()
    bite bonus: f64 = 0.0
    if mb0 == 1 { bonus = bonus + 1.0 }
    if en == 1 { bonus = bonus + 1.0 }
    if mb1 == 0 { bonus = bonus + 0.0 }
    return i0 + b0 + bonus
        + get_gi_intensity()
        + get_gi_bounce()
        + get_gi_sky()
        + get_gi_sun_bounce()
        + get_gi_ground()
        + get_gi_albedo()
        + get_gi_ambient()
        + get_gi_range()
}
"#;
        let module = compile_source(src).expect("compile gi host fns");
        let mut vm = Vm::new(module);
        let ret = vm.call("main", &[]).expect("run main").as_f64_unchecked();
        // Torchlight preset: intensity=1.35, bounce=1.20, multi_bounce=1.0 -> 3.55
        // Setters: enabled=1, intensity=1.8, bounce=1.1, multi_bounce=0, sky=0.25,
        //          sun_bounce=0.5, ground=0.4, albedo=0.85, ambient=0.06, range=16.0 -> 21.96
        // Total = 25.51
        assert!((ret - 25.51).abs() < 1e-4, "unexpected gi sum: {ret}");
        let cmds = vm.drain_host_commands();
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetGiPreset { preset } if preset == "torchlight")));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetGiParam { slot: 1, value } if (*value - 1.8).abs() < 1e-5)));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetGiParam { slot: 9, value } if (*value - 16.0).abs() < 1e-5)));
        assert!(!vm.host_gi().multi_bounce);
        assert!((vm.host_gi().probe_range - 16.0).abs() < 1e-5);
    }

    #[test]
    fn bb_globals_enums_maps_shapes_and_wait() {
        let src = r#"
enum Mode {
    Idle = 0,
    Run = 1
}
shape Actor {
    hp: num,
    name: text
}
export bite speed: num = 4.5 range(0.0, 10.0)
bite mode = Mode.Run
bite bag = { "coins": 3.0 }
bite hero = Actor(100.0, "Ada")

fn main() -> f64 {
    bag["coins"] = 7.0
    hero.hp = hero.hp - 10.0
    return speed + mode + bag["coins"] + hero.hp
}
"#;
        let module = compile_source(src).expect("compile complete language sample");
        let mut vm = Vm::new(module);
        let ret = vm.call("main", &[]).expect("run main").as_f64_unchecked();
        assert!((ret - (4.5 + 1.0 + 7.0 + 90.0)).abs() < 1e-6, "got {ret}");
        let vars = crate::extract_editable_script_vars(src);
        assert!(vars.iter().any(|v| v.name == "speed"));
        assert!(matches!(
            vars.iter().find(|v| v.name == "speed").and_then(|v| v.hint.clone()),
            Some(crate::ExportHint::Range { min, max }) if (min - 0.0).abs() < 1e-9 && (max - 10.0).abs() < 1e-9
        ));
    }

    #[test]
    fn bb_vec2_color_input_project_and_overlap_hosts() {
        let src = r#"
fn main() -> f64 {
    bite p = vec2(3.0, 4.0)
    bite c = color(0.2, 0.4, 0.6, 1.0)
    project_set_num("target_fps", 90.0)
    set_bus_volume("music", 0.5)
    wait(0.0)
    return p.x + p.y + c.r + mouse_x() + touch_count() + project_get_num("target_fps") + get_bus_volume("music") + overlap_sphere_count(0.0, 0.0, 0.0, 2.0)
}
"#;
        let module = compile_source(src).expect("compile host sample");
        let mut vm = Vm::new(module);
        vm.set_host_mouse(1.5, 2.0, 0.0, 0.0, 0, 0);
        vm.set_host_project_num("target_fps", 60.0);
        vm.set_host_colliders(vec![(7, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0])]);
        let first = vm.call("main", &[]);
        assert!(matches!(first, Err(crate::VmError::Yielded)) || first.is_ok());
        if vm.is_yielded() {
            vm.tick_wait(0.0);
            let ret = vm.call("main", &[]).expect("resume").as_f64_unchecked();
            assert!(ret > 90.0, "got {ret}");
        } else {
            let ret = first.unwrap().as_f64_unchecked();
            assert!(ret > 90.0, "got {ret}");
        }
    }

    #[test]
    fn bb_shape_methods_and_inheritance() {
        let src = r#"
shape Entity {
    hp: num
    act damage(amount) {
        self.hp = self.hp - amount
        give self.hp
    }
}
shape Player : Entity {
    speed: num
    act damage(amount) {
        give super.damage(amount * 0.5)
    }
}
fn main() -> f64 {
    bite p = Player(100.0, 4.0)
    bite left = p.damage(20.0)
    set_prop_num(1, "position.y", 3.5)
    set_prop_num(1, "light.intensity", 2.0)
    set_prop_num(1, "camera.fov", 75.0)
    set_prop_num(1, "audio.volume", 0.4)
    set_prop_num(1, "material.metallic", 0.8)
    return left + get_prop_num(1, "position.y") + get_light_intensity(1) + get_fov(1) + get_audio_volume(1) + get_material_metallic(1)
}
"#;
        let module = compile_source_named(src, "player.bb").expect("compile methods");
        let mut vm = Vm::new(module);
        vm.set_host_position(1, [0.0, 0.0, 0.0]);
        let ret = vm.call("main", &[]).expect("run").as_f64_unchecked();
        assert!((ret - (90.0 + 3.5 + 2.0 + 75.0 + 0.4 + 0.8)).abs() < 1e-4, "got {ret}");
    }

    #[test]
    fn bb_dedicated_collider_particle_ui_fields() {
        let src = r#"
fn main() -> f64 {
    set_collider_mass(1, 4.5)
    set_collider_friction(1, 0.2)
    set_collider_sensor(1, 1.0)
    set_particle_emission_rate(1, 40.0)
    set_particle_playing(1, 0.0)
    set_particle_flipbook_texture(1, "spark.png")
    set_ui_opacity(1, 0.5)
    set_ui_font_size(1, 22.0)
    set_ui_image_path(1, "icon.png")
    set_prop_num(1, "ui.width", 200.0)
    return get_collider_mass(1) + get_collider_friction(1) + get_collider_sensor(1) + get_particle_emission_rate(1) + get_particle_playing(1) + get_ui_opacity(1) + get_ui_font_size(1) + get_prop_num(1, "ui.width")
}
"#;
        let module = compile_source(src).expect("compile dedicated fields");
        let mut vm = Vm::new(module);
        let ret = vm.call("main", &[]).expect("run").as_f64_unchecked();
        assert!((ret - (4.5 + 0.2 + 1.0 + 40.0 + 0.0 + 0.5 + 22.0 + 200.0)).abs() < 1e-4, "got {ret}");
        let cmds = vm.drain_host_commands();
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetNodePropNum { key, value, .. } if key == "collider.mass" && (*value - 4.5).abs() < 1e-6)));
        assert!(cmds.iter().any(|c| matches!(c, super::HostCommand::SetNodePropText { key, value, .. } if key == "ui.image_path" && value == "icon.png")));
    }

    #[test]
    fn bb_sandboxed_file_io_and_traversal_blocked() {
        let dir = std::env::temp_dir().join(format!("bbe_bb_file_io_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let src = r#"
fn run() -> i32 {
    let mk: i32 = dir_create("saves/slot1")
    let w1: i32 = file_write("saves/slot1/hero.txt", "hp=100\n")
    let a1: i32 = file_append("saves/slot1/hero.txt", "ammo=24")
    let ex: i32 = file_exists("saves/slot1/hero.txt")
    let content: str = file_read("saves/slot1/hero.txt")
    let listing: str = dir_list("saves/slot1")
    let bad1: i32 = file_write("../escape.txt", "nope")
    let bad2: i32 = file_write("/abs_escape.txt", "nope")
    let bad3: i32 = file_write("saves/../../escape.txt", "nope")
    let del: i32 = file_delete("saves/slot1/hero.txt")
    let after: i32 = file_exists("saves/slot1/hero.txt")
    if mk == 1 && w1 == 1 && a1 == 1 && ex == 1 && str_contains(content, "ammo=24") > 0.5 && listing == "hero.txt" && bad1 == 0 && bad2 == 0 && bad3 == 0 && del == 1 && after == 0 {
        return 1
    }
    return 0
}
"#;
        let module = crate::compile_source(src).expect("compile file io script");
        let mut vm = Vm::new(module);
        vm.set_host_user_data_path(dir.to_string_lossy().into_owned());
        let res = vm.call("run", &[]).expect("run file io");
        assert_eq!(res, crate::Value::from_i32(1));
        assert!(!dir.parent().unwrap().join("escape.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bb_node_discovery_tags_props_and_call_node() {
        let src = r#"
fn run() -> i32 {
    let e1: i32 = node_exists(10)
    let e2: i32 = node_exists(999)
    let nm: str = get_node_name(10)
    let ch: i32 = find_child(10, "turret")
    add_tag(10, "enemy")
    add_tag(20, "enemy")
    let ht: i32 = has_tag(10, "enemy")
    let tc: i32 = get_tag_count("enemy")
    let first: i32 = get_node_by_tag("enemy", 0)
    let second: i32 = get_node_by_tag("enemy", 1)
    remove_tag(10, "enemy")
    let ht_after: i32 = has_tag(10, "enemy")
    let hp1: i32 = has_prop(10, "hp")
    let hp2: i32 = has_prop(10, "missing")
    call_node(20, "on_alert")
    if e1 == 1 && e2 == 0 && nm == "Boss" && ch == 20 && ht == 1 && tc == 2 && first == 10 && second == 20 && ht_after == 0 && hp1 == 1 && hp2 == 0 {
        return 1
    }
    return 0
}
"#;
        let module = crate::compile_source(src).expect("compile node/tag script");
        let mut vm = Vm::new(module);
        vm.set_host_node_name("Boss".into(), 10);
        vm.set_host_node_name("Turret".into(), 20);
        vm.set_host_node_parent(20, 10);
        vm.set_host_prop_num(10, "hp", 250.0);
        let res = vm.call("run", &[]).expect("run node/tag test");
        assert_eq!(res, crate::Value::from_i32(1));
        let cmds = vm.drain_host_commands();
        assert!(cmds.iter().any(|c| matches!(c, crate::HostCommand::CallNodeMethod { node_id: 20, method } if method == "on_alert")));
    }


    #[test]
    fn bb_break_and_continue_in_while_for_and_repeat() {
        let src = r#"
fn run() -> i32 {
    var sum: i32 = 0
    for i in 0..10 {
        if i == 3 {
            continue
        }
        if i == 7 {
            break
        }
        sum = sum + i
    }
    var w: i32 = 0
    while w < 10 {
        w = w + 1
        if w == 2 {
            continue
        }
        if w == 5 {
            break
        }
        sum = sum + w
    }
    var r: i32 = 0
    repeat 10 times {
        r = r + 1
        if r == 4 {
            break
        }
    }
    return sum + r
}
"#;
        let module = crate::compile_source(src).expect("compile break/continue");
        let mut vm = Vm::new(module);
        let res = vm.call("run", &[]).expect("run break/continue");
        assert_eq!(res, crate::Value::from_i32(30));

        assert!(crate::compile_source("fn bad() { break }").is_err());
        assert!(crate::compile_source("fn bad() { continue }").is_err());
    }

    #[test]
    fn bb_stdlib_strings_maps_and_math_work() {
        let src = r#"
fn run() -> i32 {
    let raw: str = "  Hello,World,BBE  "
    let trimmed: str = str_trim(raw)
    let parts: List<str> = str_split(trimmed, ",")
    let joined: str = str_join(parts, "-")
    let rep: str = str_replace(joined, "World", "Engine")
    let low: str = str_lower(rep)
    let up: str = str_upper("bbe")
    let sw: i32 = str_starts_with(low, "hello-")
    let ew: i32 = str_ends_with(low, "-bbe")
    let sub: str = str_sub(up, 0, 2)
    let pos: i32 = str_index_of(low, "engine")
    let pi: i32 = parse_int("42")
    let pf: f64 = parse_num("3.5")
    let s42: str = int_to_str(pi)
    let m: map = map()
    m["hp"] = 100.0
    m["mp"] = 50.0
    let rem: i32 = map_remove(m, "mp")
    let ml1: i32 = map_len(m)
    map_clear(m)
    let ml2: i32 = map_len(m)
    let ang: f64 = lerp_angle(350.0, 10.0, 0.5)
    let mt: f64 = move_toward(2.0, 10.0, 3.0)
    let sm: f64 = smoothstep(0.0, 10.0, 5.0)
    let ut: f64 = unix_time()
    if sw == 1 && ew == 1 && sub == "BB" && pos == 6 && s42 == "42" && pf > 3.4 && rem == 1 && ml1 == 1 && ml2 == 0 && ang > 359.0 && mt == 5.0 && sm == 0.5 && ut > 1000000.0 {
        return 1
    }
    return 0
}
"#;
        let module = crate::compile_source(src).expect("compile stdlib test");
        let mut vm = Vm::new(module);
        let res = vm.call("run", &[]).expect("run stdlib test");
        assert_eq!(res, crate::Value::from_i32(1));
    }

}
