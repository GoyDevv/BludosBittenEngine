use std::collections::HashMap;
use crate::bytecode::HostFn;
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
    LogText { text: String },
    SetVar { key: String, value: f64 },
    SetFov { node_id: u32, fov_deg: f32 },
    NavMoveTo { node_id: u32, x: f32, y: f32, z: f32, speed: f32 },
    NavStop { node_id: u32 },
    PhysicsExplosion { x: f32, y: f32, z: f32, radius: f32, force: f32, lift: f32 },
    JointSetMotor { node_id: u32, target_vel: f32, max_force: f32 },
}

const REG_FRAME_GUARD: usize = 512;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VerifyError {
    EmptyFunction {
        fn_id: usize,
    },
    InvalidOpcode {
        fn_id: usize,
        pc: usize,
        opcode: u8,
    },
    JumpTargetOutOfBounds {
        fn_id: usize,
        pc: usize,
        target: isize,
        code_len: usize,
    },
    TruncatedFusedJump {
        fn_id: usize,
        pc: usize,
    },
    ConstantOutOfBounds {
        fn_id: usize,
        pc: usize,
        index: usize,
        len: usize,
    },
    StringConstantOutOfBounds {
        fn_id: usize,
        pc: usize,
        index: usize,
        len: usize,
    },
    FunctionOutOfBounds {
        fn_id: usize,
        pc: usize,
        callee: usize,
        len: usize,
    },
    RegisterOutOfBounds {
        fn_id: usize,
        pc: usize,
        reg: usize,
        frame_limit: usize,
    },
    Vec3FieldOutOfBounds {
        fn_id: usize,
        pc: usize,
        field: usize,
    },
    MissingReturnTerminator {
        fn_id: usize,
    },
    LookupFunctionOutOfBounds {
        name: String,
        fn_id: u16,
        len: usize,
    },
    InvalidFusedJumpTail {
        fn_id: usize,
        pc: usize,
        opcode: u8,
    },
    MisalignedJumpTarget {
        fn_id: usize,
        pc: usize,
        target: usize,
    },
    InvalidHostFn {
        fn_id: usize,
        pc: usize,
        host_fn: usize,
    },
    ForgedConstantHandle {
        index: usize,
    },
}

fn host_fn_arity(id: u8) -> Option<usize> {
    match id {
        x if x == HostFn::InputX as u8
            || x == HostFn::InputY as u8
            || x == HostFn::Elapsed as u8
            || x == HostFn::Rand as u8
            || x == HostFn::GetSelfId as u8 => Some(0),
        x if x == HostFn::GetPosX as u8
            || x == HostFn::GetPosY as u8
            || x == HostFn::GetPosZ as u8
            || x == HostFn::SetTime as u8
            || x == HostFn::LogValue as u8
            || x == HostFn::PlaySound as u8
            || x == HostFn::IsPressed as u8
            || x == HostFn::LoadScene as u8
            || x == HostFn::StopAnim as u8
            || x == HostFn::MathTan as u8
            || x == HostFn::MathAsin as u8
            || x == HostFn::MathAcos as u8
            || x == HostFn::MathFloor as u8
            || x == HostFn::MathCeil as u8
            || x == HostFn::MathRound as u8
            || x == HostFn::MathDegToRad as u8
            || x == HostFn::MathRadToDeg as u8
            || x == HostFn::MathSign as u8
            || x == HostFn::IsOnFloor as u8
            || x == HostFn::IsOnWall as u8
            || x == HostFn::IsOnCeiling as u8
            || x == HostFn::GetVelX as u8
            || x == HostFn::GetVelY as u8
            || x == HostFn::GetVelZ as u8
            || x == HostFn::GetRotX as u8
            || x == HostFn::GetRotY as u8
            || x == HostFn::GetRotZ as u8
            || x == HostFn::GetForwardX as u8
            || x == HostFn::GetForwardY as u8
            || x == HostFn::GetForwardZ as u8
            || x == HostFn::GetRightX as u8
            || x == HostFn::GetRightY as u8
            || x == HostFn::GetRightZ as u8
            || x == HostFn::FindNode as u8
            || x == HostFn::GetParent as u8
            || x == HostFn::SetActiveCamera as u8
            || x == HostFn::GetJoystickX as u8
            || x == HostFn::GetJoystickY as u8
            || x == HostFn::IsButtonPressed as u8
            || x == HostFn::LogText as u8
            || x == HostFn::GetVar as u8
            || x == HostFn::GetUpX as u8
            || x == HostFn::GetUpY as u8
            || x == HostFn::GetUpZ as u8
            || x == HostFn::GetScaleX as u8
            || x == HostFn::GetScaleY as u8
            || x == HostFn::GetScaleZ as u8
            || x == HostFn::IsButtonClicked as u8
            || x == HostFn::NavStop as u8
            || x == HostFn::NavRemaining as u8 => Some(1),
        x if x == HostFn::SetUiValue as u8
            || x == HostFn::SetUiProgress as u8
            || x == HostFn::EmitParticles as u8
            || x == HostFn::SetVisible as u8
            || x == HostFn::SetAnimSpeed as u8
            || x == HostFn::MathAtan2 as u8
            || x == HostFn::MathMin as u8
            || x == HostFn::MathMax as u8
            || x == HostFn::MathPow as u8
            || x == HostFn::SetUiText as u8
            || x == HostFn::SetVar as u8
            || x == HostFn::SetFov as u8 => Some(2),
        x if x == HostFn::PlayAnim as u8
            || x == HostFn::MathClamp as u8
            || x == HostFn::MathLerp as u8
            || x == HostFn::SetUiPos as u8
            || x == HostFn::JointSetMotor as u8 => Some(3),
        x if x == HostFn::MoveNode as u8
            || x == HostFn::SetPos as u8
            || x == HostFn::RotateNode as u8
            || x == HostFn::SetRot as u8
            || x == HostFn::SetScale as u8
            || x == HostFn::SetVelocity as u8
            || x == HostFn::ApplyImpulse as u8
            || x == HostFn::MoveAndSlide as u8
            || x == HostFn::ApplyForce as u8
            || x == HostFn::ApplyTorque as u8
            || x == HostFn::SetAngularVelocity as u8
            || x == HostFn::LookAt as u8 => Some(4),
        x if x == HostFn::SetUiColor as u8 || x == HostFn::NavMoveTo as u8 => Some(5),
        x if x == HostFn::Dist3D as u8 || x == HostFn::PhysicsExplosion as u8 => Some(6),
        x if x == HostFn::RaycastDist as u8 || x == HostFn::RaycastNode as u8 => Some(7),
        x if x == HostFn::SpherecastDist as u8 => Some(8),
        _ => None,
    }
}

pub fn verify_module(module: &CompiledModule) -> Result<(), VerifyError> {
    for (index, val) in module.constants.iter().enumerate() {
        if val.as_handle().is_some() {
            return Err(VerifyError::ForgedConstantHandle { index });
        }
    }
    let num_funcs = module.functions.len();
    for (name, &fid) in &module.fn_lookup {
        if usize::from(fid) >= num_funcs {
            return Err(VerifyError::LookupFunctionOutOfBounds {
                name: name.clone(),
                fn_id: fid,
                len: num_funcs,
            });
        }
    }

    let check_reg = |fn_id: usize, pc: usize, reg: usize| -> Result<(), VerifyError> {
        if reg >= REG_FRAME_GUARD {
            Err(VerifyError::RegisterOutOfBounds {
                fn_id,
                pc,
                reg,
                frame_limit: REG_FRAME_GUARD,
            })
        } else {
            Ok(())
        }
    };

    let check_jump =
        |fn_id: usize, pc: usize, target: isize, code_len: usize| -> Result<(), VerifyError> {
            if target < 0 || (target as usize) >= code_len {
                Err(VerifyError::JumpTargetOutOfBounds {
                    fn_id,
                    pc,
                    target,
                    code_len,
                })
            } else {
                Ok(())
            }
        };

    let const_len = module.constants.len();
    let str_len = module.string_constants.len();

    for (fn_id, func) in module.functions.iter().enumerate() {
        let code = &func.code;
        if code.is_empty() {
            return Err(VerifyError::EmptyFunction { fn_id });
        }
        let code_len = code.len();
        let mut is_start = vec![false; code_len];
        let mut jumps: Vec<(usize, isize)> = Vec::new();
        let mut pc = 0usize;
        let mut last_op = 0u8;
        while pc < code_len {
            is_start[pc] = true;
            let ins = code[pc];
            let op = decode_op(ins);
            let a = decode_a(ins);
            let b = decode_b(ins);
            let c = decode_c(ins);
            last_op = op;
            match op {
                OP_LOAD_NIL | OP_LOAD_BOOL | OP_LOAD_I16 | OP_RET => {
                    check_reg(fn_id, pc, a)?;
                }
                OP_RET_VOID => {}
                OP_LOAD_K => {
                    check_reg(fn_id, pc, a)?;
                    let bx = decode_bx(ins);
                    if bx >= const_len {
                        return Err(VerifyError::ConstantOutOfBounds {
                            fn_id,
                            pc,
                            index: bx,
                            len: const_len,
                        });
                    }
                }
                OP_LOAD_STR => {
                    check_reg(fn_id, pc, a)?;
                    let bx = decode_bx(ins);
                    if bx >= str_len {
                        return Err(VerifyError::StringConstantOutOfBounds {
                            fn_id,
                            pc,
                            index: bx,
                            len: str_len,
                        });
                    }
                }
                OP_MOVE | OP_NEG_I | OP_NEG_F | OP_NOT | OP_LIST_LEN | OP_BUILTIN_SQRT
                | OP_BUILTIN_ABS | OP_BUILTIN_SIN | OP_BUILTIN_COS | OP_ADD_IMM_I => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b)?;
                }
                OP_ADD_II | OP_SUB_II | OP_MUL_II | OP_DIV_II | OP_MOD_II | OP_ADD_FF
                | OP_SUB_FF | OP_MUL_FF | OP_DIV_FF | OP_EQ_II | OP_LT_II | OP_LE_II
                | OP_EQ_FF | OP_LT_FF | OP_LE_FF | OP_LIST_GET | OP_LIST_SET | OP_VEC3_ADD
                | OP_VEC3_SUB | OP_VEC3_MUL_S | OP_VEC3_DOT => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b)?;
                    check_reg(fn_id, pc, c)?;
                }
                OP_VEC3_NEW => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b + 2)?;
                }
                OP_VEC3_FIELD => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b)?;
                    if c >= 4 {
                        return Err(VerifyError::Vec3FieldOutOfBounds {
                            fn_id,
                            pc,
                            field: c,
                        });
                    }
                }
                OP_NEW_LIST => {
                    check_reg(fn_id, pc, a)?;
                    if c > 0 {
                        check_reg(fn_id, pc, b + c - 1)?;
                    } else {
                        check_reg(fn_id, pc, b)?;
                    }
                }
                OP_JMP => {
                    let target = (pc as isize + 1) + decode_sbx(ins);
                    jumps.push((pc, target));
                }
                OP_JMP_IF_FALSE => {
                    check_reg(fn_id, pc, a)?;
                    let target = (pc as isize + 1) + decode_sbx(ins);
                    jumps.push((pc, target));
                }
                OP_FOR_PREP_I | OP_FOR_STEP_I => {
                    check_reg(fn_id, pc, a + 1)?;
                    let target = (pc as isize + 1) + decode_sbx(ins);
                    jumps.push((pc, target));
                }
                OP_LT_JMP_I | OP_LE_JMP_I | OP_EQ_JMP_I => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b)?;
                    if pc + 1 >= code_len {
                        return Err(VerifyError::TruncatedFusedJump { fn_id, pc });
                    }
                    let jmp_ins = code[pc + 1];
                    let tail_op = decode_op(jmp_ins);
                    if tail_op != OP_JMP {
                        return Err(VerifyError::InvalidFusedJumpTail {
                            fn_id,
                            pc: pc + 1,
                            opcode: tail_op,
                        });
                    }
                    let target = (pc as isize + 2) + decode_sbx(jmp_ins);
                    jumps.push((pc, target));
                    pc += 1;
                }
                OP_LT_IMM_JMP_I | OP_LE_IMM_JMP_I => {
                    check_reg(fn_id, pc, a)?;
                    if pc + 1 >= code_len {
                        return Err(VerifyError::TruncatedFusedJump { fn_id, pc });
                    }
                    let jmp_ins = code[pc + 1];
                    let tail_op = decode_op(jmp_ins);
                    if tail_op != OP_JMP {
                        return Err(VerifyError::InvalidFusedJumpTail {
                            fn_id,
                            pc: pc + 1,
                            opcode: tail_op,
                        });
                    }
                    let target = (pc as isize + 2) + decode_sbx(jmp_ins);
                    jumps.push((pc, target));
                    pc += 1;
                }
                OP_CALL => {
                    check_reg(fn_id, pc, a)?;
                    check_reg(fn_id, pc, b)?;
                    if c >= num_funcs {
                        return Err(VerifyError::FunctionOutOfBounds {
                            fn_id,
                            pc,
                            callee: c,
                            len: num_funcs,
                        });
                    }
                    let callee = &module.functions[c];
                    let arity = callee.arity as usize;
                    if arity > 0 {
                        check_reg(fn_id, pc, b + arity - 1)?;
                        if b + arity > func.max_regs as usize {
                            return Err(VerifyError::RegisterOutOfBounds {
                                fn_id,
                                pc,
                                reg: b + arity - 1,
                                frame_limit: func.max_regs as usize,
                            });
                        }
                    }
                    if callee.max_regs as usize > REG_FRAME_GUARD {
                        return Err(VerifyError::RegisterOutOfBounds {
                            fn_id: c,
                            pc: 0,
                            reg: callee.max_regs as usize,
                            frame_limit: REG_FRAME_GUARD,
                        });
                    }
                }
                OP_HOST_CALL => {
                    check_reg(fn_id, pc, a)?;
                    let Some(arity) = host_fn_arity(c as u8) else {
                        return Err(VerifyError::InvalidHostFn {
                            fn_id,
                            pc,
                            host_fn: c,
                        });
                    };
                    if arity > 0 {
                        check_reg(fn_id, pc, b + arity - 1)?;
                    } else {
                        check_reg(fn_id, pc, b)?;
                    }
                }
                _ => {
                    return Err(VerifyError::InvalidOpcode {
                        fn_id,
                        pc,
                        opcode: op,
                    });
                }
            }
            pc += 1;
        }
        for (src_pc, target) in jumps {
            check_jump(fn_id, src_pc, target, code_len)?;
            let tgt = target as usize;
            if !is_start[tgt] {
                return Err(VerifyError::MisalignedJumpTarget {
                    fn_id,
                    pc: src_pc,
                    target: tgt,
                });
            }
        }
        if !matches!(last_op, OP_RET | OP_RET_VOID | OP_JMP) {
            return Err(VerifyError::MissingReturnTerminator { fn_id });
        }
    }
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
pub enum VmError {
    FunctionNotFound(String),
    DivisionByZero,
    IndexOutOfBounds,
    InvalidOpcode(u8),
    FuelExhausted,
    CallDepthExceeded,
    VerificationFailed(VerifyError),
}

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

pub struct Vm {
    module: CompiledModule,
    verification: Result<(), VerifyError>,
    regs: Vec<Value>,
    simd_regs: Vec<[f32; 4]>,
    frames: Vec<CallFrame>,
    pub heap: Heap,
    string_handles: Vec<Value>,
    gc_roots: Vec<Value>,
    last_return_root: Value,
    active_reg_top: usize,
    instruction_limit: u64,
    max_call_depth: usize,
    host_positions: HashMap<u64, [f32; 3]>,
    host_commands: Vec<HostCommand>,
    host_input_x: f32,
    host_input_y: f32,
    host_pressed_mask: u64,
    elapsed_secs: f32,
    rng_state: u64,
    host_rotations: HashMap<u64, [f32; 3]>,
    host_velocities: HashMap<u64, [f32; 3]>,
    host_char_flags: HashMap<u64, u8>,
    host_node_names: HashMap<String, u64>,
    host_node_parents: HashMap<u64, u64>,
    host_joysticks: HashMap<u64, [f32; 2]>,
    host_buttons: HashMap<u64, bool>,
    host_colliders: Vec<(u64, [f32; 3], [f32; 3])>,
    host_self_id: u64,
    host_scales: HashMap<u64, [f32; 3]>,
    host_vars: HashMap<String, f64>,
    host_button_clicked: HashMap<u64, bool>,
    nav_remaining_map: HashMap<u32, f32>,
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
        let verification = verify_module(&module);
        let mut heap = Heap::new();
        let string_handles = Self::alloc_module_strings(&mut heap, &module);
        Self {
            module,
            verification,
            regs: vec![Value::NIL; 4096],
            simd_regs: vec![[0.0; 4]; 4096],
            frames: vec![CallFrame::EMPTY; 256],
            heap,
            string_handles,
            gc_roots: Vec::new(),
            last_return_root: Value::NIL,
            active_reg_top: 0,
            instruction_limit: 1_000_000,
            max_call_depth: 256,
            host_positions: HashMap::new(),
            host_commands: Vec::new(),
            host_input_x: 0.0,
            host_input_y: 0.0,
            host_pressed_mask: 0,
            elapsed_secs: 0.0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            host_rotations: HashMap::new(),
            host_velocities: HashMap::new(),
            host_char_flags: HashMap::new(),
            host_node_names: HashMap::new(),
            host_node_parents: HashMap::new(),
            host_joysticks: HashMap::new(),
            host_buttons: HashMap::new(),
            host_colliders: Vec::new(),
            host_self_id: 0,
            host_scales: HashMap::new(),
            host_vars: HashMap::new(),
            host_button_clicked: HashMap::new(),
            nav_remaining_map: HashMap::new(),
        }
    }

    pub fn set_instruction_limit(&mut self, limit: u64) {
        self.instruction_limit = limit;
    }

    pub fn set_max_call_depth(&mut self, max_depth: usize) {
        self.max_call_depth = max_depth.clamp(1, 4096);
    }

    pub fn new_verified(module: CompiledModule) -> Result<Self, VerifyError> {
        verify_module(&module)?;
        Ok(Self::new(module))
    }

    /// Atomically verifies `new_module` before swapping bytecode and string roots.
    /// On verification failure, the previous verified module remains intact and callable.
    pub fn try_hot_reload(&mut self, mut new_module: CompiledModule) -> Result<(), VerifyError> {
        verify_module(&new_module)?;
        new_module.version = self.module.version + 1;
        self.string_handles = Self::alloc_module_strings(&mut self.heap, &new_module);
        self.module = new_module;
        self.verification = Ok(());
        Ok(())
    }

    pub fn hot_reload(&mut self, mut new_module: CompiledModule) {
        if let Err(err) = verify_module(&new_module) {
            self.verification = Err(err);
            return;
        }
        new_module.version = self.module.version + 1;
        self.string_handles = Self::alloc_module_strings(&mut self.heap, &new_module);
        self.module = new_module;
        self.verification = Ok(());
    }

    pub fn module_version(&self) -> u64 {
        self.module.version
    }

    pub fn gc_step(&mut self, budget: Duration) {
        let top = self.active_reg_top.min(self.regs.len());
        self.gc_roots.clear();
        self.gc_roots.extend_from_slice(&self.regs[..top]);
        self.gc_roots.extend_from_slice(&self.string_handles);
        if self.last_return_root.as_handle().is_some() {
            self.gc_roots.push(self.last_return_root);
        }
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

    pub fn set_host_button_clicked(&mut self, id: u64, clicked: bool) {
        self.host_button_clicked.insert(id, clicked);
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
        if !origin.iter().all(|v| v.is_finite())
            || !dir.iter().all(|v| v.is_finite())
            || !radius.is_finite()
            || !max_dist.is_finite()
            || max_dist <= 0.0
        {
            return None;
        }
        let dx = f64::from(dir[0]);
        let dy = f64::from(dir[1]);
        let dz = f64::from(dir[2]);
        let len_sq = dx * dx + dy * dy + dz * dz;
        if !len_sq.is_finite() || len_sq <= 0.0 {
            return None;
        }
        let len = len_sq.sqrt();
        let d = [dx / len, dy / len, dz / len];
        let o = [f64::from(origin[0]), f64::from(origin[1]), f64::from(origin[2])];
        let pad = f64::from(radius.max(0.0));
        let max_d = f64::from(max_dist);
        let mut best: Option<(u64, f32)> = None;
        for &(nid, bmin, bmax) in &self.host_colliders {
            if nid == self.host_self_id && self.host_self_id != 0 {
                continue;
            }
            if !bmin.iter().all(|v| v.is_finite()) || !bmax.iter().all(|v| v.is_finite()) {
                continue;
            }
            let min = [
                f64::from(bmin[0]) - pad,
                f64::from(bmin[1]) - pad,
                f64::from(bmin[2]) - pad,
            ];
            let max = [
                f64::from(bmax[0]) + pad,
                f64::from(bmax[1]) + pad,
                f64::from(bmax[2]) + pad,
            ];
            let mut tmin = 0.0_f64;
            let mut tmax = max_d;
            let mut hit = true;
            for axis in 0..3 {
                if d[axis].abs() < 1.0e-12 {
                    if o[axis] < min[axis] || o[axis] > max[axis] {
                        hit = false;
                        break;
                    }
                } else {
                    let inv = 1.0 / d[axis];
                    let mut t1 = (min[axis] - o[axis]) * inv;
                    let mut t2 = (max[axis] - o[axis]) * inv;
                    if !t1.is_finite() || !t2.is_finite() {
                        hit = false;
                        break;
                    }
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
            if hit && tmin.is_finite() && tmin >= 0.0 && tmin <= max_d {
                let t_f32 = tmin as f32;
                if best.map(|(_, bd)| t_f32 < bd).unwrap_or(true) {
                    best = Some((nid, t_f32));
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
        self.module.functions.get(id as usize).map(|f| f.arity)
    }

    pub fn call_id(&mut self, fn_id: u16, args: &[Value]) -> Result<Value, VmError> {
        if let Err(err) = &self.verification {
            return Err(VmError::VerificationFailed(err.clone()));
        }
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
        let res = self.run_loop(idx);
        self.active_reg_top = 0;
        self.last_return_root = match &res {
            Ok(v) if v.as_handle().is_some() => *v,
            _ => Value::NIL,
        };
        res
    }

    pub fn call(&mut self, fn_name: &str, args: &[Value]) -> Result<Value, VmError> {
        let fn_id = self
            .function_id(fn_name)
            .ok_or_else(|| VmError::FunctionNotFound(fn_name.to_string()))?;
        self.call_id(fn_id, args)
    }

    fn run_loop(&mut self, entry_fn_id: usize) -> Result<Value, VmError> {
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
        let mut code = unsafe { (*funcs.add(fn_id)).code.as_ptr() };

        loop {
            if fuel == 0 {
                self.active_reg_top = 0;
                return Err(VmError::FuelExhausted);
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
                        return Err(VmError::DivisionByZero);
                    }
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_div(rv));
                },
                OP_MOD_II => unsafe {
                    let lv = (*regs.add(base + b)).as_i32_unchecked();
                    let rv = (*regs.add(base + c)).as_i32_unchecked();
                    if rv == 0 {
                        return Err(VmError::DivisionByZero);
                    }
                    *regs.add(base + a) = Value::from_i32(lv.wrapping_rem(rv));
                },
                OP_NEG_I => unsafe {
                    let v = (*regs.add(base + b)).as_i32_unchecked();
                    *regs.add(base + a) = Value::from_i32(v.wrapping_neg());
                },
                OP_ADD_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(lv + rv);
                },
                OP_SUB_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(lv - rv);
                },
                OP_MUL_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
                    *regs.add(base + a) = Value::from_f64(lv * rv);
                },
                OP_DIV_FF => unsafe {
                    let lv = (*regs.add(base + b)).as_f64_unchecked();
                    let rv = (*regs.add(base + c)).as_f64_unchecked();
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
                        return Err(VmError::CallDepthExceeded);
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
                    // SAFETY: prev.ret_reg was verified against caller max_regs and self.regs is grown on OP_CALL.
                    unsafe {
                        *regs.add(prev.ret_reg) = Value::NIL;
                    }
                    fn_id = prev.fn_id;
                    base = prev.base;
                    pc = prev.pc;
                    let prev_max = unsafe { (*funcs.add(fn_id)).max_regs as usize };
                    self.active_reg_top = (base + prev_max).max(prev.ret_reg + 1);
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
                        .ok_or(VmError::IndexOutOfBounds)?;
                    let Some(ObjKind::List(items)) = self.heap.get(h) else {
                        return Err(VmError::IndexOutOfBounds);
                    };
                    unsafe {
                        *regs.add(base + a) = Value::from_i32(items.len() as i32);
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
                            let v = f64::from(f32_at(0));
                            let lo = f64::from(f32_at(1));
                            let hi = f64::from(f32_at(2));
                            let out = if !v.is_finite() || !lo.is_finite() || !hi.is_finite() {
                                f64::NAN
                            } else {
                                let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                                v.clamp(min_v, max_v)
                            };
                            *regs.add(base + a) = Value::from_f64(out);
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
                            let dist = self
                                .cast_aabb_query(origin, dir, 0.0, max_dist)
                                .map(|(_, d)| f64::from(d))
                                .unwrap_or(-1.0);
                            *regs.add(base + a) = Value::from_f64(dist);
                        }
                        x if x == HostFn::RaycastNode as u8 => {
                            let origin = [f32_at(0), f32_at(1), f32_at(2)];
                            let dir = [f32_at(3), f32_at(4), f32_at(5)];
                            let max_dist = f32_at(6);
                            let hit_id = self
                                .cast_aabb_query(origin, dir, 0.0, max_dist)
                                .map(|(nid, _)| nid.min(i32::MAX as u64) as i32)
                                .unwrap_or(0);
                            *regs.add(base + a) = Value::from_i32(hit_id);
                        }
                        x if x == HostFn::SpherecastDist as u8 => {
                            let origin = [f32_at(0), f32_at(1), f32_at(2)];
                            let dir = [f32_at(3), f32_at(4), f32_at(5)];
                            let radius = f32_at(6);
                            let max_dist = f32_at(7);
                            let dist = self
                                .cast_aabb_query(origin, dir, radius, max_dist)
                                .map(|(_, d)| f64::from(d))
                                .unwrap_or(-1.0);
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
                        _ => return Err(VmError::InvalidOpcode(OP_HOST_CALL)),
                    }
                },
                other => return Err(VmError::InvalidOpcode(other)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Vm;
    use crate::bytecode::{Op, decode_op};
    use crate::compiler::compile_source;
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
        vm.try_hot_reload(m2).unwrap();
        assert_eq!(vm.module_version(), 2);
        assert_eq!(vm.call("tick", &[]).unwrap().as_i32_unchecked(), 42);

        // Adversarial negative test: corrupt module must be rejected without clobbering v2.
        let mut corrupt = compile_source("act tick()\n    give 99\nend\n").unwrap();
        corrupt.functions[0].code.push(0xFF);
        assert!(vm.try_hot_reload(corrupt).is_err());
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
    fn bytecode_verifier_rejects_corrupted_modules_without_ub() {
        use crate::bytecode::{CompiledModule, FunctionProto, Op, encode_abc, encode_abx, encode_asbx};
        use super::{VerifyError, VmError, verify_module};

        let mut bad_jmp = CompiledModule {
            constants: Vec::new(),
            string_constants: Vec::new(),
            functions: vec![FunctionProto {
                name: "main".to_string(),
                arity: 0,
                max_regs: 4,
                code: vec![encode_asbx(Op::Jmp, 0, 42), encode_abc(Op::RetVoid, 0, 0, 0)],
            }],
            fn_lookup: [("main".to_string(), 0)].into_iter().collect(),
            version: 1,
        };
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::JumpTargetOutOfBounds { fn_id: 0, pc: 0, .. })
        ));
        let mut vm = Vm::new(bad_jmp.clone());
        assert!(matches!(
            vm.call("main", &[]),
            Err(VmError::VerificationFailed(VerifyError::JumpTargetOutOfBounds { .. }))
        ));

        bad_jmp.functions[0].code = vec![
            encode_abx(Op::LoadK, 0, 99),
            encode_abc(Op::RetVoid, 0, 0, 0),
        ];
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::ConstantOutOfBounds { index: 99, len: 0, .. })
        ));

        bad_jmp.functions[0].code = vec![
            encode_abc(Op::Call, 0, 1, 7),
            encode_abc(Op::RetVoid, 0, 0, 0),
        ];
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::FunctionOutOfBounds { callee: 7, len: 1, .. })
        ));

        bad_jmp.functions[0].code = vec![
            encode_abc(Op::Vec3Field, 0, 1, 9),
            encode_abc(Op::RetVoid, 0, 0, 0),
        ];
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::Vec3FieldOutOfBounds { field: 9, .. })
        ));

        bad_jmp.functions[0].code = vec![encode_abc(Op::LtJmpI, 0, 1, 0)];
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::TruncatedFusedJump { fn_id: 0, pc: 0 })
        ));

        bad_jmp.functions[0].code = vec![encode_abc(Op::LoadNil, 0, 0, 0)];
        assert!(matches!(
            verify_module(&bad_jmp),
            Err(VerifyError::MissingReturnTerminator { fn_id: 0 })
        ));
    }

    #[test]
    fn verify_rejects_jump_into_fused_tail_and_forged_constant_handle() {
        use super::*;
        use crate::bytecode::{FunctionProto, Op, encode_abc, encode_abx, encode_asbx};
        use crate::value::ObjHandle;

        let exploit_const = CompiledModule {
            constants: vec![],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "exploit_const".to_string(),
                arity: 0,
                max_regs: 2,
                code: vec![
                    encode_asbx(Op::Jmp, 0, 1),
                    encode_abc(Op::LtImmJmpI, 0, 1, 1),
                    encode_abx(Op::LoadK, 0, u16::MAX),
                    encode_abc(Op::RetVoid, 0, 0, 0),
                ],
            }],
            fn_lookup: HashMap::from([("exploit_const".to_string(), 0)]),
            version: 1,
        };
        assert!(verify_module(&exploit_const).is_err());

        let exploit_code = CompiledModule {
            constants: vec![],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "exploit_code".to_string(),
                arity: 0,
                max_regs: 2,
                code: vec![
                    encode_asbx(Op::Jmp, 0, 1),
                    encode_abc(Op::LtJmpI, 0, 1, 1),
                    encode_abc(Op::LtImmJmpI, 0, 1, 0),
                    encode_asbx(Op::Jmp, 0, 1000),
                    encode_abc(Op::RetVoid, 0, 0, 0),
                ],
            }],
            fn_lookup: HashMap::from([("exploit_code".to_string(), 0)]),
            version: 1,
        };
        assert!(verify_module(&exploit_code).is_err());

        let bad_tail = CompiledModule {
            constants: vec![],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "bad_tail".to_string(),
                arity: 0,
                max_regs: 2,
                code: vec![
                    encode_abc(Op::LtImmJmpI, 0, 1, 1),
                    encode_abx(Op::LoadK, 0, 0),
                    encode_abc(Op::RetVoid, 0, 0, 0),
                ],
            }],
            fn_lookup: HashMap::from([("bad_tail".to_string(), 0)]),
            version: 1,
        };
        assert!(matches!(
            verify_module(&bad_tail),
            Err(VerifyError::InvalidFusedJumpTail { fn_id: 0, pc: 1, .. })
        ));

        let bad_host = CompiledModule {
            constants: vec![],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "bad_host".to_string(),
                arity: 0,
                max_regs: 1,
                code: vec![
                    encode_abc(Op::HostCall, 0, 0, 91),
                    encode_abc(Op::RetVoid, 0, 0, 0),
                ],
            }],
            fn_lookup: HashMap::from([("bad_host".to_string(), 0)]),
            version: 1,
        };
        assert!(matches!(
            verify_module(&bad_host),
            Err(VerifyError::InvalidHostFn { fn_id: 0, pc: 0, host_fn: 91 })
        ));

        let forged = CompiledModule {
            constants: vec![Value::from_handle(ObjHandle { index: 0, generation: 1 })],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "forged".to_string(),
                arity: 0,
                max_regs: 1,
                code: vec![encode_abc(Op::RetVoid, 0, 0, 0)],
            }],
            fn_lookup: HashMap::from([("forged".to_string(), 0)]),
            version: 1,
        };
        assert!(matches!(
            verify_module(&forged),
            Err(VerifyError::ForgedConstantHandle { index: 0 })
        ));
    }

    #[test]
    fn math_clamp_nan_and_cast_aabb_nan_do_not_panic_or_false_hit() {
        use super::*;
        use crate::bytecode::{FunctionProto, Op, encode_abc, encode_abx};

        let module = CompiledModule {
            constants: vec![Value::from_f64(0.5), Value::from_f64(f64::NAN), Value::from_f64(1.0)],
            string_constants: vec![],
            functions: vec![FunctionProto {
                name: "clamp_nan".to_string(),
                arity: 0,
                max_regs: 4,
                code: vec![
                    encode_abx(Op::LoadK, 0, 0),
                    encode_abx(Op::LoadK, 1, 1),
                    encode_abx(Op::LoadK, 2, 2),
                    encode_abc(Op::HostCall, 3, 0, HostFn::MathClamp as u8),
                    encode_abc(Op::Ret, 3, 0, 0),
                ],
            }],
            fn_lookup: HashMap::from([("clamp_nan".to_string(), 0)]),
            version: 1,
        };
        let mut vm = Vm::new_verified(module).expect("verified");
        let res = vm.call("clamp_nan", &[]).expect("runs");
        assert!(res.as_f64_unchecked().is_nan());

        vm.set_host_colliders(vec![(42, [1.0, -1.0, -1.0], [3.0, 1.0, 1.0])]);
        assert!(vm.cast_aabb_query([0.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0], 0.0, 10.0).is_none());
        assert!(vm.cast_aabb_query([0.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], 0.0, 10.0).is_none());
        assert!(vm.cast_aabb_query([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], 0.0, 10.0).is_none());
        assert!(vm.cast_aabb_query([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], f32::NAN, 10.0).is_none());
        assert_eq!(
            vm.cast_aabb_query([0.0, 0.0, 0.0], [1.0e-7, 0.0, 0.0], 0.0, 10.0),
            Some((42, 1.0))
        );
    }

    #[test]
    fn wave05_op_call_arity_oob_rejected_and_ret_void_clears_ret_reg() {
        use crate::bytecode::{encode_abc, CompiledModule, FunctionProto, Op};
        use crate::vm::{verify_module, VerifyError};

        let bad_mod = CompiledModule {
            functions: vec![
                FunctionProto {
                    name: "caller".into(),
                    arity: 0,
                    max_regs: 2,
                    code: vec![
                        encode_abc(Op::Call, 0, 1, 1),
                        encode_abc(Op::RetVoid, 0, 0, 0),
                    ],
                },
                FunctionProto {
                    name: "callee".into(),
                    arity: 3,
                    max_regs: 3,
                    code: vec![encode_abc(Op::RetVoid, 0, 0, 0)],
                },
            ],
            constants: vec![],
            string_constants: vec![],
            fn_lookup: [("caller".into(), 0), ("callee".into(), 1)].into_iter().collect(),
            version: 1,
        };
        assert!(matches!(verify_module(&bad_mod), Err(VerifyError::RegisterOutOfBounds { .. })));

        let ok_mod = CompiledModule {
            functions: vec![
                FunctionProto {
                    name: "main".into(),
                    arity: 0,
                    max_regs: 2,
                    code: vec![
                        encode_abc(Op::LoadK, 0, 0, 0),
                        encode_abc(Op::Call, 0, 1, 1),
                        encode_abc(Op::Ret, 0, 0, 0),
                    ],
                },
                FunctionProto {
                    name: "void_fn".into(),
                    arity: 0,
                    max_regs: 1,
                    code: vec![encode_abc(Op::RetVoid, 0, 0, 0)],
                },
            ],
            constants: vec![Value::from_i32(42)],
            string_constants: vec![],
            fn_lookup: [("main".into(), 0), ("void_fn".into(), 1)].into_iter().collect(),
            version: 1,
        };
        let mut vm = Vm::new_verified(ok_mod).expect("ok_mod must verify");
        vm.set_max_call_depth(0);
        assert_eq!(vm.max_call_depth, 1);
        vm.set_max_call_depth(100_000);
        assert_eq!(vm.max_call_depth, 4096);
        let res = vm.call("main", &[]).expect("main must succeed");
        assert_eq!(res, Value::NIL, "OP_RET_VOID must clear caller ret_reg to NIL, got {res:?}");
        assert_eq!(vm.function_arity("missing_fn"), None);
    }
}
