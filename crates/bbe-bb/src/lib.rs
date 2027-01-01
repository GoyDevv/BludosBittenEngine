#![deny(warnings)]

pub mod ast;
pub mod bytecode;
pub mod compiler;
pub mod fields;
pub mod fmt;
pub mod heap;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod typeck;
pub mod value;
pub mod vm;

pub use compiler::{compile_source, compile_source_named};
pub use fmt::format_source;
pub use span::{Diagnostic, LineIndex, Severity, Span};
pub use value::Value;
pub use ast::ExportHint;
pub use vm::{HostCommand, HostGiState, Vm, VmError};


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditableVarKind {
    Number,
    Bool,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditableScriptVar {
    pub name: String,
    pub default_value: String,
    pub kind: EditableVarKind,
    pub hint: Option<ExportHint>,
}

pub fn extract_editable_script_vars(src: &str) -> Vec<EditableScriptVar> {
    let mut out = Vec::new();
    let mut brace_depth: i32 = 0;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let open_b = trimmed.bytes().filter(|&b| b == b'{').count() as i32;
        let close_b = trimmed.bytes().filter(|&b| b == b'}').count() as i32;
        if brace_depth == 0 && !trimmed.is_empty() && !trimmed.starts_with("//") && !trimmed.starts_with('#') {
            let stripped = trimmed.strip_prefix("export ").unwrap_or(trimmed);
            let rest = if let Some(r) = stripped.strip_prefix("let mut ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("bite mut ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("var mut ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("mut ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("bite ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("var ") {
                Some(r)
            } else if let Some(r) = stripped.strip_prefix("lock ") {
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
                    let rhs_trimmed = rhs.trim();
                    let val_raw = if rhs_trimmed.starts_with('"') || rhs_trimmed.starts_with('\'') {
                        let q = rhs_trimmed.as_bytes()[0] as char;
                        if let Some(end_q) = rhs_trimmed[1..].find(q) {
                            &rhs_trimmed[..=end_q + 1]
                        } else {
                            rhs_trimmed.trim_end_matches(';').trim()
                        }
                    } else {
                        rhs_trimmed
                            .split("//")
                            .next()
                            .unwrap_or("")
                            .trim()
                            .trim_end_matches(';')
                            .trim()
                    };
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
                            let hint = parse_export_hint_from_line(trimmed);
                            out.push(EditableScriptVar {
                                name: name.to_string(),
                                default_value,
                                kind,
                                hint,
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

pub fn apply_editable_script_var_overrides(
    src: &str,
    overrides: &[(String, String)],
) -> String {
    if overrides.is_empty() {
        return src.to_string();
    }
    let mut out_lines = Vec::new();
    let mut brace_depth: i32 = 0;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let open_b = trimmed.bytes().filter(|&b| b == b'{').count() as i32;
        let close_b = trimmed.bytes().filter(|&b| b == b'}').count() as i32;
        let mut replaced = None;
        if brace_depth == 0 && !trimmed.is_empty() && !trimmed.starts_with("//") && !trimmed.starts_with('#') {
            let prefixes = ["let mut ", "bite mut ", "var mut ", "mut ", "bite ", "var "];
            for pfx in prefixes {
                if let Some(decl) = trimmed.strip_prefix(pfx) {
                    if let Some((lhs, rhs)) = decl.split_once('=') {
                        let name = lhs.split(':').next().unwrap_or("").trim();
                        if let Some((_, new_val)) = overrides.iter().find(|(k, _)| k == name) {
                            let indent_len = raw_line.len() - raw_line.trim_start().len();
                            let indent = &raw_line[..indent_len];
                            let has_semi = rhs.trim_end().ends_with(';');
                            let rhs_trim = rhs.trim();
                            let formatted = if rhs_trim.starts_with('"') {
                                format!("\"{}\"", new_val.replace('"', "\\\""))
                            } else if rhs_trim.starts_with('\'') {
                                format!("'{}'", new_val.replace('\'', "\\'"))
                            } else {
                                new_val.trim().to_string()
                            };
                            let semi = if has_semi { ";" } else { "" };
                            replaced = Some(format!("{indent}{pfx}{lhs}= {formatted}{semi}"));
                        }
                    }
                    break;
                }
            }
        }
        if let Some(line) = replaced {
            out_lines.push(line);
        } else {
            out_lines.push(raw_line.to_string());
        }
        brace_depth = (brace_depth + open_b - close_b).max(0);
    }
    let mut joined = out_lines.join("\n");
    if src.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn parse_export_hint_from_line(line: &str) -> Option<ExportHint> {
    let lower = line.to_ascii_lowercase();
    if let Some(idx) = lower.find("range(") {
        let rest = &line[idx + 6..];
        if let Some(end) = rest.find(')') {
            let inner = &rest[..end];
            let mut parts = inner.split(',');
            let min = parts.next()?.trim().parse::<f64>().ok()?;
            let max = parts.next()?.trim().parse::<f64>().ok()?;
            return Some(ExportHint::Range { min, max });
        }
    }
    if let Some(idx) = lower.find("enum(") {
        let rest = &line[idx + 5..];
        if let Some(end) = rest.find(')') {
            let names = rest[..end]
                .split(',')
                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            return Some(ExportHint::Enum(names));
        }
    }
    if lower.contains("file(") || lower.ends_with(" file") {
        let ext = if let Some(idx) = lower.find("file(") {
            let rest = &line[idx + 5..];
            rest.split(')')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .to_string()
        } else {
            String::new()
        };
        return Some(ExportHint::File { ext });
    }
    if lower.contains(" color") || lower.ends_with("color") {
        return Some(ExportHint::Color);
    }
    if lower.contains(" node") || lower.ends_with("node") {
        return Some(ExportHint::Node);
    }
    None
}
