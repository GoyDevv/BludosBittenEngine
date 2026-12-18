use crate::RenderError;
use naga::back::{glsl, spv};
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

pub struct CompiledShader {
    pub spirv: Vec<u32>,
    pub glsl_vs: String,
    pub glsl_fs: String,
}

fn parse_and_validate_wgsl(
    source: &str,
) -> Result<(naga::Module, naga::valid::ModuleInfo), RenderError> {
    let module = wgsl::parse_str(source)
        .map_err(|e| RenderError::ShaderCompile(e.emit_to_string(source)))?;
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES);
    let info = validator
        .validate(&module)
        .map_err(|e| RenderError::ShaderCompile(format!("{:?}", e)))?;
    Ok((module, info))
}

fn write_spirv(
    module: &naga::Module,
    info: &naga::valid::ModuleInfo,
) -> Result<Vec<u32>, RenderError> {
    let spv_opts = spv::Options {
        flags: spv::WriterFlags::ADJUST_COORDINATE_SPACE,
        ..Default::default()
    };
    spv::write_vec(module, info, &spv_opts, None)
        .map_err(|e| RenderError::ShaderCompile(format!("{:?}", e)))
}

pub fn compile_wgsl_spirv(source: &str) -> Result<Vec<u32>, RenderError> {
    let (module, info) = parse_and_validate_wgsl(source)?;
    write_spirv(&module, &info)
}

pub fn compile_wgsl(
    source: &str,
    vs_entry: &str,
    fs_entry: &str,
) -> Result<CompiledShader, RenderError> {
    let (module, info) = parse_and_validate_wgsl(source)?;
    let spirv = write_spirv(&module, &info)?;

    let glsl_vs = compile_glsl_stage(&module, &info, naga::ShaderStage::Vertex, vs_entry)?;
    let glsl_fs = compile_glsl_stage(&module, &info, naga::ShaderStage::Fragment, fs_entry)?;

    Ok(CompiledShader {
        spirv,
        glsl_vs,
        glsl_fs,
    })
}

fn compile_glsl_stage(
    module: &naga::Module,
    info: &naga::valid::ModuleInfo,
    stage: naga::ShaderStage,
    entry_point: &str,
) -> Result<String, RenderError> {
    let mut out = String::new();
    let opts = glsl::Options {
        version: glsl::Version::Embedded {
            version: 300,
            is_webgl: false,
        },
        ..Default::default()
    };
    let pipe = glsl::PipelineOptions {
        shader_stage: stage,
        entry_point: entry_point.to_string(),
        multiview: None,
    };
    let mut writer = glsl::Writer::new(
        &mut out,
        module,
        info,
        &opts,
        &pipe,
        naga::proc::BoundsCheckPolicies::default(),
    )
    .map_err(|e| RenderError::ShaderCompile(format!("{:?}", e)))?;
    writer
        .write()
        .map_err(|e| RenderError::ShaderCompile(format!("{:?}", e)))?;
    Ok(out)
}

pub const TRIANGLE_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(0.0, -0.6),
        vec2<f32>(0.6, 0.6),
        vec2<f32>(-0.6, 0.6)
    );
    var colors = array<vec3<f32>, 3>(
        vec3<f32>(1.0, 0.25, 0.2),
        vec3<f32>(0.2, 0.9, 0.4),
        vec3<f32>(0.2, 0.5, 1.0)
    );
    var out: VsOut;
    out.pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.color = colors[vid];
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::{TRIANGLE_WGSL, compile_wgsl, compile_wgsl_spirv};

    #[test]
    fn naga_compiles_triangle_to_spirv_and_gles300() {
        let compiled = compile_wgsl(TRIANGLE_WGSL, "vs_main", "fs_main").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
    }

    #[test]
    fn naga_compiles_storage_buffer_to_spirv_without_gles() {
        let ssbo_wgsl = r#"
@group(0) @binding(7) var<storage, read> buf: array<vec4<f32>>;

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    return buf[vid];
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return buf[0u];
}
"#;
        let spirv = compile_wgsl_spirv(ssbo_wgsl).unwrap();
        assert_eq!(spirv.first().copied(), Some(0x0723_0203));
        assert!(spirv.len() > 5);
    }
}
