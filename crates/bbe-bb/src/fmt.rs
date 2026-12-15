use crate::ast::{BinOp, Expr, ExprKind, FnDecl, Item, Program, Stmt, StmtKind, TypeAnn, UnaryOp};
use crate::lexer::lex;
use crate::parser::parse;
use crate::span::Diagnostic;

pub fn format_source(src: &str) -> Result<String, Vec<Diagnostic>> {
    let tokens = lex(src);
    let prog = parse(src, &tokens)?;
    Ok(fmt_program(&prog))
}

fn fmt_program(prog: &Program) -> String {
    let mut out = String::new();
    for (idx, item) in prog.items.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        match item {
            Item::Fn(f) => fmt_fn(&mut out, f),
            Item::Struct(s) => {
                out.push_str(&format!("struct {} {{\n", s.name));
                for field in &s.fields {
                    out.push_str(&format!("    {}: {},\n", field.name, fmt_ty(&field.ty)));
                }
                out.push_str("}\n");
            }
        }
    }
    out
}

fn fmt_fn(out: &mut String, f: &FnDecl) {
    out.push_str(&format!("fn {}(", f.name));
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("{}: {}", p.name, fmt_ty(&p.ty)));
    }
    out.push(')');
    if f.ret != TypeAnn::Void {
        out.push_str(&format!(" -> {}", fmt_ty(&f.ret)));
    }
    out.push_str(" {\n");
    for s in &f.body {
        fmt_stmt(out, s, 1);
    }
    out.push_str("}\n");
}

fn fmt_stmt(out: &mut String, s: &Stmt, indent: usize) {
    let pad = "    ".repeat(indent);
    match &s.kind {
        StmtKind::Let {
            name,
            mutable,
            ty,
            init,
        } => {
            let kw = if *mutable { "bite mut" } else { "bite" };
            let ty_str = ty
                .as_ref()
                .map(|t| format!(": {}", fmt_ty(t)))
                .unwrap_or_default();
            out.push_str(&format!("{}{} {}{} = {}\n", pad, kw, name, ty_str, fmt_expr(init)));
        }
        StmtKind::Assign { target, value } => {
            out.push_str(&format!("{}{} = {}\n", pad, fmt_expr(target), fmt_expr(value)));
        }
        StmtKind::If {
            cond,
            then_block,
            else_block,
        } => {
            out.push_str(&format!("{}if {} {{\n", pad, fmt_expr(cond)));
            for st in then_block {
                fmt_stmt(out, st, indent + 1);
            }
            if let Some(eb) = else_block {
                out.push_str(&format!("{}}} else {{\n", pad));
                for st in eb {
                    fmt_stmt(out, st, indent + 1);
                }
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        StmtKind::While { cond, body } => {
            out.push_str(&format!("{}while {} {{\n", pad, fmt_expr(cond)));
            for st in body {
                fmt_stmt(out, st, indent + 1);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        StmtKind::ForRange {
            var,
            start,
            end,
            body,
        } => {
            out.push_str(&format!(
                "{}for {} in {}..{} {{\n",
                pad,
                var,
                fmt_expr(start),
                fmt_expr(end)
            ));
            for st in body {
                fmt_stmt(out, st, indent + 1);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        StmtKind::Repeat { count, body } => {
            out.push_str(&format!("{}repeat {} times {{\n", pad, fmt_expr(count)));
            for st in body {
                fmt_stmt(out, st, indent + 1);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        StmtKind::Return(opt) => {
            if let Some(e) = opt {
                out.push_str(&format!("{}return {}\n", pad, fmt_expr(e)));
            } else {
                out.push_str(&format!("{}return\n", pad));
            }
        }
        StmtKind::Expr(e) => {
            out.push_str(&format!("{}{}\n", pad, fmt_expr(e)));
        }
    }
}

fn fmt_expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(v) => v.to_string(),
        ExprKind::Float(v) => format!("{:?}", v),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Str(s) => format!("\"{}\"", s),
        ExprKind::Nil => "nil".to_string(),
        ExprKind::Ident(n) => n.clone(),
        ExprKind::Unary { op, expr } => match op {
            UnaryOp::Neg => format!("-{}", fmt_expr(expr)),
            UnaryOp::Not => format!("not {}", fmt_expr(expr)),
        },
        ExprKind::Binary { op, left, right } => {
            let op_str = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Mod => "%",
                BinOp::Eq => "==",
                BinOp::Neq => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "and",
                BinOp::Or => "or",
            };
            format!("({} {} {})", fmt_expr(left), op_str, fmt_expr(right))
        }
        ExprKind::Call { callee, args } => {
            let arg_strs: Vec<String> = args.iter().map(fmt_expr).collect();
            format!("{}({})", fmt_expr(callee), arg_strs.join(", "))
        }
        ExprKind::Field { object, field } => format!("{}.{}", fmt_expr(object), field),
        ExprKind::Index { object, index } => format!("{}[{}]", fmt_expr(object), fmt_expr(index)),
        ExprKind::ListLit(items) => {
            let strs: Vec<String> = items.iter().map(fmt_expr).collect();
            format!("[{}]", strs.join(", "))
        }
        ExprKind::Vec3Lit { x, y, z } => {
            format!("Vec3({}, {}, {})", fmt_expr(x), fmt_expr(y), fmt_expr(z))
        }
    }
}

fn fmt_ty(t: &TypeAnn) -> String {
    match t {
        TypeAnn::I32 => "i32".into(),
        TypeAnn::F64 => "f64".into(),
        TypeAnn::Bool => "bool".into(),
        TypeAnn::Str => "str".into(),
        TypeAnn::Vec3 => "Vec3".into(),
        TypeAnn::Void => "void".into(),
        TypeAnn::List(inner) => format!("List<{}>", fmt_ty(inner)),
        TypeAnn::Named(n) => n.clone(),
    }
}
