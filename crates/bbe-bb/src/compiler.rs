use crate::ast::{BinOp, Expr, ExprKind, FnDecl, Item, Program, Stmt, StmtKind, UnaryOp};
use crate::bytecode::{CompiledModule, FunctionProto, Op, encode_abc, encode_abx, encode_asbx};
use crate::lexer::lex;
use crate::parser::parse;
use crate::span::Diagnostic;
use crate::typeck::{Ty, TypedInfo, check};
use crate::value::Value;
use std::collections::HashMap;

pub fn compile_source(src: &str) -> Result<CompiledModule, Vec<Diagnostic>> {
    let tokens = lex(src);
    let program = parse(src, &tokens)?;
    let typed = check(&program)?;
    Ok(compile_program(&program, &typed))
}

fn compile_program(program: &Program, typed: &TypedInfo) -> CompiledModule {
    let mut constants = Vec::new();
    let mut string_constants = Vec::new();
    let mut fn_lookup = HashMap::new();
    let mut fn_decls = Vec::new();

    for item in &program.items {
        if let Item::Fn(f) = item {
            let id = fn_decls.len() as u16;
            fn_lookup.insert(f.name.clone(), id);
            fn_decls.push(f);
        }
    }

    let mut functions = Vec::with_capacity(fn_decls.len());
    for f in fn_decls {
        let mut fc = FnCompiler {
            typed,
            constants: &mut constants,
            string_constants: &mut string_constants,
            fn_lookup: &fn_lookup,
            code: Vec::new(),
            scopes: vec![HashMap::new()],
            next_reg: 0,
            max_reg: 0,
        };
        fc.compile_fn(f);
        functions.push(FunctionProto {
            name: f.name.clone(),
            arity: f.params.len() as u8,
            max_regs: fc.max_reg.max(f.params.len() as u8 + 1),
            code: fc.code,
        });
    }

    CompiledModule {
        constants,
        string_constants,
        functions,
        fn_lookup,
        version: 1,
    }
}

struct FnCompiler<'a> {
    typed: &'a TypedInfo,
    constants: &'a mut Vec<Value>,
    string_constants: &'a mut Vec<String>,
    fn_lookup: &'a HashMap<String, u16>,
    code: Vec<u32>,
    scopes: Vec<HashMap<String, u8>>,
    next_reg: u8,
    max_reg: u8,
}

impl<'a> FnCompiler<'a> {
    fn alloc_reg(&mut self) -> u8 {
        let r = self.next_reg;
        self.next_reg = self.next_reg.checked_add(1).expect("register overflow");
        if self.next_reg > self.max_reg {
            self.max_reg = self.next_reg;
        }
        r
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, reg: u8) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name, reg);
        }
    }

    fn lookup(&self, name: &str) -> Option<u8> {
        for s in self.scopes.iter().rev() {
            if let Some(&r) = s.get(name) {
                return Some(r);
            }
        }
        None
    }

    fn add_const(&mut self, v: Value) -> u16 {
        if let Some(pos) = self.constants.iter().position(|&c| c == v) {
            return pos as u16;
        }
        let idx = self.constants.len() as u16;
        self.constants.push(v);
        idx
    }

    fn expr_ty(&self, expr: &Expr) -> &Ty {
        self.typed
            .expr_types
            .get(&(expr.span.start, expr.span.end))
            .expect("missing typed expr")
    }

    fn compile_fn(&mut self, f: &FnDecl) {
        for p in &f.params {
            let r = self.alloc_reg();
            self.define(p.name.clone(), r);
        }
        for stmt in &f.body {
            self.compile_stmt(stmt);
        }
        self.code.push(encode_abc(Op::RetVoid, 0, 0, 0));
    }

    fn compile_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let { name, init, .. } => {
                let dst = self.alloc_reg();
                self.compile_expr_into(init, dst);
                self.define(name.clone(), dst);
            }
            StmtKind::Assign { target, value } => match &target.kind {
                ExprKind::Ident(name) => {
                    let dst = self.lookup(name).unwrap();
                    self.compile_expr_into(value, dst);
                }
                ExprKind::Index { object, index } => {
                    let saved = self.next_reg;
                    let obj_r = self.compile_expr_temp(object);
                    let idx_r = self.compile_expr_temp(index);
                    let val_r = self.compile_expr_temp(value);
                    self.code.push(encode_abc(Op::ListSet, obj_r, idx_r, val_r));
                    self.next_reg = saved;
                }
                _ => unreachable!(),
            },
            StmtKind::If {
                cond,
                then_block,
                else_block,
            } => {
                let saved = self.next_reg;
                let cond_r = self.compile_expr_temp(cond);
                let jmp_false_idx = self.code.len();
                self.code.push(0);
                self.next_reg = saved;

                self.push_scope();
                for s in then_block {
                    self.compile_stmt(s);
                }
                self.pop_scope();

                if let Some(eb) = else_block {
                    let jmp_end_idx = self.code.len();
                    self.code.push(0);
                    let else_offset = (self.code.len() as isize - jmp_false_idx as isize - 1) as i16;
                    self.code[jmp_false_idx] = encode_asbx(Op::JmpIfFalse, cond_r, else_offset);

                    self.push_scope();
                    for s in eb {
                        self.compile_stmt(s);
                    }
                    self.pop_scope();

                    let end_offset = (self.code.len() as isize - jmp_end_idx as isize - 1) as i16;
                    self.code[jmp_end_idx] = encode_asbx(Op::Jmp, 0, end_offset);
                } else {
                    let end_offset = (self.code.len() as isize - jmp_false_idx as isize - 1) as i16;
                    self.code[jmp_false_idx] = encode_asbx(Op::JmpIfFalse, cond_r, end_offset);
                }
            }
            StmtKind::While { cond, body } => {
                let loop_start = self.code.len();
                let saved = self.next_reg;
                let cond_r = self.compile_expr_temp(cond);
                let jmp_exit = self.code.len();
                self.code.push(0);
                self.next_reg = saved;

                self.push_scope();
                for s in body {
                    self.compile_stmt(s);
                }
                self.pop_scope();

                let back_offset = (loop_start as isize - self.code.len() as isize - 1) as i16;
                self.code.push(encode_asbx(Op::Jmp, 0, back_offset));
                let exit_offset = (self.code.len() as isize - jmp_exit as isize - 1) as i16;
                self.code[jmp_exit] = encode_asbx(Op::JmpIfFalse, cond_r, exit_offset);
            }
            StmtKind::ForRange {
                var,
                start,
                end,
                body,
            } => {
                let idx_r = self.alloc_reg();
                let limit_r = self.alloc_reg();
                self.compile_expr_into(start, idx_r);
                self.compile_expr_into(end, limit_r);

                let loop_check = self.code.len();
                let cmp_r = self.alloc_reg();
                self.code.push(encode_abc(Op::LtII, cmp_r, idx_r, limit_r));
                let jmp_exit = self.code.len();
                self.code.push(0);
                self.next_reg -= 1;

                self.push_scope();
                self.define(var.clone(), idx_r);
                for s in body {
                    self.compile_stmt(s);
                }
                self.pop_scope();

                let back_offset = (loop_check as isize - self.code.len() as isize - 1) as i16;
                self.code
                    .push(encode_asbx(Op::ForStepI, idx_r, back_offset));
                let exit_offset = (self.code.len() as isize - jmp_exit as isize - 1) as i16;
                self.code[jmp_exit] = encode_asbx(Op::JmpIfFalse, cmp_r, exit_offset);
            }
            StmtKind::Return(opt) => {
                if let Some(e) = opt {
                    let saved = self.next_reg;
                    let r = self.compile_expr_temp(e);
                    self.code.push(encode_abc(Op::Ret, r, 0, 0));
                    self.next_reg = saved;
                } else {
                    self.code.push(encode_abc(Op::RetVoid, 0, 0, 0));
                }
            }
            StmtKind::Expr(e) => {
                let saved = self.next_reg;
                let _ = self.compile_expr_temp(e);
                self.next_reg = saved;
            }
        }
    }

    fn compile_expr_temp(&mut self, expr: &Expr) -> u8 {
        if let ExprKind::Ident(name) = &expr.kind {
            if let Some(r) = self.lookup(name) {
                return r;
            }
        }
        let dst = self.alloc_reg();
        self.compile_expr_into(expr, dst);
        dst
    }

    fn compile_expr_into(&mut self, expr: &Expr, dst: u8) {
        match &expr.kind {
            ExprKind::Int(v) => {
                if let Ok(imm) = i16::try_from(*v) {
                    self.code.push(encode_asbx(Op::LoadI16, dst, imm));
                } else {
                    let k = self.add_const(Value::from_i32(*v));
                    self.code.push(encode_abx(Op::LoadK, dst, k));
                }
            }
            ExprKind::Float(v) => {
                let k = self.add_const(Value::from_f64(*v));
                self.code.push(encode_abx(Op::LoadK, dst, k));
            }
            ExprKind::Bool(b) => {
                self.code
                    .push(encode_abc(Op::LoadBool, dst, u8::from(*b), 0));
            }
            ExprKind::Nil => {
                self.code.push(encode_abc(Op::LoadNil, dst, 0, 0));
            }
            ExprKind::Str(s) => {
                let idx = self.string_constants.len() as u16;
                self.string_constants.push(s.clone());
                self.code.push(encode_abx(Op::LoadK, dst, idx));
            }
            ExprKind::Ident(name) => {
                let src = self.lookup(name).unwrap();
                if src != dst {
                    self.code.push(encode_abc(Op::Move, dst, src, 0));
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let saved = self.next_reg;
                let r = self.compile_expr_temp(inner);
                let ty = self.expr_ty(inner);
                let opcode = match (op, ty) {
                    (UnaryOp::Neg, Ty::I32) => Op::NegI,
                    (UnaryOp::Neg, Ty::F64) => Op::NegF,
                    (UnaryOp::Not, Ty::Bool) => Op::Not,
                    _ => unreachable!(),
                };
                self.code.push(encode_abc(opcode, dst, r, 0));
                self.next_reg = saved;
            }
            ExprKind::Binary { op, left, right } => {
                let saved = self.next_reg;
                let lt = self.expr_ty(left).clone();
                let rt = self.expr_ty(right).clone();
                let lr = self.compile_expr_temp(left);
                let rr = self.compile_expr_temp(right);
                match (op, &lt, &rt) {
                    (BinOp::Add, Ty::Vec3, Ty::Vec3) => {
                        self.code.push(encode_abc(Op::Vec3Add, dst, lr, rr));
                    }
                    (BinOp::Sub, Ty::Vec3, Ty::Vec3) => {
                        self.code.push(encode_abc(Op::Vec3Sub, dst, lr, rr));
                    }
                    (BinOp::Mul, Ty::Vec3, Ty::F64) => {
                        self.code.push(encode_abc(Op::Vec3MulS, dst, lr, rr));
                    }
                    (BinOp::Gt, Ty::I32, Ty::I32) => {
                        self.code.push(encode_abc(Op::LtII, dst, rr, lr));
                    }
                    (BinOp::Ge, Ty::I32, Ty::I32) => {
                        self.code.push(encode_abc(Op::LeII, dst, rr, lr));
                    }
                    (BinOp::Gt, Ty::F64, Ty::F64) => {
                        self.code.push(encode_abc(Op::LtFF, dst, rr, lr));
                    }
                    (BinOp::Ge, Ty::F64, Ty::F64) => {
                        self.code.push(encode_abc(Op::LeFF, dst, rr, lr));
                    }
                    (BinOp::Neq, Ty::I32, Ty::I32) => {
                        self.code.push(encode_abc(Op::EqII, dst, lr, rr));
                        self.code.push(encode_abc(Op::Not, dst, dst, 0));
                    }
                    (BinOp::Neq, Ty::F64, Ty::F64) => {
                        self.code.push(encode_abc(Op::EqFF, dst, lr, rr));
                        self.code.push(encode_abc(Op::Not, dst, dst, 0));
                    }
                    (BinOp::And, Ty::Bool, Ty::Bool) => {
                        self.code.push(encode_abc(Op::MulII, dst, lr, rr));
                    }
                    (BinOp::Or, Ty::Bool, Ty::Bool) => {
                        self.code.push(encode_abc(Op::AddII, dst, lr, rr));
                    }
                    _ => {
                        let opcode = match (op, &lt) {
                            (BinOp::Add, Ty::I32) => Op::AddII,
                            (BinOp::Sub, Ty::I32) => Op::SubII,
                            (BinOp::Mul, Ty::I32) => Op::MulII,
                            (BinOp::Div, Ty::I32) => Op::DivII,
                            (BinOp::Mod, Ty::I32) => Op::ModII,
                            (BinOp::Eq, Ty::I32) => Op::EqII,
                            (BinOp::Lt, Ty::I32) => Op::LtII,
                            (BinOp::Le, Ty::I32) => Op::LeII,
                            (BinOp::Add, Ty::F64) => Op::AddFF,
                            (BinOp::Sub, Ty::F64) => Op::SubFF,
                            (BinOp::Mul, Ty::F64) => Op::MulFF,
                            (BinOp::Div, Ty::F64) => Op::DivFF,
                            (BinOp::Eq, Ty::F64) => Op::EqFF,
                            (BinOp::Lt, Ty::F64) => Op::LtFF,
                            (BinOp::Le, Ty::F64) => Op::LeFF,
                            _ => unreachable!(),
                        };
                        self.code.push(encode_abc(opcode, dst, lr, rr));
                    }
                }
                self.next_reg = saved;
            }
            ExprKind::Call { callee, args } => {
                let ExprKind::Ident(name) = &callee.kind else {
                    unreachable!();
                };
                let saved = self.next_reg;
                match name.as_str() {
                    "sqrt" => {
                        let a = self.compile_expr_temp(&args[0]);
                        self.code.push(encode_abc(Op::BuiltinSqrt, dst, a, 0));
                    }
                    "abs" => {
                        let a = self.compile_expr_temp(&args[0]);
                        self.code.push(encode_abc(Op::BuiltinAbs, dst, a, 0));
                    }
                    "vec3_dot" => {
                        let a = self.compile_expr_temp(&args[0]);
                        let b = self.compile_expr_temp(&args[1]);
                        self.code.push(encode_abc(Op::Vec3Dot, dst, a, b));
                    }
                    "list_len" => {
                        let a = self.compile_expr_temp(&args[0]);
                        self.code.push(encode_abc(Op::ListLen, dst, a, 0));
                    }
                    _ => {
                        let fn_id = *self.fn_lookup.get(name).unwrap();
                        let base = self.next_reg;
                        for a in args {
                            let r = self.alloc_reg();
                            self.compile_expr_into(a, r);
                        }
                        self.code.push(encode_abc(Op::Call, dst, base, fn_id as u8));
                    }
                }
                self.next_reg = saved;
            }
            ExprKind::ListLit(items) => {
                let saved = self.next_reg;
                let base = self.next_reg;
                for item in items {
                    let r = self.alloc_reg();
                    self.compile_expr_into(item, r);
                }
                self.code
                    .push(encode_abc(Op::NewList, dst, base, items.len() as u8));
                self.next_reg = saved;
            }
            ExprKind::Index { object, index } => {
                let saved = self.next_reg;
                let obj_r = self.compile_expr_temp(object);
                let idx_r = self.compile_expr_temp(index);
                self.code.push(encode_abc(Op::ListGet, dst, obj_r, idx_r));
                self.next_reg = saved;
            }
            ExprKind::Vec3Lit { x, y, z } => {
                let saved = self.next_reg;
                let base = self.alloc_reg();
                let ry = self.alloc_reg();
                let rz = self.alloc_reg();
                self.compile_expr_into(x, base);
                self.compile_expr_into(y, ry);
                self.compile_expr_into(z, rz);
                self.code.push(encode_abc(Op::Vec3New, dst, base, 0));
                self.next_reg = saved;
            }
            ExprKind::Field { object, field } => {
                let saved = self.next_reg;
                let obj_r = self.compile_expr_temp(object);
                let idx = match field.as_str() {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => unreachable!(),
                };
                self.code.push(encode_abc(Op::Vec3Field, dst, obj_r, idx));
                self.next_reg = saved;
            }
        }
    }
}
