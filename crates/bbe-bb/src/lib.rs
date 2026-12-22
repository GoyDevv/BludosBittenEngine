#![deny(warnings)]

pub mod ast;
pub mod bytecode;
pub mod compiler;
pub mod fmt;
pub mod heap;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod typeck;
pub mod value;
pub mod vm;

pub use compiler::compile_source;
pub use fmt::format_source;
pub use span::{Diagnostic, LineIndex, Severity, Span};
pub use value::Value;
pub use vm::{HostCommand, Vm, VmError};


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditableVarKind {
    Number,
    Bool,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditableScriptVar {
    pub name: String,
    pub default_value: String,
    pub kind: EditableVarKind,
}

pub fn extract_editable_script_vars(src: &str) -> Vec<EditableScriptVar> {
    let mut out = Vec::new();
    let mut brace_depth: i32 = 0;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let open_b = trimmed.bytes().filter(|&b| b == b'{').count() as i32;
        let close_b = trimmed.bytes().filter(|&b| b == b'}').count() as i32;
        if brace_depth == 0 && !trimmed.is_empty() && !trimmed.starts_with("//") && !trimmed.starts_with('#') {
            let rest = if let Some(r) = trimmed.strip_prefix("mut ") {
                Some(r)
            } else if let Some(r) = trimmed.strip_prefix("bite ") {
                Some(r)
            } else if let Some(r) = trimmed.strip_prefix("var ") {
                Some(r)
            } else if let Some(r) = trimmed.strip_prefix("let mut ") {
                Some(r)
            } else {
                None
            };
            if let Some(decl) = rest {
                if let Some((lhs, rhs)) = decl.split_once('=') {
                    let name = lhs
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .trim();
                    let val_raw = rhs
                        .split("//")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_end_matches(';')
                        .trim();
                    let valid_ident = !name.is_empty()
                        && name.bytes().enumerate().all(|(idx, b)| {
                            if idx == 0 {
                                b.is_ascii_alphabetic() || b == b'_'
                            } else {
                                b.is_ascii_alphanumeric() || b == b'_'
                            }
                        });
                    if valid_ident && !val_raw.is_empty() {
                        let (kind, default_value) = if val_raw == "true" || val_raw == "false" {
                            (EditableVarKind::Bool, val_raw.to_string())
                        } else if (val_raw.starts_with('"') && val_raw.ends_with('"') && val_raw.len() >= 2)
                            || (val_raw.starts_with('\'') && val_raw.ends_with('\'') && val_raw.len() >= 2)
                        {
                            (EditableVarKind::Text, val_raw[1..val_raw.len() - 1].to_string())
                        } else if val_raw.parse::<f64>().is_ok() {
                            (EditableVarKind::Number, val_raw.to_string())
                        } else {
                            (EditableVarKind::Text, val_raw.to_string())
                        };
                        if !out.iter().any(|v: &EditableScriptVar| v.name == name) {
                            out.push(EditableScriptVar {
                                name: name.to_string(),
                                default_value,
                                kind,
                            });
                        }
                    }
                }
            }
        }
        brace_depth = (brace_depth + open_b - close_b).max(0);
    }
    out
}
