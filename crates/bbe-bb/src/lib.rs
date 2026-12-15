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
