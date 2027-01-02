use crate::bytecode::StdFn;
use crate::ast::{BinOp, Expr, ExprKind, FnDecl, Item, Program, Stmt, StmtKind, UnaryOp};
use crate::bytecode::{
    CompiledModule, FunctionProto, GlobalSlot, HostFn, Op, StructProto, encode_abc, encode_abx,
    encode_asbx,
};
use crate::lexer::lex;
use crate::parser::parse;
use crate::span::{Diagnostic, Span};
use crate::typeck::{Ty, TypedInfo, check};
use crate::value::Value;
use std::collections::HashMap;

fn compute_line_starts(src: &str) -> Vec<u32> {
    let mut starts = vec![0u32];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            starts.push((i + 1) as u32);
        }
    }
    starts
}

fn line_for_offset(line_starts: &[u32], offset: u32) -> u32 {
    match line_starts.binary_search(&offset) {
        Ok(idx) => (idx + 1) as u32,
        Err(idx) => idx.max(1) as u32,
    }
}

pub fn compile_source(src: &str) -> Result<CompiledModule, Vec<Diagnostic>> {
    compile_source_named(src, "<script>")
}

pub fn compile_source_named(src: &str, source_name: &str) -> Result<CompiledModule, Vec<Diagnostic>> {
    let tokens = lex(src);
    let program = parse(src, &tokens)?;
    let typed = check(&program)?;
    let line_starts = compute_line_starts(src);
    let mut module = compile_program(&program, &typed, &line_starts)?;
    module.source_name = source_name.to_string();
    Ok(module)
}

fn compile_program(
    program: &Program,
    typed: &TypedInfo,
    line_starts: &[u32],
) -> Result<CompiledModule, Vec<Diagnostic>> {
    let mut constants = Vec::new();
    let mut string_constants = Vec::new();
    let mut fn_lookup = HashMap::new();
    let mut fn_decls = Vec::new();
    let mut globals = Vec::new();
    let mut global_lookup = HashMap::new();
    let mut structs = Vec::new();
    let mut struct_lookup = HashMap::new();
    let mut global_inits = Vec::new();

    for item in &program.items {
        match item {
            Item::Fn(f) => {
                let id = u16::try_from(fn_decls.len())
                    .map_err(|_| vec![Diagnostic::error(f.span, "too many functions in module")])?;
                fn_lookup.insert(f.name.clone(), id);
                fn_decls.push(f);
            }
            Item::Struct(s) => {
                let id = u16::try_from(structs.len())
                    .map_err(|_| vec![Diagnostic::error(s.span, "too many shapes in module")])?;
                struct_lookup.insert(s.name.clone(), id);
                structs.push(StructProto {
                    name: s.name.clone(),
                    fields: Vec::new(),
                    parent: None,
                    methods: HashMap::new(),
                });
            }
            Item::Global(g) => {
                let idx = u16::try_from(globals.len())
                    .map_err(|_| vec![Diagnostic::error(g.span, "too many globals in module")])?;
                global_lookup.insert(g.name.clone(), idx);
                globals.push(GlobalSlot {
                    name: g.name.clone(),
                    mutable: g.mutable,
                    exported: g.exported,
                });
                global_inits.push((idx, g.init.clone(), g.span));
            }
            Item::Enum(e) => {
                for (variant, value) in &e.variants {
                    for key in [variant.clone(), format!("{}.{}", e.name, variant)] {
                        if global_lookup.contains_key(&key) {
                            continue;
                        }
                        let idx = u16::try_from(globals.len()).map_err(|_| {
                            vec![Diagnostic::error(e.span, "too many globals in module")]
                        })?;
                        global_lookup.insert(key.clone(), idx);
                        globals.push(GlobalSlot {
                            name: key,
                            mutable: false,
                            exported: false,
                        });
                        global_inits.push((
                            idx,
                            crate::ast::Expr {
                                kind: crate::ast::ExprKind::Int(*value),
                                span: e.span,
                            },
                            e.span,
                        ));
                    }
                }
            }
        }
    }

    for _ in 0..program.items.len().saturating_add(1) {
        for item in &program.items {
            if let Item::Struct(s) = item {
                let id = *struct_lookup.get(&s.name).unwrap();
                let parent = s
                    .parent
                    .as_ref()
                    .and_then(|p| struct_lookup.get(p).copied());
                if s.parent.is_some() && parent.is_none() {
                    return Err(vec![Diagnostic::error(
                        s.span,
                        format!("unknown parent shape `{}`", s.parent.as_deref().unwrap_or("")),
                    )]);
                }
                let mut fields = Vec::new();
                if let Some(pid) = parent {
                    fields.extend(structs[pid as usize].fields.clone());
                }
                for f in &s.fields {
                    if let Some(pos) = fields.iter().position(|n| n == &f.name) {
                        fields[pos] = f.name.clone();
                    } else {
                        fields.push(f.name.clone());
                    }
                }
                structs[id as usize].fields = fields;
                structs[id as usize].parent = parent;
            }
        }
    }

    let mut method_decls = Vec::new();
    for item in &program.items {
        if let Item::Struct(s) = item {
            for m in &s.methods {
                let mut method = m.clone();
                method.params.insert(
                    0,
                    crate::ast::Param {
                        name: "self".into(),
                        ty: crate::ast::TypeAnn::Named(s.name.clone()),
                        span: m.span,
                    },
                );
                method.name = format!("{}.{}", s.name, m.name);
                let id = u16::try_from(fn_decls.len() + method_decls.len()).map_err(|_| {
                    vec![Diagnostic::error(m.span, "too many functions in module")]
                })?;
                fn_lookup.insert(method.name.clone(), id);
                if let Some(sid) = struct_lookup.get(&s.name) {
                    structs[*sid as usize].methods.insert(m.name.clone(), id);
                }
                method_decls.push(method);
            }
        }
    }
    for item in &program.items {
        if let Item::Struct(s) = item {
            let sid = *struct_lookup.get(&s.name).unwrap();
            let mut visited = vec![false; structs.len()];
            visited[sid as usize] = true;
            let mut cursor = structs[sid as usize].parent;
            while let Some(pid) = cursor {
                if (pid as usize) >= structs.len() || visited[pid as usize] {
                    return Err(vec![Diagnostic::error(
                        s.span,
                        format!("cyclic inheritance detected for shape '{}'", s.name),
                    )]);
                }
                visited[pid as usize] = true;
                let inherited: Vec<(String, u16)> = structs[pid as usize]
                    .methods
                    .iter()
                    .map(|(k, v)| (k.clone(), *v))
                    .collect();
                for (name, fid) in inherited {
                    structs[sid as usize].methods.entry(name).or_insert(fid);
                }
                cursor = structs[pid as usize].parent;
            }
        }
    }

    let init_id = u16::try_from(fn_decls.len() + method_decls.len())
        .map_err(|_| vec![Diagnostic::error(Span::new(0, 0), "too many functions in module")])?;
    fn_lookup.insert("__bb_init_globals".into(), init_id);

    let mut functions = Vec::with_capacity(fn_decls.len() + 1);
    for f in fn_decls {
        let mut fc = FnCompiler {
            typed,
            constants: &mut constants,
            string_constants: &mut string_constants,
            fn_lookup: &fn_lookup,
            global_lookup: &global_lookup,
            struct_lookup: &struct_lookup,
            structs: &structs,
            line_starts,
            code: Vec::new(),
            lines: Vec::new(),
            scopes: vec![HashMap::new()],
            next_reg: 0,
            max_reg: 0,
            current_shape: None,
            loop_stack: Vec::new(),
        };
        fc.compile_fn(f).map_err(|d| vec![d])?;
        let arity = u8::try_from(f.params.len())
            .map_err(|_| vec![Diagnostic::error(f.span, "too many function parameters")])?;
        let min_regs = arity.checked_add(1).ok_or_else(|| {
            vec![Diagnostic::error(
                f.span,
                "function register count overflow",
            )]
        })?;
        fc.sync_lines(f.span);
        functions.push(FunctionProto {
            name: f.name.clone(),
            arity,
            max_regs: fc.max_reg.max(min_regs),
            code: fc.code,
            lines: fc.lines,
        });
    }
    for f in &method_decls {
        let mut fc = FnCompiler {
            typed,
            constants: &mut constants,
            string_constants: &mut string_constants,
            fn_lookup: &fn_lookup,
            global_lookup: &global_lookup,
            struct_lookup: &struct_lookup,
            structs: &structs,
            line_starts,
            code: Vec::new(),
            lines: Vec::new(),
            scopes: vec![HashMap::new()],
            next_reg: 0,
            max_reg: 0,
            current_shape: f.name.split('.').next().map(|s| s.to_string()),
            loop_stack: Vec::new(),
        };
        fc.compile_fn(f).map_err(|d| vec![d])?;
        let arity = u8::try_from(f.params.len())
            .map_err(|_| vec![Diagnostic::error(f.span, "too many function parameters")])?;
        fc.sync_lines(f.span);
        functions.push(FunctionProto {
            name: f.name.clone(),
            arity,
            max_regs: fc.max_reg.max(arity.saturating_add(1)),
            code: fc.code,
            lines: fc.lines,
        });
    }

    let mut init_fc = FnCompiler {
        typed,
        constants: &mut constants,
        string_constants: &mut string_constants,
        fn_lookup: &fn_lookup,
        global_lookup: &global_lookup,
        struct_lookup: &struct_lookup,
        structs: &structs,
        line_starts,
        code: Vec::new(),
        lines: Vec::new(),
        scopes: vec![HashMap::new()],
        next_reg: 0,
        max_reg: 0,
        current_shape: None,
            loop_stack: Vec::new(),
    };
    for (idx, init, span) in &global_inits {
        let dst = init_fc.alloc_reg(*span).map_err(|d| vec![d])?;
        init_fc.compile_expr_into(init, dst).map_err(|d| vec![d])?;
        init_fc
            .code
            .push(encode_abx(Op::StoreGlobal, dst, *idx));
        init_fc.sync_lines(*span);
        init_fc.next_reg = 0;
    }
    init_fc.code.push(encode_abc(Op::RetVoid, 0, 0, 0));
    init_fc.sync_lines(Span::new(0, 0));
    functions.push(FunctionProto {
        name: "__bb_init_globals".into(),
        arity: 0,
        max_regs: init_fc.max_reg.max(1),
        code: init_fc.code,
        lines: init_fc.lines,
    });

    Ok(CompiledModule {
        constants,
        string_constants,
        functions,
        fn_lookup,
        globals,
        structs,
        source_name: "<script>".into(),
        version: 1,
    })
}

struct FnCompiler<'a> {
    typed: &'a TypedInfo,
    constants: &'a mut Vec<Value>,
    string_constants: &'a mut Vec<String>,
    fn_lookup: &'a HashMap<String, u16>,
    global_lookup: &'a HashMap<String, u16>,
    struct_lookup: &'a HashMap<String, u16>,
    structs: &'a [StructProto],
    line_starts: &'a [u32],
    code: Vec<u32>,
    lines: Vec<u32>,
    scopes: Vec<HashMap<String, u8>>,
    next_reg: u8,
    max_reg: u8,
    current_shape: Option<String>,
    loop_stack: Vec<LoopContext>,
}

struct LoopContext {
    break_jumps: Vec<usize>,
    continue_jumps: Vec<usize>,
}

impl<'a> FnCompiler<'a> {
    fn sync_lines(&mut self, span: Span) {
        if self.lines.len() < self.code.len() {
            let line = line_for_offset(self.line_starts, span.start);
            self.lines.resize(self.code.len(), line);
        }
    }

    fn alloc_reg(&mut self, span: Span) -> Result<u8, Diagnostic> {
        let r = self.next_reg;
        self.next_reg = self
            .next_reg
            .checked_add(1)
            .ok_or_else(|| Diagnostic::error(span, "register limit exceeded"))?;
        if self.next_reg > self.max_reg {
            self.max_reg = self.next_reg;
        }
        Ok(r)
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

    fn is_simd_ty(ty: &Ty) -> bool {
        matches!(ty, Ty::Vec2 | Ty::Vec3 | Ty::Color)
    }

    fn struct_field_index(&self, object: &Expr, field: &str, span: Span) -> Result<u8, Diagnostic> {
        match self.expr_ty(object)? {
            Ty::Struct(name) => {
                let proto = self
                    .struct_lookup
                    .get(name)
                    .and_then(|id| self.structs.get(*id as usize))
                    .ok_or_else(|| Diagnostic::error(span, format!("unknown shape `{name}`")))?;
                proto
                    .fields
                    .iter()
                    .position(|f| f == field)
                    .and_then(|i| u8::try_from(i).ok())
                    .ok_or_else(|| {
                        Diagnostic::error(span, format!("unknown field `{field}` on `{name}`"))
                    })
            }
            _ => Err(Diagnostic::error(span, "field assignment requires a shape instance")),
        }
    }

    fn add_const(&mut self, v: Value, span: Span) -> Result<u16, Diagnostic> {
        if let Some(pos) = self.constants.iter().position(|&c| c == v) {
            return u16::try_from(pos)
                .map_err(|_| Diagnostic::error(span, "constant pool limit exceeded"));
        }
        let idx = u16::try_from(self.constants.len())
            .map_err(|_| Diagnostic::error(span, "constant pool limit exceeded"))?;
        self.constants.push(v);
        Ok(idx)
    }

    fn add_string_const(&mut self, s: &str, span: Span) -> Result<u16, Diagnostic> {
        if let Some(pos) = self.string_constants.iter().position(|c| c == s) {
            return u16::try_from(pos)
                .map_err(|_| Diagnostic::error(span, "string constant pool limit exceeded"));
        }
        let idx = u16::try_from(self.string_constants.len())
            .map_err(|_| Diagnostic::error(span, "string constant pool limit exceeded"))?;
        self.string_constants.push(s.to_string());
        Ok(idx)
    }

    fn expr_ty(&self, expr: &Expr) -> Result<&Ty, Diagnostic> {
        self.typed
            .expr_types
            .get(&(expr.span.start, expr.span.end))
            .ok_or_else(|| Diagnostic::error(expr.span, "missing type information for expression"))
    }

    fn jump_offset(from_idx: usize, target: usize, span: Span) -> Result<i16, Diagnostic> {
        let from = i128::try_from(from_idx)
            .map_err(|_| Diagnostic::error(span, "jump offset out of range"))?;
        let to = i128::try_from(target)
            .map_err(|_| Diagnostic::error(span, "jump offset out of range"))?;
        let delta = to - from - 1;
        i16::try_from(delta).map_err(|_| Diagnostic::error(span, "jump offset out of range"))
    }

    fn patch_jump(&mut self, idx: usize, target: usize, span: Span) -> Result<(), Diagnostic> {
        let offset = Self::jump_offset(idx, target, span)?;
        let ins = self
            .code
            .get(idx)
            .copied()
            .ok_or_else(|| Diagnostic::error(span, "invalid jump instruction index"))?;
        let encoded = u32::from(u16::from_ne_bytes(offset.to_ne_bytes()));
        self.code[idx] = (ins & 0xFFFF_0000) | encoded;
        Ok(())
    }

    fn is_pure_i32_cmp(&self, expr: &Expr) -> Result<bool, Diagnostic> {
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            return Ok(false);
        };
        if !matches!(
            op,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Neq
        ) {
            return Ok(false);
        }
        if !matches!(self.expr_ty(left)?, Ty::I32) || !matches!(self.expr_ty(right)?, Ty::I32) {
            return Ok(false);
        }
        Ok(matches!(left.kind, ExprKind::Ident(_) | ExprKind::Int(_))
            && matches!(right.kind, ExprKind::Ident(_) | ExprKind::Int(_)))
    }

    fn compile_branch(&mut self, cond: &Expr, jump_if_true: bool) -> Result<usize, Diagnostic> {
        if let ExprKind::Binary { op, left, right } = &cond.kind {
            if matches!(self.expr_ty(left)?, Ty::I32) && matches!(self.expr_ty(right)?, Ty::I32) {
                let saved = self.next_reg;
                let emitted = match op {
                    BinOp::Lt => {
                        if let ExprKind::Int(v) = right.kind {
                            if let Ok(imm) = i8::try_from(v) {
                                let lr = self.compile_expr_temp(left)?;
                                self.code.push(encode_abc(
                                    Op::LtImmJmpI,
                                    lr,
                                    imm.to_ne_bytes()[0],
                                    u8::from(jump_if_true),
                                ));
                                true
                            } else {
                                let lr = self.compile_expr_temp(left)?;
                                let rr = self.compile_expr_temp(right)?;
                                self.code.push(encode_abc(
                                    Op::LtJmpI,
                                    lr,
                                    rr,
                                    u8::from(jump_if_true),
                                ));
                                true
                            }
                        } else {
                            let lr = self.compile_expr_temp(left)?;
                            let rr = self.compile_expr_temp(right)?;
                            self.code.push(encode_abc(
                                Op::LtJmpI,
                                lr,
                                rr,
                                u8::from(jump_if_true),
                            ));
                            true
                        }
                    }
                    BinOp::Le => {
                        if let ExprKind::Int(v) = right.kind {
                            if let Ok(imm) = i8::try_from(v) {
                                let lr = self.compile_expr_temp(left)?;
                                self.code.push(encode_abc(
                                    Op::LeImmJmpI,
                                    lr,
                                    imm.to_ne_bytes()[0],
                                    u8::from(jump_if_true),
                                ));
                                true
                            } else {
                                let lr = self.compile_expr_temp(left)?;
                                let rr = self.compile_expr_temp(right)?;
                                self.code.push(encode_abc(
                                    Op::LeJmpI,
                                    lr,
                                    rr,
                                    u8::from(jump_if_true),
                                ));
                                true
                            }
                        } else {
                            let lr = self.compile_expr_temp(left)?;
                            let rr = self.compile_expr_temp(right)?;
                            self.code.push(encode_abc(
                                Op::LeJmpI,
                                lr,
                                rr,
                                u8::from(jump_if_true),
                            ));
                            true
                        }
                    }
                    BinOp::Gt => {
                        if let ExprKind::Int(v) = right.kind {
                            if let Ok(imm) = i8::try_from(v) {
                                let lr = self.compile_expr_temp(left)?;
                                self.code.push(encode_abc(
                                    Op::LeImmJmpI,
                                    lr,
                                    imm.to_ne_bytes()[0],
                                    u8::from(!jump_if_true),
                                ));
                                true
                            } else {
                                let lr = self.compile_expr_temp(left)?;
                                let rr = self.compile_expr_temp(right)?;
                                self.code.push(encode_abc(
                                    Op::LtJmpI,
                                    rr,
                                    lr,
                                    u8::from(jump_if_true),
                                ));
                                true
                            }
                        } else {
                            let lr = self.compile_expr_temp(left)?;
                            let rr = self.compile_expr_temp(right)?;
                            self.code.push(encode_abc(
                                Op::LtJmpI,
                                rr,
                                lr,
                                u8::from(jump_if_true),
                            ));
                            true
                        }
                    }
                    BinOp::Ge => {
                        if let ExprKind::Int(v) = right.kind {
                            if let Ok(imm) = i8::try_from(v) {
                                let lr = self.compile_expr_temp(left)?;
                                self.code.push(encode_abc(
                                    Op::LtImmJmpI,
                                    lr,
                                    imm.to_ne_bytes()[0],
                                    u8::from(!jump_if_true),
                                ));
                                true
                            } else {
                                let lr = self.compile_expr_temp(left)?;
                                let rr = self.compile_expr_temp(right)?;
                                self.code.push(encode_abc(
                                    Op::LeJmpI,
                                    rr,
                                    lr,
                                    u8::from(jump_if_true),
                                ));
                                true
                            }
                        } else {
                            let lr = self.compile_expr_temp(left)?;
                            let rr = self.compile_expr_temp(right)?;
                            self.code.push(encode_abc(
                                Op::LeJmpI,
                                rr,
                                lr,
                                u8::from(jump_if_true),
                            ));
                            true
                        }
                    }
                    BinOp::Eq => {
                        let lr = self.compile_expr_temp(left)?;
                        let rr = self.compile_expr_temp(right)?;
                        self.code.push(encode_abc(
                            Op::EqJmpI,
                            lr,
                            rr,
                            u8::from(jump_if_true),
                        ));
                        true
                    }
                    BinOp::Neq => {
                        let lr = self.compile_expr_temp(left)?;
                        let rr = self.compile_expr_temp(right)?;
                        self.code.push(encode_abc(
                            Op::EqJmpI,
                            lr,
                            rr,
                            u8::from(!jump_if_true),
                        ));
                        true
                    }
                    _ => false,
                };
                self.next_reg = saved;
                if emitted {
                    let jmp_idx = self.code.len();
                    self.code.push(encode_asbx(Op::Jmp, 0, 0));
                    return Ok(jmp_idx);
                }
            }
        }

        if jump_if_true {
            return Err(Diagnostic::error(
                cond.span,
                "unsupported branch condition for jump-if-true",
            ));
        }
        let saved = self.next_reg;
        let cond_r = self.compile_expr_temp(cond)?;
        let jmp_idx = self.code.len();
        self.code.push(encode_asbx(Op::JmpIfFalse, cond_r, 0));
        self.next_reg = saved;
        Ok(jmp_idx)
    }

    fn compile_fn(&mut self, f: &FnDecl) -> Result<(), Diagnostic> {
        for p in &f.params {
            let r = self.alloc_reg(p.span)?;
            self.define(p.name.clone(), r);
        }
        for stmt in &f.body {
            self.compile_stmt(stmt)?;
        }
        self.code.push(encode_abc(Op::RetVoid, 0, 0, 0));
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), Diagnostic> {
        let res = self.compile_stmt_inner(stmt);
        self.sync_lines(stmt.span);
        res
    }

    fn compile_stmt_inner(&mut self, stmt: &Stmt) -> Result<(), Diagnostic> {
        match &stmt.kind {
            StmtKind::Let { name, init, .. } => {
                let dst = self.alloc_reg(stmt.span)?;
                self.compile_expr_into(init, dst)?;
                self.define(name.clone(), dst);
            }
            StmtKind::Assign { target, value } => match &target.kind {
                ExprKind::Ident(name) => {
                    if let Some(dst) = self.lookup(name) {
                        self.compile_expr_into(value, dst)?;
                    } else if let Some(&g) = self.global_lookup.get(name) {
                        let saved = self.next_reg;
                        let src = self.compile_expr_temp(value)?;
                        self.code.push(encode_abx(Op::StoreGlobal, src, g));
                        self.next_reg = saved;
                    } else {
                        return Err(Diagnostic::error(
                            target.span,
                            format!("undefined variable `{name}`"),
                        ));
                    }
                }
                ExprKind::Index { object, index } => {
                    let saved = self.next_reg;
                    let obj_r = self.compile_expr_temp(object)?;
                    let idx_r = self.compile_expr_temp(index)?;
                    let val_r = self.compile_expr_temp(value)?;
                    if matches!(self.expr_ty(object)?, Ty::Map) {
                        self.code.push(encode_abc(Op::MapSet, obj_r, idx_r, val_r));
                    } else {
                        self.code.push(encode_abc(Op::ListSet, obj_r, idx_r, val_r));
                    }
                    self.next_reg = saved;
                }
                ExprKind::Field { object, field } => {
                    let saved = self.next_reg;
                    let obj_r = self.compile_expr_temp(object)?;
                    let val_r = self.compile_expr_temp(value)?;
                    let slot = self.struct_field_index(object, field, target.span)?;
                    self.code.push(encode_abc(Op::StructSet, obj_r, slot, val_r));
                    self.next_reg = saved;
                }
                _ => {
                    return Err(Diagnostic::error(target.span, "invalid assignment target"));
                }
            },
            StmtKind::If {
                cond,
                then_block,
                else_block,
            } => {
                let jmp_false_idx = self.compile_branch(cond, false)?;

                self.push_scope();
                for s in then_block {
                    self.compile_stmt(s)?;
                }
                self.pop_scope();

                if let Some(eb) = else_block {
                    let jmp_end_idx = self.code.len();
                    self.code.push(encode_asbx(Op::Jmp, 0, 0));
                    self.patch_jump(jmp_false_idx, self.code.len(), stmt.span)?;

                    self.push_scope();
                    for s in eb {
                        self.compile_stmt(s)?;
                    }
                    self.pop_scope();

                    self.patch_jump(jmp_end_idx, self.code.len(), stmt.span)?;
                } else {
                    self.patch_jump(jmp_false_idx, self.code.len(), stmt.span)?;
                }
            }
            StmtKind::While { cond, body } => {
                self.loop_stack.push(LoopContext {
                    break_jumps: Vec::new(),
                    continue_jumps: Vec::new(),
                });
                if self.is_pure_i32_cmp(cond)? {
                    let jmp_exit = self.compile_branch(cond, false)?;
                    let loop_body = self.code.len();

                    self.push_scope();
                    for s in body {
                        self.compile_stmt(s)?;
                    }
                    self.pop_scope();

                    let continue_target = self.code.len();
                    let jmp_back = self.compile_branch(cond, true)?;
                    self.patch_jump(jmp_back, loop_body, stmt.span)?;
                    let exit_target = self.code.len();
                    self.patch_jump(jmp_exit, exit_target, stmt.span)?;
                    if let Some(ctx) = self.loop_stack.pop() {
                        for j in ctx.continue_jumps {
                            self.patch_jump(j, continue_target, stmt.span)?;
                        }
                        for j in ctx.break_jumps {
                            self.patch_jump(j, exit_target, stmt.span)?;
                        }
                    }
                } else {
                    let loop_start = self.code.len();
                    let jmp_exit = self.compile_branch(cond, false)?;

                    self.push_scope();
                    for s in body {
                        self.compile_stmt(s)?;
                    }
                    self.pop_scope();

                    let back_offset = Self::jump_offset(self.code.len(), loop_start, stmt.span)?;
                    self.code.push(encode_asbx(Op::Jmp, 0, back_offset));
                    let exit_target = self.code.len();
                    self.patch_jump(jmp_exit, exit_target, stmt.span)?;
                    if let Some(ctx) = self.loop_stack.pop() {
                        for j in ctx.continue_jumps {
                            self.patch_jump(j, loop_start, stmt.span)?;
                        }
                        for j in ctx.break_jumps {
                            self.patch_jump(j, exit_target, stmt.span)?;
                        }
                    }
                }
            }
            StmtKind::ForRange {
                var,
                start,
                end,
                body,
            } => {
                let saved_for = self.next_reg;
                let idx_r = self.alloc_reg(stmt.span)?;
                let limit_r = self.alloc_reg(stmt.span)?;
                if limit_r != idx_r.wrapping_add(1) {
                    return Err(Diagnostic::error(
                        stmt.span,
                        "for-range register allocation mismatch",
                    ));
                }
                self.compile_expr_into(start, idx_r)?;
                self.compile_expr_into(end, limit_r)?;

                let prep_idx = self.code.len();
                self.code.push(encode_asbx(Op::ForPrepI, idx_r, 0));
                let loop_body = self.code.len();

                self.loop_stack.push(LoopContext {
                    break_jumps: Vec::new(),
                    continue_jumps: Vec::new(),
                });
                self.push_scope();
                self.define(var.clone(), idx_r);
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.pop_scope();

                let continue_target = self.code.len();
                let back_offset = Self::jump_offset(self.code.len(), loop_body, stmt.span)?;
                self.code
                    .push(encode_asbx(Op::ForStepI, idx_r, back_offset));
                let exit_target = self.code.len();
                self.patch_jump(prep_idx, exit_target, stmt.span)?;
                if let Some(ctx) = self.loop_stack.pop() {
                    for j in ctx.continue_jumps {
                        self.patch_jump(j, continue_target, stmt.span)?;
                    }
                    for j in ctx.break_jumps {
                        self.patch_jump(j, exit_target, stmt.span)?;
                    }
                }
                self.next_reg = saved_for;
            }
            StmtKind::Repeat { count, body } => {
                let saved_for = self.next_reg;
                let idx_r = self.alloc_reg(stmt.span)?;
                let limit_r = self.alloc_reg(stmt.span)?;
                if limit_r != idx_r.wrapping_add(1) {
                    return Err(Diagnostic::error(
                        stmt.span,
                        "repeat register allocation mismatch",
                    ));
                }
                self.code.push(encode_asbx(Op::LoadI16, idx_r, 0));
                self.compile_expr_into(count, limit_r)?;

                let prep_idx = self.code.len();
                self.code.push(encode_asbx(Op::ForPrepI, idx_r, 0));
                let loop_body = self.code.len();

                self.loop_stack.push(LoopContext {
                    break_jumps: Vec::new(),
                    continue_jumps: Vec::new(),
                });
                self.push_scope();
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.pop_scope();

                let continue_target = self.code.len();
                let back_offset = Self::jump_offset(self.code.len(), loop_body, stmt.span)?;
                self.code
                    .push(encode_asbx(Op::ForStepI, idx_r, back_offset));
                let exit_target = self.code.len();
                self.patch_jump(prep_idx, exit_target, stmt.span)?;
                if let Some(ctx) = self.loop_stack.pop() {
                    for j in ctx.continue_jumps {
                        self.patch_jump(j, continue_target, stmt.span)?;
                    }
                    for j in ctx.break_jumps {
                        self.patch_jump(j, exit_target, stmt.span)?;
                    }
                }
                self.next_reg = saved_for;
            }
            StmtKind::Break => {
                let jmp_pc = self.code.len();
                self.code.push(encode_asbx(Op::Jmp, 0, 0));
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_jumps.push(jmp_pc);
                } else {
                    return Err(Diagnostic::error(
                        stmt.span,
                        "`break` can only be used inside a loop",
                    ));
                }
            }
            StmtKind::Continue => {
                let jmp_pc = self.code.len();
                self.code.push(encode_asbx(Op::Jmp, 0, 0));
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.continue_jumps.push(jmp_pc);
                } else {
                    return Err(Diagnostic::error(
                        stmt.span,
                        "`continue` can only be used inside a loop",
                    ));
                }
            }
            StmtKind::Return(opt) => {
                if let Some(e) = opt {
                    let saved = self.next_reg;
                    let r = self.compile_expr_temp(e)?;
                    let is_vec3 = u8::from(Self::is_simd_ty(self.expr_ty(e)?));
                    self.code.push(encode_abc(Op::Ret, r, is_vec3, 0));
                    self.next_reg = saved;
                } else {
                    self.code.push(encode_abc(Op::RetVoid, 0, 0, 0));
                }
            }
            StmtKind::Expr(e) => {
                let saved = self.next_reg;
                let _ = self.compile_expr_temp(e)?;
                self.next_reg = saved;
            }
        }
        Ok(())
    }

    fn compile_expr_temp(&mut self, expr: &Expr) -> Result<u8, Diagnostic> {
        if let ExprKind::Ident(name) = &expr.kind {
            if let Some(r) = self.lookup(name) {
                return Ok(r);
            }
        }
        let dst = self.alloc_reg(expr.span)?;
        self.compile_expr_into(expr, dst)?;
        Ok(dst)
    }

    fn compile_expr_into(&mut self, expr: &Expr, dst: u8) -> Result<(), Diagnostic> {
        match &expr.kind {
            ExprKind::Int(v) => {
                if let Ok(imm) = i16::try_from(*v) {
                    self.code.push(encode_asbx(Op::LoadI16, dst, imm));
                } else {
                    let k = self.add_const(Value::from_i32(*v), expr.span)?;
                    self.code.push(encode_abx(Op::LoadK, dst, k));
                }
            }
            ExprKind::Float(v) => {
                let k = self.add_const(Value::from_f64(*v), expr.span)?;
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
                let idx = self.add_string_const(s, expr.span)?;
                self.code.push(encode_abx(Op::LoadStr, dst, idx));
            }
            ExprKind::Ident(name) => {
                if let Some(src) = self.lookup(name) {
                    if src != dst {
                        let is_vec3 = u8::from(Self::is_simd_ty(self.expr_ty(expr)?));
                        self.code.push(encode_abc(Op::Move, dst, src, is_vec3));
                    }
                } else if let Some(&g) = self.global_lookup.get(name) {
                    self.code.push(encode_abx(Op::LoadGlobal, dst, g));
                } else {
                    return Err(Diagnostic::error(
                        expr.span,
                        format!("undefined variable `{name}`"),
                    ));
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let saved = self.next_reg;
                let r = self.compile_expr_temp(inner)?;
                let ty = self.expr_ty(inner)?;
                let opcode = match (op, ty) {
                    (UnaryOp::Neg, Ty::I32) => Op::NegI,
                    (UnaryOp::Neg, Ty::F64) => Op::NegF,
                    (UnaryOp::Not, Ty::Bool) => Op::Not,
                    _ => {
                        return Err(Diagnostic::error(
                            expr.span,
                            "unsupported unary operator for operand type",
                        ));
                    }
                };
                self.code.push(encode_abc(opcode, dst, r, 0));
                self.next_reg = saved;
            }
            ExprKind::Binary { op, left, right } => {
                let saved = self.next_reg;
                if matches!(op, BinOp::And) {
                    let tmp = self.compile_expr_temp(left)?;
                    let jmp_false = self.code.len();
                    self.code.push(encode_asbx(Op::JmpIfFalse, tmp, 0));
                    self.compile_expr_into(right, dst)?;
                    let jmp_end = self.code.len();
                    self.code.push(encode_asbx(Op::Jmp, 0, 0));
                    self.patch_jump(jmp_false, self.code.len(), expr.span)?;
                    self.code.push(encode_abc(Op::LoadBool, dst, 0, 0));
                    self.patch_jump(jmp_end, self.code.len(), expr.span)?;
                    self.next_reg = saved;
                    return Ok(());
                }
                if matches!(op, BinOp::Or) {
                    let tmp = self.compile_expr_temp(left)?;
                    let jmp_eval_right = self.code.len();
                    self.code.push(encode_asbx(Op::JmpIfFalse, tmp, 0));
                    self.code.push(encode_abc(Op::LoadBool, dst, 1, 0));
                    let jmp_end = self.code.len();
                    self.code.push(encode_asbx(Op::Jmp, 0, 0));
                    self.patch_jump(jmp_eval_right, self.code.len(), expr.span)?;
                    self.compile_expr_into(right, dst)?;
                    self.patch_jump(jmp_end, self.code.len(), expr.span)?;
                    self.next_reg = saved;
                    return Ok(());
                }
                let lt = self.expr_ty(left)?.clone();
                let rt = self.expr_ty(right)?.clone();

                if matches!(lt, Ty::I32) && matches!(rt, Ty::I32) {
                    match op {
                        BinOp::Add => {
                            if let ExprKind::Int(v) = right.kind {
                                if let Ok(imm) = i8::try_from(v) {
                                    let lr = self.compile_expr_temp(left)?;
                                    self.code.push(encode_abc(
                                        Op::AddImmI,
                                        dst,
                                        lr,
                                        imm.to_ne_bytes()[0],
                                    ));
                                    self.next_reg = saved;
                                    return Ok(());
                                }
                            }
                            if let ExprKind::Int(v) = left.kind {
                                if let Ok(imm) = i8::try_from(v) {
                                    let rr = self.compile_expr_temp(right)?;
                                    self.code.push(encode_abc(
                                        Op::AddImmI,
                                        dst,
                                        rr,
                                        imm.to_ne_bytes()[0],
                                    ));
                                    self.next_reg = saved;
                                    return Ok(());
                                }
                            }
                        }
                        BinOp::Sub => {
                            if let ExprKind::Int(v) = right.kind {
                                if let Some(neg) = v.checked_neg() {
                                    if let Ok(imm) = i8::try_from(neg) {
                                        let lr = self.compile_expr_temp(left)?;
                                        self.code.push(encode_abc(
                                            Op::AddImmI,
                                            dst,
                                            lr,
                                            imm.to_ne_bytes()[0],
                                        ));
                                        self.next_reg = saved;
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }

                let lr = self.compile_expr_temp(left)?;
                let rr = self.compile_expr_temp(right)?;
                let lt = if matches!((&lt, &rt), (Ty::I32, Ty::F64) | (Ty::F64, Ty::I32)) {
                    Ty::F64
                } else {
                    lt
                };
                match (op, &lt, &rt) {
                    (BinOp::Add, Ty::Vec3, Ty::Vec3)
                    | (BinOp::Add, Ty::Vec2, Ty::Vec2)
                    | (BinOp::Add, Ty::Color, Ty::Color) => {
                        self.code.push(encode_abc(Op::Vec3Add, dst, lr, rr));
                    }
                    (BinOp::Sub, Ty::Vec3, Ty::Vec3)
                    | (BinOp::Sub, Ty::Vec2, Ty::Vec2)
                    | (BinOp::Sub, Ty::Color, Ty::Color) => {
                        self.code.push(encode_abc(Op::Vec3Sub, dst, lr, rr));
                    }
                    (BinOp::Mul, Ty::Vec3, Ty::F64)
                    | (BinOp::Mul, Ty::Vec2, Ty::F64)
                    | (BinOp::Mul, Ty::Color, Ty::F64) => {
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
                    (BinOp::Neq, Ty::Bool, Ty::Bool) => {
                        self.code.push(encode_abc(Op::EqII, dst, lr, rr));
                        self.code.push(encode_abc(Op::Not, dst, dst, 0));
                    }
                    (BinOp::Eq, Ty::Str, Ty::Str) => {
                        self.code.push(encode_abc(Op::EqStr, dst, lr, rr));
                    }
                    (BinOp::Neq, Ty::Str, Ty::Str) => {
                        self.code.push(encode_abc(Op::EqStr, dst, lr, rr));
                        self.code.push(encode_abc(Op::Not, dst, dst, 0));
                    }
                    (BinOp::Add, Ty::Str, Ty::Str) => {
                        self.code.push(encode_abc(Op::StrConcat, dst, lr, rr));
                    }
                    _ => {
                        let opcode = match (op, &lt) {
                            (BinOp::Add, Ty::I32) => Op::AddII,
                            (BinOp::Sub, Ty::I32) => Op::SubII,
                            (BinOp::Mul, Ty::I32) => Op::MulII,
                            (BinOp::Div, Ty::I32) => Op::DivII,
                            (BinOp::Mod, Ty::I32) => Op::ModII,
                            (BinOp::Eq, Ty::I32 | Ty::Bool) => Op::EqII,
                            (BinOp::Lt, Ty::I32) => Op::LtII,
                            (BinOp::Le, Ty::I32) => Op::LeII,
                            (BinOp::Add, Ty::F64) => Op::AddFF,
                            (BinOp::Sub, Ty::F64) => Op::SubFF,
                            (BinOp::Mul, Ty::F64) => Op::MulFF,
                            (BinOp::Div, Ty::F64) => Op::DivFF,
                            (BinOp::Eq, Ty::F64) => Op::EqFF,
                            (BinOp::Lt, Ty::F64) => Op::LtFF,
                            (BinOp::Le, Ty::F64) => Op::LeFF,
                            _ => {
                                return Err(Diagnostic::error(
                                    expr.span,
                                    "unsupported binary operator for operand types",
                                ));
                            }
                        };
                        self.code.push(encode_abc(opcode, dst, lr, rr));
                    }
                }
                self.next_reg = saved;
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Field { object, field } = &callee.kind {
                    let saved = self.next_reg;
                    let from_super = matches!(&object.kind, ExprKind::Ident(n) if n == "super");
                    let obj_r = if from_super {
                        if self.current_shape.is_none() {
                            return Err(Diagnostic::error(
                                object.span,
                                "`super` is only valid inside a shape method",
                            ));
                        }
                        *self.scopes.iter().rev().find_map(|s| s.get("self")).ok_or_else(|| {
                            Diagnostic::error(object.span, "`super` is only valid inside a shape method")
                        })?
                    } else {
                        self.compile_expr_temp(object)?
                    };
                    let base = self.next_reg;
                    for a in args {
                        let r = self.alloc_reg(a.span)?;
                        self.compile_expr_into(a, r)?;
                    }
                    let argc = u8::try_from(args.len()).map_err(|_| {
                        Diagnostic::error(expr.span, "too many method arguments")
                    })?;
                    let name_idx = self.add_string_const(field, expr.span)?;
                    let op = if from_super { Op::CallSuper } else { Op::CallMethod };
                    self.code.push(encode_abc(op, dst, obj_r, argc));
                    self.code.push(u32::from(name_idx));
                    self.code.push(u32::from(base));
                    self.next_reg = saved;
                    return Ok(());
                }
                let ExprKind::Ident(name) = &callee.kind else {
                    return Err(Diagnostic::error(
                        callee.span,
                        "call target must be a function name",
                    ));
                };
                let saved = self.next_reg;
                if let Some(api) = crate::fields::lookup_field_api(name) {
                    match api.kind {
                        crate::fields::FieldApiKind::GetNum | crate::fields::FieldApiKind::GetText => {
                            if args.len() != 1 {
                                return Err(Diagnostic::error(
                                    expr.span,
                                    format!("`{name}` expects 1 argument"),
                                ));
                            }
                        }
                        crate::fields::FieldApiKind::SetNum | crate::fields::FieldApiKind::SetText => {
                            if args.len() != 2 {
                                return Err(Diagnostic::error(
                                    expr.span,
                                    format!("`{name}` expects 2 arguments"),
                                ));
                            }
                        }
                    }
                    let base = self.next_reg;
                    let id_reg = self.alloc_reg(args[0].span)?;
                    self.compile_expr_into(&args[0], id_reg)?;
                    let key_reg = self.alloc_reg(expr.span)?;
                    let key_idx = self.add_string_const(api.key, expr.span)?;
                    self.code.push(encode_abx(Op::LoadStr, key_reg, key_idx));
                    if args.len() == 2 {
                        let value_reg = self.alloc_reg(args[1].span)?;
                        self.compile_expr_into(&args[1], value_reg)?;
                    }
                    let host = match api.kind {
                        crate::fields::FieldApiKind::GetNum => HostFn::GetPropNum,
                        crate::fields::FieldApiKind::SetNum => HostFn::SetPropNum,
                        crate::fields::FieldApiKind::GetText => HostFn::GetPropText,
                        crate::fields::FieldApiKind::SetText => HostFn::SetPropText,
                    };
                    self.code
                        .push(encode_abc(Op::HostCall, dst, base, host as u8));
                    self.next_reg = saved;
                    return Ok(());
                }
                match name.as_str() {
                    "sqrt" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`sqrt` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::BuiltinSqrt, dst, a, 0));
                    }
                    "abs" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`abs` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::BuiltinAbs, dst, a, 0));
                    }
                    "vec3_dot" => {
                        let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
                            return Err(Diagnostic::error(
                                expr.span,
                                "`vec3_dot` requires 2 arguments",
                            ));
                        };
                        let a = self.compile_expr_temp(arg0)?;
                        let b = self.compile_expr_temp(arg1)?;
                        self.code.push(encode_abc(Op::Vec3Dot, dst, a, b));
                    }
                    "list_len" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`list_len` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::ListLen, dst, a, 0));
                    }
                    "list_push" => {
                        let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
                            return Err(Diagnostic::error(
                                expr.span,
                                "`list_push` requires 2 arguments",
                            ));
                        };
                        let a = self.compile_expr_temp(arg0)?;
                        let b = self.compile_expr_temp(arg1)?;
                        self.code.push(encode_abc(Op::ListPush, a, b, 0));
                    }
                    "list_pop" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`list_pop` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::ListPop, dst, a, 0));
                    }
                    "str_len" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`str_len` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::StrLen, dst, a, 0));
                    }
                    "str_concat" => {
                        let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
                            return Err(Diagnostic::error(
                                expr.span,
                                "`str_concat` requires 2 arguments",
                            ));
                        };
                        let a = self.compile_expr_temp(arg0)?;
                        let b = self.compile_expr_temp(arg1)?;
                        self.code.push(encode_abc(Op::StrConcat, dst, a, b));
                    }
                    "sin" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`sin` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::BuiltinSin, dst, a, 0));
                    }
                    "cos" => {
                        let arg0 = args.first().ok_or_else(|| {
                            Diagnostic::error(expr.span, "`cos` requires 1 argument")
                        })?;
                        let a = self.compile_expr_temp(arg0)?;
                        self.code.push(encode_abc(Op::BuiltinCos, dst, a, 0));
                    }
                    "move" | "set_pos" | "rotate" | "set_rot" | "set_scale" | "get_pos_x"
                    | "get_pos_y" | "get_pos_z" | "set_time" | "log" | "play_sound"
                    | "input_x" | "input_y" | "is_pressed" | "set_ui_value" | "set_ui_progress"
                    | "set_velocity" | "apply_impulse" | "emit_particles" | "load_scene"
                    | "set_visible" | "elapsed" | "rand" | "play_anim" | "stop_anim"
                    | "set_anim_speed" | "tan" | "atan2" | "asin" | "acos" | "floor" | "ceil"
                    | "round" | "min" | "max" | "clamp" | "lerp" | "pow" | "deg_to_rad"
                    | "rad_to_deg" | "sign" | "move_and_slide" | "is_on_floor" | "is_on_wall"
                    | "is_on_ceiling" | "apply_force" | "apply_torque" | "set_angular_velocity"
                    | "get_vel_x" | "get_vel_y" | "get_vel_z" | "raycast_dist" | "raycast_node"
                    | "spherecast_dist" | "get_rot_x" | "get_rot_y" | "get_rot_z"
                    | "get_forward_x" | "get_forward_y" | "get_forward_z" | "get_right_x"
                    | "get_right_y" | "get_right_z" | "find_node" | "get_parent"
                    | "set_active_camera" | "get_joystick_x" | "get_joystick_y"
                    | "is_button_pressed" | "set_ui_text" | "set_ui_color" | "set_ui_pos"
                    | "log_text" | "get_self_id"
                    | "set_var" | "get_var"
                    | "get_up_x" | "get_up_y" | "get_up_z"
                    | "get_scale_x" | "get_scale_y" | "get_scale_z"
                    | "dist_3d" | "look_at" | "is_button_clicked" | "set_fov" | "nav_move_to" | "nav_stop" | "nav_remaining" | "physics_explosion" | "joint_set_motor" | "hotel_generate" | "coop_place_prop" | "coop_snap_photo" | "quality_set_preset" | "set_light_enabled" | "set_light_intensity" | "set_light_color" | "set_light_range" | "restart_scene" | "stop_sound" | "play_sound_3d" | "grab_prop" | "update_held_prop" | "release_prop" | "ai_register" | "ai_notify_sound" | "ai_set_peek" | "ai_get_state" | "is_action_down" | "is_action_just_pressed" | "action_strength" | "is_key_down" | "is_key_just_pressed" | "nav_add_link" | "save_var" | "load_var" | "has_save_var" | "delete_save_var" | "save_str" | "load_str" | "tween_pos" | "tween_rot" | "tween_scale" | "stop_tweens" | "anim_create" | "anim_add_key_pos" | "anim_add_key_rot" | "anim_add_key_scale" | "anim_play_scripted" | "spawn_primitive" | "clone_node" | "destroy_node" | "set_parent" | "get_child_count" | "get_child" | "set_material_color" | "set_material_pbr" | "set_emissive" | "set_fog" | "set_postfx_param" | "set_sky_exposure" | "to_str" | "str_contains" | "rand_range" | "timer_set" | "timer_left" | "timer_done" | "emit_signal" | "has_signal" | "get_signal" | "camera_shake" | "vibrate" | "get_dt" | "get_ui_progress" | "get_ui_checked" | "set_ui_checked" | "play_ui_anim" | "stop_ui_anim" | "set_gi_enabled" | "get_gi_enabled" | "set_gi_preset" | "set_gi_intensity" | "get_gi_intensity" | "set_gi_bounce" | "get_gi_bounce" | "set_gi_multi_bounce" | "get_gi_multi_bounce" | "set_gi_sky" | "get_gi_sky" | "set_gi_sun_bounce" | "get_gi_sun_bounce" | "set_gi_ground" | "get_gi_ground" | "set_gi_albedo" | "get_gi_albedo" | "set_gi_ambient" | "get_gi_ambient" | "set_gi_range" | "get_gi_range"
                    | "wait" | "mouse_x" | "mouse_y" | "mouse_dx" | "mouse_dy"
                    | "is_mouse_down" | "is_mouse_just_pressed" | "gamepad_axis_x" | "gamepad_axis_y"
                    | "is_gamepad_pressed" | "gamepad_connected" | "touch_count" | "touch_x"
                    | "touch_y" | "touch_down" | "touch_just_pressed" | "overlap_sphere_count"
                    | "overlap_sphere_node" | "overlap_box_count" | "overlap_box_node"
                    | "project_get_num" | "project_get_text" | "project_set_num" | "project_set_text"
                    | "set_bus_volume" | "get_bus_volume" | "set_node_audio_volume" | "get_fov"
                    | "get_visible" | "get_light_intensity" | "vec3_len" | "load_scene_name"
                    | "instance_scene" | "rand_int" | "map_len" | "map_keys"
                    | "get_prop_num" | "set_prop_num" | "get_prop_text" | "set_prop_text"
                    | "create_node" | "user_data_path" | "get_material_metallic"
                    | "get_material_roughness" | "get_light_range" | "get_light_enabled"
                    | "get_audio_volume" | "get_anim_playing" | "connect_signal" | "get_mouse_dx" | "get_mouse_dy"
                    | "file_write" | "file_append" | "file_read" | "file_exists" | "file_delete"
                    | "dir_create" | "dir_list" | "node_exists" | "get_node_name" | "find_child"
                    | "add_tag" | "remove_tag" | "has_tag" | "get_tag_count" | "get_node_by_tag"
                    | "has_prop" | "call_node" => {
                        let host_fn = match name.as_str() {
                            "move" => HostFn::MoveNode,
                            "set_pos" => HostFn::SetPos,
                            "rotate" => HostFn::RotateNode,
                            "set_rot" => HostFn::SetRot,
                            "set_scale" => HostFn::SetScale,
                            "get_pos_x" => HostFn::GetPosX,
                            "get_pos_y" => HostFn::GetPosY,
                            "get_pos_z" => HostFn::GetPosZ,
                            "set_time" => HostFn::SetTime,
                            "log" => HostFn::LogValue,
                            "play_sound" => HostFn::PlaySound,
                            "input_x" => HostFn::InputX,
                            "input_y" => HostFn::InputY,
                            "is_pressed" => HostFn::IsPressed,
                            "set_ui_value" => HostFn::SetUiValue,
                            "set_ui_progress" => HostFn::SetUiProgress,
                            "set_velocity" => HostFn::SetVelocity,
                            "apply_impulse" => HostFn::ApplyImpulse,
                            "emit_particles" => HostFn::EmitParticles,
                            "load_scene" => HostFn::LoadScene,
                            "set_visible" => HostFn::SetVisible,
                            "elapsed" => HostFn::Elapsed,
                            "rand" => HostFn::Rand,
                            "play_anim" => HostFn::PlayAnim,
                            "stop_anim" => HostFn::StopAnim,
                            "set_anim_speed" => HostFn::SetAnimSpeed,
                            "tan" => HostFn::MathTan,
                            "atan2" => HostFn::MathAtan2,
                            "asin" => HostFn::MathAsin,
                            "acos" => HostFn::MathAcos,
                            "floor" => HostFn::MathFloor,
                            "ceil" => HostFn::MathCeil,
                            "round" => HostFn::MathRound,
                            "min" => HostFn::MathMin,
                            "max" => HostFn::MathMax,
                            "clamp" => HostFn::MathClamp,
                            "lerp" => HostFn::MathLerp,
                            "pow" => HostFn::MathPow,
                            "deg_to_rad" => HostFn::MathDegToRad,
                            "rad_to_deg" => HostFn::MathRadToDeg,
                            "sign" => HostFn::MathSign,
                            "move_and_slide" => HostFn::MoveAndSlide,
                            "is_on_floor" => HostFn::IsOnFloor,
                            "is_on_wall" => HostFn::IsOnWall,
                            "is_on_ceiling" => HostFn::IsOnCeiling,
                            "apply_force" => HostFn::ApplyForce,
                            "apply_torque" => HostFn::ApplyTorque,
                            "set_angular_velocity" => HostFn::SetAngularVelocity,
                            "get_vel_x" => HostFn::GetVelX,
                            "get_vel_y" => HostFn::GetVelY,
                            "get_vel_z" => HostFn::GetVelZ,
                            "raycast_dist" => HostFn::RaycastDist,
                            "raycast_node" => HostFn::RaycastNode,
                            "spherecast_dist" => HostFn::SpherecastDist,
                            "get_rot_x" => HostFn::GetRotX,
                            "get_rot_y" => HostFn::GetRotY,
                            "get_rot_z" => HostFn::GetRotZ,
                            "get_forward_x" => HostFn::GetForwardX,
                            "get_forward_y" => HostFn::GetForwardY,
                            "get_forward_z" => HostFn::GetForwardZ,
                            "get_right_x" => HostFn::GetRightX,
                            "get_right_y" => HostFn::GetRightY,
                            "get_right_z" => HostFn::GetRightZ,
                            "find_node" => HostFn::FindNode,
                            "get_parent" => HostFn::GetParent,
                            "set_active_camera" => HostFn::SetActiveCamera,
                            "get_joystick_x" => HostFn::GetJoystickX,
                            "get_joystick_y" => HostFn::GetJoystickY,
                            "is_button_pressed" => HostFn::IsButtonPressed,
                            "set_ui_text" => HostFn::SetUiText,
                            "set_ui_color" => HostFn::SetUiColor,
                            "set_ui_pos" => HostFn::SetUiPos,
                            "log_text" => HostFn::LogText,
                            "get_self_id" => HostFn::GetSelfId,
                            "set_var" => HostFn::SetVar,
                            "get_var" => HostFn::GetVar,
                            "get_up_x" => HostFn::GetUpX,
                            "get_up_y" => HostFn::GetUpY,
                            "get_up_z" => HostFn::GetUpZ,
                            "get_scale_x" => HostFn::GetScaleX,
                            "get_scale_y" => HostFn::GetScaleY,
                            "get_scale_z" => HostFn::GetScaleZ,
                            "dist_3d" => HostFn::Dist3D,
                            "look_at" => HostFn::LookAt,
                            "is_button_clicked" => HostFn::IsButtonClicked,
                            "set_fov" => HostFn::SetFov,
                            "nav_move_to" => HostFn::NavMoveTo,
                            "nav_stop" => HostFn::NavStop,
                            "nav_remaining" => HostFn::NavRemaining,
                            "physics_explosion" => HostFn::PhysicsExplosion,
                            "joint_set_motor" => HostFn::JointSetMotor,
                            "hotel_generate" => HostFn::HotelGenerate,
                            "coop_place_prop" => HostFn::CoopPlaceProp,
                            "coop_snap_photo" => HostFn::CoopSnapPhoto,
                            "quality_set_preset" => HostFn::QualitySetPreset,
                            "set_light_enabled" => HostFn::SetLightEnabled,
                            "set_light_intensity" => HostFn::SetLightIntensity,
                            "set_light_color" => HostFn::SetLightColor,
                            "set_light_range" => HostFn::SetLightRange,
                            "restart_scene" => HostFn::RestartScene,
                            "stop_sound" => HostFn::StopSound,
                            "play_sound_3d" => HostFn::PlaySound3d,
                            "grab_prop" => HostFn::GrabProp,
                            "update_held_prop" => HostFn::UpdateHeldProp,
                            "release_prop" => HostFn::ReleaseProp,
                            "ai_register" => HostFn::AiRegister,
                            "ai_notify_sound" => HostFn::AiNotifySound,
                            "ai_set_peek" => HostFn::AiSetPeek,
                            "ai_get_state" => HostFn::AiGetState,
                            "is_action_down" => HostFn::IsActionDown,
                            "is_action_just_pressed" => HostFn::IsActionJustPressed,
                            "action_strength" => HostFn::ActionStrength,
                            "is_key_down" => HostFn::IsKeyDown,
                            "is_key_just_pressed" => HostFn::IsKeyJustPressed,
                            "nav_add_link" => HostFn::NavAddLink,
                            "save_var" => HostFn::SaveVar,
                            "load_var" => HostFn::LoadVar,
                            "has_save_var" => HostFn::HasSaveVar,
                            "delete_save_var" => HostFn::DeleteSaveVar,
                            "save_str" => HostFn::SaveStr,
                            "load_str" => HostFn::LoadStr,
                            "tween_pos" => HostFn::TweenPos,
                            "tween_rot" => HostFn::TweenRot,
                            "tween_scale" => HostFn::TweenScale,
                            "stop_tweens" => HostFn::StopTweens,
                            "anim_create" => HostFn::AnimCreate,
                            "anim_add_key_pos" => HostFn::AnimAddKeyPos,
                            "anim_add_key_rot" => HostFn::AnimAddKeyRot,
                            "anim_add_key_scale" => HostFn::AnimAddKeyScale,
                            "anim_play_scripted" => HostFn::AnimPlayScripted,
                            "spawn_primitive" => HostFn::SpawnPrimitive,
                            "clone_node" => HostFn::CloneNode,
                            "destroy_node" => HostFn::DestroyNode,
                            "set_parent" => HostFn::SetParent,
                            "get_child_count" => HostFn::GetChildCount,
                            "get_child" => HostFn::GetChild,
                            "set_material_color" => HostFn::SetMaterialColor,
                            "set_material_pbr" => HostFn::SetMaterialPbr,
                            "set_emissive" => HostFn::SetEmissive,
                            "set_fog" => HostFn::SetFog,
                            "set_postfx_param" => HostFn::SetPostfxParam,
                            "set_sky_exposure" => HostFn::SetSkyExposure,
                            "to_str" => HostFn::ToStr,
                            "str_contains" => HostFn::StrContains,
                            "rand_range" => HostFn::RandRange,
                            "timer_set" => HostFn::TimerSet,
                            "timer_left" => HostFn::TimerLeft,
                            "timer_done" => HostFn::TimerDone,
                            "emit_signal" => HostFn::EmitSignal,
                            "has_signal" => HostFn::HasSignal,
                            "get_signal" => HostFn::GetSignal,
                            "camera_shake" => HostFn::CameraShake,
                            "vibrate" => HostFn::Vibrate,
                            "get_dt" => HostFn::GetDt,
                            "get_ui_progress" => HostFn::GetUiProgress,
                            "get_ui_checked" => HostFn::GetUiChecked,
                            "set_ui_checked" => HostFn::SetUiChecked,
                            "play_ui_anim" => HostFn::PlayUiAnim,
                            "stop_ui_anim" => HostFn::StopUiAnim,
                            "set_gi_enabled" => HostFn::SetGiEnabled,
                            "get_gi_enabled" => HostFn::GetGiEnabled,
                            "set_gi_preset" => HostFn::SetGiPreset,
                            "set_gi_intensity" => HostFn::SetGiIntensity,
                            "get_gi_intensity" => HostFn::GetGiIntensity,
                            "set_gi_bounce" => HostFn::SetGiBounce,
                            "get_gi_bounce" => HostFn::GetGiBounce,
                            "set_gi_multi_bounce" => HostFn::SetGiMultiBounce,
                            "get_gi_multi_bounce" => HostFn::GetGiMultiBounce,
                            "set_gi_sky" => HostFn::SetGiSky,
                            "get_gi_sky" => HostFn::GetGiSky,
                            "set_gi_sun_bounce" => HostFn::SetGiSunBounce,
                            "get_gi_sun_bounce" => HostFn::GetGiSunBounce,
                            "set_gi_ground" => HostFn::SetGiGround,
                            "get_gi_ground" => HostFn::GetGiGround,
                            "set_gi_albedo" => HostFn::SetGiAlbedo,
                            "get_gi_albedo" => HostFn::GetGiAlbedo,
                            "set_gi_ambient" => HostFn::SetGiAmbient,
                            "get_gi_ambient" => HostFn::GetGiAmbient,
                            "set_gi_range" => HostFn::SetGiRange,
                            "get_gi_range" => HostFn::GetGiRange,
                            "wait" => HostFn::Wait,
                            "mouse_x" => HostFn::MouseX,
                            "mouse_y" => HostFn::MouseY,
                            "mouse_dx" => HostFn::MouseDx,
                            "mouse_dy" => HostFn::MouseDy,
                            "is_mouse_down" => HostFn::IsMouseDown,
                            "is_mouse_just_pressed" => HostFn::IsMouseJustPressed,
                            "gamepad_axis_x" => HostFn::GamepadAxisX,
                            "gamepad_axis_y" => HostFn::GamepadAxisY,
                            "is_gamepad_pressed" => HostFn::IsGamepadPressed,
                            "gamepad_connected" => HostFn::GamepadConnected,
                            "touch_count" => HostFn::TouchCount,
                            "touch_x" => HostFn::TouchX,
                            "touch_y" => HostFn::TouchY,
                            "touch_down" => HostFn::TouchDown,
                            "touch_just_pressed" => HostFn::TouchJustPressed,
                            "overlap_sphere_count" => HostFn::OverlapSphereCount,
                            "overlap_sphere_node" => HostFn::OverlapSphereNode,
                            "overlap_box_count" => HostFn::OverlapBoxCount,
                            "overlap_box_node" => HostFn::OverlapBoxNode,
                            "project_get_num" => HostFn::ProjectGetNum,
                            "project_get_text" => HostFn::ProjectGetText,
                            "project_set_num" => HostFn::ProjectSetNum,
                            "project_set_text" => HostFn::ProjectSetText,
                            "set_bus_volume" => HostFn::SetBusVolume,
                            "get_bus_volume" => HostFn::GetBusVolume,
                            "set_node_audio_volume" => HostFn::SetNodeAudioVolume,
                            "get_fov" => HostFn::GetFov,
                            "get_visible" => HostFn::GetVisible,
                            "get_light_intensity" => HostFn::GetLightIntensity,
                            "vec3_len" => HostFn::Vec3Len,
                            "load_scene_name" => HostFn::LoadSceneName,
                            "instance_scene" => HostFn::InstanceScene,
                            "rand_int" => HostFn::RandInt,
                            "map_len" => HostFn::MapLen,
                            "map_keys" => HostFn::MapKeys,
                            "get_prop_num" => HostFn::GetPropNum,
                            "set_prop_num" => HostFn::SetPropNum,
                            "get_prop_text" => HostFn::GetPropText,
                            "set_prop_text" => HostFn::SetPropText,
                            "create_node" => HostFn::CreateNode,
                            "user_data_path" => HostFn::UserDataPath,
                            "get_material_metallic" => HostFn::GetMaterialMetallic,
                            "get_material_roughness" => HostFn::GetMaterialRoughness,
                            "get_light_range" => HostFn::GetLightRange,
                            "get_light_enabled" => HostFn::GetLightEnabled,
                            "get_audio_volume" => HostFn::GetAudioVolume,
                            "get_anim_playing" => HostFn::GetAnimPlaying,
                            "connect_signal" => HostFn::ConnectSignal,
                            "get_mouse_dx" => HostFn::MouseDx,
                            "get_mouse_dy" => HostFn::MouseDy,
                            "file_write" => HostFn::FileWrite,
                            "file_append" => HostFn::FileAppend,
                            "file_read" => HostFn::FileRead,
                            "file_exists" => HostFn::FileExists,
                            "file_delete" => HostFn::FileDelete,
                            "dir_create" => HostFn::DirCreate,
                            "dir_list" => HostFn::DirList,
                            "node_exists" => HostFn::NodeExists,
                            "get_node_name" => HostFn::GetNodeName,
                            "find_child" => HostFn::FindChild,
                            "add_tag" => HostFn::AddTag,
                            "remove_tag" => HostFn::RemoveTag,
                            "has_tag" => HostFn::HasTag,
                            "get_tag_count" => HostFn::GetTagCount,
                            "get_node_by_tag" => HostFn::GetNodeByTag,
                            "has_prop" => HostFn::HasProp,
                            "call_node" => HostFn::CallNode,
                            _ => {
                                return Err(Diagnostic::error(
                                    callee.span,
                                    format!("unknown host function `{name}`"),
                                ));
                            }
                        };
                        let base = self.next_reg;
                        for a in args {
                            let r = self.alloc_reg(a.span)?;
                            self.compile_expr_into(a, r)?;
                        }
                        self.code
                            .push(encode_abc(Op::HostCall, dst, base, host_fn as u8));
                    }
                    "str_split" | "str_trim" | "str_replace" | "str_lower" | "str_upper"
                    | "str_starts_with" | "str_ends_with" | "str_sub" | "str_index_of"
                    | "str_join" | "parse_num" | "parse_int" | "int_to_str" | "map_remove"
                    | "map_clear" | "lerp_angle" | "move_toward" | "smoothstep" | "unix_time" => {
                        let std_fn = match name.as_str() {
                            "str_split" => StdFn::StrSplit,
                            "str_trim" => StdFn::StrTrim,
                            "str_replace" => StdFn::StrReplace,
                            "str_lower" => StdFn::StrLower,
                            "str_upper" => StdFn::StrUpper,
                            "str_starts_with" => StdFn::StrStartsWith,
                            "str_ends_with" => StdFn::StrEndsWith,
                            "str_sub" => StdFn::StrSub,
                            "str_index_of" => StdFn::StrIndexOf,
                            "str_join" => StdFn::StrJoin,
                            "parse_num" => StdFn::ParseNum,
                            "parse_int" => StdFn::ParseInt,
                            "int_to_str" => StdFn::IntToStr,
                            "map_remove" => StdFn::MapRemove,
                            "map_clear" => StdFn::MapClear,
                            "lerp_angle" => StdFn::LerpAngle,
                            "move_toward" => StdFn::MoveToward,
                            "smoothstep" => StdFn::Smoothstep,
                            "unix_time" => StdFn::UnixTime,
                            _ => unreachable!(),
                        };
                        let base = self.next_reg;
                        for a in args {
                            let r = self.alloc_reg(a.span)?;
                            self.compile_expr_into(a, r)?;
                        }
                        self.code
                            .push(encode_abc(Op::StdCall, dst, base, std_fn as u8));
                    }
                    "map" => {
                        self.code.push(encode_abc(Op::NewMap, dst, 0, 0));
                    }
                    _ if self.struct_lookup.contains_key(name) => {
                        let proto = *self.struct_lookup.get(name).unwrap();
                        let proto_u8 = u8::try_from(proto).map_err(|_| {
                            Diagnostic::error(expr.span, "shape index exceeds bytecode limit")
                        })?;
                        let saved = self.next_reg;
                        let base = self.next_reg;
                        for a in args {
                            let r = self.alloc_reg(a.span)?;
                            self.compile_expr_into(a, r)?;
                        }
                        self.code
                            .push(encode_abc(Op::NewStruct, dst, base, proto_u8));
                        self.next_reg = saved;
                    }
                    _ => {
                        let fn_id = *self.fn_lookup.get(name).ok_or_else(|| {
                            Diagnostic::error(callee.span, format!("undefined function `{name}`"))
                        })?;
                        let fn_id_u8 = u8::try_from(fn_id).map_err(|_| {
                            Diagnostic::error(
                                callee.span,
                                "function index exceeds bytecode call limit",
                            )
                        })?;
                        let base = self.next_reg;
                        for a in args {
                            let r = self.alloc_reg(a.span)?;
                            self.compile_expr_into(a, r)?;
                        }
                        self.code.push(encode_abc(Op::Call, dst, base, fn_id_u8));
                    }
                }
                self.next_reg = saved;
            }
            ExprKind::ListLit(items) => {
                let count = u8::try_from(items.len()).map_err(|_| {
                    Diagnostic::error(expr.span, "list literal exceeds 255 elements")
                })?;
                let saved = self.next_reg;
                let base = self.next_reg;
                for item in items {
                    let r = self.alloc_reg(item.span)?;
                    self.compile_expr_into(item, r)?;
                }
                self.code.push(encode_abc(Op::NewList, dst, base, count));
                self.next_reg = saved;
            }
            ExprKind::Index { object, index } => {
                let saved = self.next_reg;
                let obj_r = self.compile_expr_temp(object)?;
                let idx_r = self.compile_expr_temp(index)?;
                if matches!(self.expr_ty(object)?, Ty::Map) {
                    self.code.push(encode_abc(Op::MapGet, dst, obj_r, idx_r));
                } else {
                    self.code.push(encode_abc(Op::ListGet, dst, obj_r, idx_r));
                }
                self.next_reg = saved;
            }
            ExprKind::Vec3Lit { x, y, z } => {
                let saved = self.next_reg;
                let base = self.alloc_reg(x.span)?;
                let ry = self.alloc_reg(y.span)?;
                let rz = self.alloc_reg(z.span)?;
                self.compile_expr_into(x, base)?;
                self.compile_expr_into(y, ry)?;
                self.compile_expr_into(z, rz)?;
                self.code.push(encode_abc(Op::Vec3New, dst, base, 0));
                self.next_reg = saved;
            }
            ExprKind::Vec2Lit { x, y } => {
                let saved = self.next_reg;
                let base = self.alloc_reg(x.span)?;
                let ry = self.alloc_reg(y.span)?;
                self.compile_expr_into(x, base)?;
                self.compile_expr_into(y, ry)?;
                self.code.push(encode_abc(Op::Vec2New, dst, base, 0));
                self.next_reg = saved;
            }
            ExprKind::ColorLit { r, g, b, a } => {
                let saved = self.next_reg;
                let base = self.alloc_reg(r.span)?;
                let rg = self.alloc_reg(g.span)?;
                let rb = self.alloc_reg(b.span)?;
                let ra = self.alloc_reg(a.span)?;
                self.compile_expr_into(r, base)?;
                self.compile_expr_into(g, rg)?;
                self.compile_expr_into(b, rb)?;
                self.compile_expr_into(a, ra)?;
                self.code.push(encode_abc(Op::ColorNew, dst, base, 0));
                self.next_reg = saved;
            }
            ExprKind::MapLit(entries) => {
                let saved = self.next_reg;
                self.code.push(encode_abc(Op::NewMap, dst, 0, 0));
                for (k, v) in entries {
                    let kr = self.compile_expr_temp(k)?;
                    let vr = self.compile_expr_temp(v)?;
                    self.code.push(encode_abc(Op::MapSet, dst, kr, vr));
                }
                self.next_reg = saved;
            }
            ExprKind::Field { object, field } => {
                let saved = self.next_reg;
                if let ExprKind::Ident(name) = &object.kind {
                    if self.typed.enums.get(name).is_some_and(|vs| vs.contains_key(field)) {
                        let key = format!("{name}.{field}");
                        if let Some(&g) = self.global_lookup.get(&key) {
                            self.code.push(encode_abx(Op::LoadGlobal, dst, g));
                            self.next_reg = saved;
                            return Ok(());
                        }
                    }
                }
                let obj_r = self.compile_expr_temp(object)?;
                match self.expr_ty(object)? {
                    Ty::Vec2 | Ty::Vec3 | Ty::Color => {
                        let idx = match field.as_str() {
                            "x" | "r" => 0,
                            "y" | "g" => 1,
                            "z" | "b" => 2,
                            "a" => 3,
                            _ => {
                                return Err(Diagnostic::error(
                                    expr.span,
                                    format!("unknown vector field `{field}`"),
                                ));
                            }
                        };
                        self.code.push(encode_abc(Op::SimdField, dst, obj_r, idx));
                    }
                    Ty::Struct(_) => {
                        let slot = self.struct_field_index(object, field, expr.span)?;
                        self.code.push(encode_abc(Op::StructGet, dst, obj_r, slot));
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            expr.span,
                            format!("unknown field `{field}`"),
                        ));
                    }
                }
                self.next_reg = saved;
            }
        }
        Ok(())
    }
}
