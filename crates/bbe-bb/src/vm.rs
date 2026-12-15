use crate::bytecode::{
    CompiledModule, Op, decode_a, decode_b, decode_bx, decode_c, decode_op, decode_sbx,
};
use crate::heap::{Heap, ObjKind};
use crate::value::Value;
use std::time::Duration;

#[derive(Debug)]
pub enum VmError {
    FunctionNotFound(String),
    DivisionByZero,
    IndexOutOfBounds,
    InvalidOpcode(u8),
}

struct CallFrame {
    fn_id: usize,
    pc: usize,
    base: usize,
    ret_reg: usize,
}

pub struct Vm {
    module: CompiledModule,
    regs: Vec<Value>,
    simd_regs: Vec<[f32; 4]>,
    frames: Vec<CallFrame>,
    pub heap: Heap,
}

impl Vm {
    pub fn new(module: CompiledModule) -> Self {
        Self {
            module,
            regs: vec![Value::NIL; 4096],
            simd_regs: vec![[0.0; 4]; 4096],
            frames: Vec::with_capacity(128),
            heap: Heap::new(),
        }
    }

    pub fn hot_reload(&mut self, mut new_module: CompiledModule) {
        new_module.version = self.module.version + 1;
        self.module = new_module;
        self.frames.clear();
    }

    pub fn module_version(&self) -> u64 {
        self.module.version
    }

    pub fn gc_step(&mut self, budget: Duration) {
        self.heap.gc_step(&[], budget);
    }

    pub fn call(&mut self, fn_name: &str, args: &[Value]) -> Result<Value, VmError> {
        let &fn_id = self
            .module
            .fn_lookup
            .get(fn_name)
            .ok_or_else(|| VmError::FunctionNotFound(fn_name.to_string()))?;
        let proto = &self.module.functions[fn_id as usize];
        let needed = proto.max_regs as usize + 64;
        if self.regs.len() < needed {
            self.regs.resize(needed, Value::NIL);
            self.simd_regs.resize(needed, [0.0; 4]);
        }
        for (i, &arg) in args.iter().enumerate() {
            self.regs[i] = arg;
        }
        self.frames.clear();
        self.frames.push(CallFrame {
            fn_id: fn_id as usize,
            pc: 0,
            base: 0,
            ret_reg: 0,
        });
        self.run_loop()
    }

    fn run_loop(&mut self) -> Result<Value, VmError> {
        loop {
            let frame_idx = self.frames.len() - 1;
            let fn_id = self.frames[frame_idx].fn_id;
            let base = self.frames[frame_idx].base;
            let pc = self.frames[frame_idx].pc;
            let ins = self.module.functions[fn_id].code[pc];
            self.frames[frame_idx].pc = pc + 1;

            let op = decode_op(ins);
            let a = decode_a(ins);
            let b = decode_b(ins);
            let c = decode_c(ins);

            match op {
                x if x == Op::LoadNil as u8 => {
                    self.regs[base + a] = Value::NIL;
                }
                x if x == Op::LoadBool as u8 => {
                    self.regs[base + a] = Value::from_bool(b != 0);
                }
                x if x == Op::LoadI16 as u8 => {
                    let sbx = decode_sbx(ins) as i32;
                    self.regs[base + a] = Value::from_i32(sbx);
                }
                x if x == Op::LoadK as u8 => {
                    let bx = decode_bx(ins);
                    self.regs[base + a] = self.module.constants[bx];
                }
                x if x == Op::Move as u8 => {
                    self.regs[base + a] = self.regs[base + b];
                    self.simd_regs[base + a] = self.simd_regs[base + b];
                }
                x if x == Op::AddII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_i32(lv.wrapping_add(rv));
                }
                x if x == Op::SubII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_i32(lv.wrapping_sub(rv));
                }
                x if x == Op::MulII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_i32(lv.wrapping_mul(rv));
                }
                x if x == Op::DivII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    if rv == 0 {
                        return Err(VmError::DivisionByZero);
                    }
                    self.regs[base + a] = Value::from_i32(lv.wrapping_div(rv));
                }
                x if x == Op::ModII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    if rv == 0 {
                        return Err(VmError::DivisionByZero);
                    }
                    self.regs[base + a] = Value::from_i32(lv.wrapping_rem(rv));
                }
                x if x == Op::NegI as u8 => {
                    let v = self.regs[base + b].as_i32_unchecked();
                    self.regs[base + a] = Value::from_i32(v.wrapping_neg());
                }
                x if x == Op::AddFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(lv + rv);
                }
                x if x == Op::SubFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(lv - rv);
                }
                x if x == Op::MulFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(lv * rv);
                }
                x if x == Op::DivFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(lv / rv);
                }
                x if x == Op::NegF as u8 => {
                    let v = self.regs[base + b].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(-v);
                }
                x if x == Op::Not as u8 => {
                    let v = self.regs[base + b].as_bool_unchecked();
                    self.regs[base + a] = Value::from_bool(!v);
                }
                x if x == Op::EqII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_bool(lv == rv);
                }
                x if x == Op::LtII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_bool(lv < rv);
                }
                x if x == Op::LeII as u8 => {
                    let lv = self.regs[base + b].as_i32_unchecked();
                    let rv = self.regs[base + c].as_i32_unchecked();
                    self.regs[base + a] = Value::from_bool(lv <= rv);
                }
                x if x == Op::EqFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_bool(lv == rv);
                }
                x if x == Op::LtFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_bool(lv < rv);
                }
                x if x == Op::LeFF as u8 => {
                    let lv = self.regs[base + b].as_f64_unchecked();
                    let rv = self.regs[base + c].as_f64_unchecked();
                    self.regs[base + a] = Value::from_bool(lv <= rv);
                }
                x if x == Op::Jmp as u8 => {
                    let sbx = decode_sbx(ins);
                    self.frames[frame_idx].pc = (self.frames[frame_idx].pc as isize + sbx) as usize;
                }
                x if x == Op::JmpIfFalse as u8 => {
                    let cond = self.regs[base + a].as_bool_unchecked();
                    if !cond {
                        let sbx = decode_sbx(ins);
                        self.frames[frame_idx].pc =
                            (self.frames[frame_idx].pc as isize + sbx) as usize;
                    }
                }
                x if x == Op::ForStepI as u8 => {
                    let cur = self.regs[base + a].as_i32_unchecked();
                    self.regs[base + a] = Value::from_i32(cur.wrapping_add(1));
                    let sbx = decode_sbx(ins);
                    self.frames[frame_idx].pc = (self.frames[frame_idx].pc as isize + sbx) as usize;
                }
                x if x == Op::Call as u8 => {
                    let new_base = base + b;
                    let callee_id = c;
                    let max_r = self.module.functions[callee_id].max_regs as usize;
                    if new_base + max_r + 16 > self.regs.len() {
                        self.regs.resize(new_base + max_r + 64, Value::NIL);
                        self.simd_regs.resize(new_base + max_r + 64, [0.0; 4]);
                    }
                    self.frames.push(CallFrame {
                        fn_id: callee_id,
                        pc: 0,
                        base: new_base,
                        ret_reg: base + a,
                    });
                }
                x if x == Op::Ret as u8 => {
                    let ret_val = self.regs[base + a];
                    let ret_simd = self.simd_regs[base + a];
                    let finished = self.frames.pop().unwrap();
                    if self.frames.is_empty() {
                        return Ok(ret_val);
                    }
                    self.regs[finished.ret_reg] = ret_val;
                    self.simd_regs[finished.ret_reg] = ret_simd;
                }
                x if x == Op::RetVoid as u8 => {
                    self.frames.pop();
                    if self.frames.is_empty() {
                        return Ok(Value::NIL);
                    }
                }
                x if x == Op::NewList as u8 => {
                    let items = self.regs[base + b..base + b + c].to_vec();
                    let h = self.heap.alloc_list(items);
                    self.regs[base + a] = Value::from_handle(h);
                }
                x if x == Op::ListGet as u8 => {
                    let h = self.regs[base + b].as_handle().unwrap();
                    let idx = self.regs[base + c].as_i32_unchecked() as usize;
                    let Some(ObjKind::List(items)) = self.heap.get(h) else {
                        return Err(VmError::IndexOutOfBounds);
                    };
                    let val = *items.get(idx).ok_or(VmError::IndexOutOfBounds)?;
                    self.regs[base + a] = val;
                }
                x if x == Op::ListSet as u8 => {
                    let h = self.regs[base + a].as_handle().unwrap();
                    let idx = self.regs[base + b].as_i32_unchecked() as usize;
                    let val = self.regs[base + c];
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
                x if x == Op::ListLen as u8 => {
                    let h = self.regs[base + b].as_handle().unwrap();
                    let Some(ObjKind::List(items)) = self.heap.get(h) else {
                        return Err(VmError::IndexOutOfBounds);
                    };
                    self.regs[base + a] = Value::from_i32(items.len() as i32);
                }
                x if x == Op::Vec3New as u8 => {
                    let vx = self.regs[base + b].as_f64_unchecked() as f32;
                    let vy = self.regs[base + b + 1].as_f64_unchecked() as f32;
                    let vz = self.regs[base + b + 2].as_f64_unchecked() as f32;
                    self.simd_regs[base + a] = [vx, vy, vz, 0.0];
                }
                x if x == Op::Vec3Add as u8 => {
                    let l = self.simd_regs[base + b];
                    let r = self.simd_regs[base + c];
                    self.simd_regs[base + a] = [l[0] + r[0], l[1] + r[1], l[2] + r[2], 0.0];
                }
                x if x == Op::Vec3Sub as u8 => {
                    let l = self.simd_regs[base + b];
                    let r = self.simd_regs[base + c];
                    self.simd_regs[base + a] = [l[0] - r[0], l[1] - r[1], l[2] - r[2], 0.0];
                }
                x if x == Op::Vec3MulS as u8 => {
                    let l = self.simd_regs[base + b];
                    let s = self.regs[base + c].as_f64_unchecked() as f32;
                    self.simd_regs[base + a] = [l[0] * s, l[1] * s, l[2] * s, 0.0];
                }
                x if x == Op::Vec3Dot as u8 => {
                    let l = self.simd_regs[base + b];
                    let r = self.simd_regs[base + c];
                    let dot = (l[0] * r[0] + l[1] * r[1] + l[2] * r[2]) as f64;
                    self.regs[base + a] = Value::from_f64(dot);
                }
                x if x == Op::Vec3Field as u8 => {
                    let v = self.simd_regs[base + b][c];
                    self.regs[base + a] = Value::from_f64(v as f64);
                }
                x if x == Op::BuiltinSqrt as u8 => {
                    let v = self.regs[base + b].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(v.sqrt());
                }
                x if x == Op::BuiltinAbs as u8 => {
                    let v = self.regs[base + b].as_f64_unchecked();
                    self.regs[base + a] = Value::from_f64(v.abs());
                }
                other => return Err(VmError::InvalidOpcode(other)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Vm;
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
        let v1 = "fn tick()->i32{return 1}";
        let formatted = format_source(v1).unwrap();
        assert!(formatted.contains("fn tick() -> i32"));
        assert_eq!(format_source(&formatted).unwrap(), formatted);

        let m1 = compile_source(v1).unwrap();
        let mut vm = Vm::new(m1);
        assert_eq!(vm.call("tick", &[]).unwrap().as_i32_unchecked(), 1);

        let v2 = "fn tick() -> i32 {\n    return 42\n}\n";
        let m2 = compile_source(v2).unwrap();
        vm.hot_reload(m2);
        assert_eq!(vm.module_version(), 2);
        assert_eq!(vm.call("tick", &[]).unwrap().as_i32_unchecked(), 42);
    }
}
