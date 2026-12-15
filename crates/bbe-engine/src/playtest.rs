use bbe_bb::bytecode::CompiledModule;
use bbe_bb::heap::ObjKind;
use bbe_bb::{Diagnostic, LineIndex, Value, Vm, VmError, compile_source};

const DEFAULT_ROTATION_DEG_PER_SEC: f32 = 45.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaytestState {
    Stopped,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformSnapshot {
    pub id: u64,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaytestTickOutput {
    pub script_result: Option<String>,
    pub elapsed_secs: f32,
    pub rotation_delta_y_deg: f32,
}

pub struct PlaytestSession {
    state: PlaytestState,
    module: CompiledModule,
    vm: Vm,
    snapshots: Vec<TransformSnapshot>,
    elapsed_secs: f32,
    on_update_arity: Option<u8>,
    main_arity: Option<u8>,
}

impl PlaytestSession {
    pub fn start(
        script_source: &str,
        snapshots: Vec<TransformSnapshot>,
    ) -> Result<Self, String> {
        let module = compile_source(script_source)
            .map_err(|diags| format_diagnostics(script_source, &diags))?;

        let on_update_arity = module
            .fn_lookup
            .get("on_update")
            .map(|&id| module.functions[id as usize].arity);
        let main_arity = module
            .fn_lookup
            .get("main")
            .map(|&id| module.functions[id as usize].arity);

        let mut vm = Vm::new(module.clone());
        if main_arity == Some(0) {
            vm.call("main", &[])
                .map_err(|err| format_vm_error("main", err))?;
        }

        Ok(Self {
            state: PlaytestState::Running,
            module,
            vm,
            snapshots,
            elapsed_secs: 0.0,
            on_update_arity,
            main_arity,
        })
    }

    pub fn state(&self) -> PlaytestState {
        self.state
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed_secs
    }

    pub fn module(&self) -> &CompiledModule {
        &self.module
    }

    pub fn snapshots(&self) -> &[TransformSnapshot] {
        &self.snapshots
    }

    pub fn step(&mut self, dt: f32) -> Result<PlaytestTickOutput, String> {
        if self.state != PlaytestState::Running {
            return Err("playtest session is not running".to_owned());
        }

        let clamped_dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        self.elapsed_secs += clamped_dt;

        let value = if let Some(arity) = self.on_update_arity {
            match arity {
                0 => Some(
                    self.vm
                        .call("on_update", &[])
                        .map_err(|err| format_vm_error("on_update", err))?,
                ),
                1 => Some(
                    self.vm
                        .call("on_update", &[Value::from_f64(f64::from(clamped_dt))])
                        .map_err(|err| format_vm_error("on_update", err))?,
                ),
                2 => Some(
                    self.vm
                        .call(
                            "on_update",
                            &[
                                Value::from_f64(f64::from(clamped_dt)),
                                Value::from_f64(f64::from(self.elapsed_secs)),
                            ],
                        )
                        .map_err(|err| format_vm_error("on_update", err))?,
                ),
                other => {
                    return Err(format!(
                        "unsupported on_update arity {other}: expected 0, 1, or 2 parameters"
                    ));
                }
            }
        } else if self.main_arity == Some(0) {
            Some(
                self.vm
                    .call("main", &[])
                    .map_err(|err| format_vm_error("main", err))?,
            )
        } else {
            None
        };

        let (script_result, rotation_speed_deg_per_sec) = match value {
            Some(val) => (
                format_value(&self.vm, val),
                extract_rotation_speed(val).unwrap_or(DEFAULT_ROTATION_DEG_PER_SEC),
            ),
            None => (None, DEFAULT_ROTATION_DEG_PER_SEC),
        };

        Ok(PlaytestTickOutput {
            script_result,
            elapsed_secs: self.elapsed_secs,
            rotation_delta_y_deg: rotation_speed_deg_per_sec * clamped_dt,
        })
    }

    pub fn stop(mut self) -> Vec<TransformSnapshot> {
        self.state = PlaytestState::Stopped;
        self.snapshots
    }
}

pub(crate) fn format_diagnostics(source: &str, diagnostics: &[Diagnostic]) -> String {
    let index = LineIndex::new(source);
    diagnostics
        .iter()
        .map(|diag| {
            let (line, col) = index.line_col(diag.span.start);
            format!("{line}:{col}: {}", diag.message)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_vm_error(entry: &str, err: VmError) -> String {
    match err {
        VmError::FunctionNotFound(name) => format!("runtime error in {entry}: function '{name}' not found"),
        VmError::DivisionByZero => format!("runtime error in {entry}: division by zero"),
        VmError::IndexOutOfBounds => format!("runtime error in {entry}: index out of bounds"),
        VmError::InvalidOpcode(op) => format!("runtime error in {entry}: invalid opcode {op}"),
    }
}

fn extract_rotation_speed(value: Value) -> Option<f32> {
    if value.is_f64() {
        let speed = value.as_f64_unchecked();
        if speed.is_finite() {
            return Some(speed as f32);
        }
        None
    } else if value.is_i32() {
        Some(value.as_i32_unchecked() as f32)
    } else {
        None
    }
}

fn format_value(vm: &Vm, value: Value) -> Option<String> {
    if value == Value::NIL {
        None
    } else if value.is_bool() {
        Some(value.as_bool_unchecked().to_string())
    } else if value.is_i32() {
        Some(value.as_i32_unchecked().to_string())
    } else if value.is_f64() {
        Some(format!("{}", value.as_f64_unchecked()))
    } else if let Some(handle) = value.as_handle() {
        match vm.heap.get(handle) {
            Some(ObjKind::String(text)) => Some(text.clone()),
            Some(ObjKind::List(items)) => Some(format!("list(len={})", items.len())),
            None => Some("object".to_owned()),
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshots() -> Vec<TransformSnapshot> {
        vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, 1.5, -3.0],
                rotation_deg: [10.0, 20.0, 30.0],
                scale: [1.0, 1.0, 1.0],
            },
            TransformSnapshot {
                id: 2,
                position: [4.25, 0.0, 2.5],
                rotation_deg: [0.0, 90.0, 0.0],
                scale: [2.0, 2.0, 2.0],
            },
        ]
    }

    #[test]
    fn valid_script_with_on_update_steps_and_restores_snapshots() {
        let script = r#"
fn main() -> i32 {
    bite init = 1
    return init
}

fn on_update(dt: f64) -> f64 {
    bite speed = 90.0
    return speed
}
"#;
        let original = sample_snapshots();
        let mut session = PlaytestSession::start(script, original.clone()).unwrap();
        assert_eq!(session.state(), PlaytestState::Running);

        let tick1 = session.step(0.5).unwrap();
        assert_eq!(tick1.script_result.as_deref(), Some("90"));
        assert!((tick1.elapsed_secs - 0.5).abs() < 1e-6);
        assert!((tick1.rotation_delta_y_deg - 45.0).abs() < 1e-5);

        let tick2 = session.step(0.25).unwrap();
        assert_eq!(tick2.script_result.as_deref(), Some("90"));
        assert!((tick2.elapsed_secs - 0.75).abs() < 1e-6);
        assert!((tick2.rotation_delta_y_deg - 22.5).abs() < 1e-5);

        let restored = session.stop();
        assert_eq!(restored, original);
    }

    #[test]
    fn valid_script_with_main_only_uses_main_on_step() {
        let script = r#"
fn main() -> i32 {
    bite mut speed = 30
    speed = speed + 30
    return speed
}
"#;
        let original = sample_snapshots();
        let mut session = PlaytestSession::start(script, original.clone()).unwrap();

        let tick = session.step(0.5).unwrap();
        assert_eq!(tick.script_result.as_deref(), Some("60"));
        assert!((tick.rotation_delta_y_deg - 30.0).abs() < 1e-5);

        assert_eq!(session.stop(), original);
    }

    #[test]
    fn void_script_uses_default_rotation_speed() {
        let script = r#"
fn on_update(dt: f64) {
    bite unused = dt
}
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).unwrap();
        let tick = session.step(1.0).unwrap();
        assert_eq!(tick.script_result, None);
        assert!((tick.rotation_delta_y_deg - 45.0).abs() < 1e-5);
    }

    #[test]
    fn invalid_syntax_rejected_with_line_and_col() {
        let bad_syntax = "fn main() -> i32 {\n    bite x = \n}\n";
        let err = match PlaytestSession::start(bad_syntax, Vec::new()) {
            Ok(_) => panic!("expected syntax error"),
            Err(err) => err,
        };
        assert!(err.contains(':'), "expected line:col format, got: {err}");
        let mut parts = err.splitn(3, ':');
        let line: u32 = parts.next().unwrap().parse().unwrap();
        let col: u32 = parts.next().unwrap().parse().unwrap();
        assert!(line >= 1);
        assert!(col >= 1);
    }

    #[test]
    fn invalid_type_error_rejected_with_line_and_col() {
        let bad_types = "fn main() -> i32 {\n    bite x = 10\n    x = 20\n    return x\n}\n";
        let err = match PlaytestSession::start(bad_types, Vec::new()) {
            Ok(_) => panic!("expected type error"),
            Err(err) => err,
        };
        assert!(err.starts_with("3:"), "expected error on line 3, got: {err}");
        assert!(err.contains("cannot assign to immutable binding"));
    }

    #[test]
    fn runtime_division_by_zero_is_reported() {
        let div_zero = "fn main() -> i32 {\n    return 10 / 0\n}\n";
        let err = match PlaytestSession::start(div_zero, Vec::new()) {
            Ok(_) => panic!("expected runtime error"),
            Err(err) => err,
        };
        assert!(err.contains("division by zero"));
    }
}
