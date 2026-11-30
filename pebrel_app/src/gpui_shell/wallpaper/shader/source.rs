//! One source limit and fragment ABI serve each native wallpaper compiler.
use crate::gpui_shell::shader_source::{self, Language, SOURCE_LIMIT};
use anyhow::{Context as _, Result, anyhow, ensure};
use pebrel_settings::{BackgroundEffectRequest, BackgroundEffects};
use std::io::Read;

pub(super) const GRAIN: &str = r#"
@fragment
fn main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let grain = fract(sin(dot(position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    return vec4<f32>(vec3<f32>(0.18, 0.22, 0.29) + vec3<f32>(grain * 0.015), 1.0);
}
"#;

pub(super) struct Source {
    pub module: naga::Module,
    pub info: naga::valid::ModuleInfo,
    pub entry: String,
    pub animated: bool,
    pub periodic: bool,
}

pub(super) fn load(settings: &BackgroundEffects) -> Result<Option<Source>> {
    let request = settings.request().map_err(|error| anyhow!(error))?;
    let mut language = Language::Wgsl;
    let (source, periodic) = match request {
        BackgroundEffectRequest::Disabled => return Ok(None),
        BackgroundEffectRequest::Grain => (GRAIN.to_owned(), false),
        BackgroundEffectRequest::NeonVortex => (include_str!("neon_vortex.wgsl").to_owned(), true),
        BackgroundEffectRequest::AuroraRibbons => {
            (include_str!("aurora_ribbons.wgsl").to_owned(), true)
        },
        BackgroundEffectRequest::LiquidSilk => (include_str!("liquid_silk.wgsl").to_owned(), true),
        BackgroundEffectRequest::Wgsl(path) => {
            let path = pebrel_settings::settings_dir().join(path);
            language = Language::for_path(&path);
            let file = std::fs::File::open(path).context("open background shader")?;
            ensure!(file.metadata()?.is_file(), "background shader must be a regular file");
            let mut bytes = Vec::new();
            file.take((SOURCE_LIMIT + 1) as u64).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= SOURCE_LIMIT, "background shader exceeds 64 KiB");
            (String::from_utf8(bytes).context("background shader must use UTF-8")?, false)
        },
    };
    let mut validated = validate(&source, language)?;
    validated.periodic = periodic;
    Ok(Some(validated))
}

pub(super) fn validate(source: &str, language: Language) -> Result<Source> {
    let module = shader_source::background(source, language)?;
    let vec4 = |ty: naga::Handle<naga::Type>| {
        matches!(
            module.types[ty].inner,
            naga::TypeInner::Vector {
                size: naga::VectorSize::Quad,
                scalar: naga::Scalar { kind: naga::ScalarKind::Float, width: 4 }
            }
        )
    };
    let mut animated = false;
    for (_, variable) in module.global_variables.iter() {
        if variable.binding.is_none() && variable.space == naga::AddressSpace::Private {
            continue;
        }
        let block = vec4(variable.ty)
            || matches!(&module.types[variable.ty].inner,
            naga::TypeInner::Struct { members, span: 16 }
                if members.len() == 1 && members[0].offset == 0 && vec4(members[0].ty));
        ensure!(
            !animated
                && block
                && variable.space == naga::AddressSpace::Uniform
                && variable.binding == Some(naga::ResourceBinding { group: 0, binding: 0 }),
            "background ABI admits only one 16-byte uniform at group 0 / binding 0"
        );
        animated = true;
    }
    ensure!(module.entry_points.len() == 1, "one fragment entry is required");
    let entry = &module.entry_points[0];
    ensure!(entry.stage == naga::ShaderStage::Fragment, "background entry must be a fragment");
    let output = entry.function.result.as_ref().context("missing fragment color")?;
    let color = |ty, binding: &Option<naga::Binding>| {
        vec4(ty) && matches!(binding, Some(naga::Binding::Location { location: 0, .. }))
    };
    let valid_output = match &module.types[output.ty].inner {
        naga::TypeInner::Struct { members, .. } => {
            members.len() == 1 && color(members[0].ty, &members[0].binding)
        },
        _ => color(output.ty, &output.binding),
    };
    ensure!(valid_output, "one location 0 vec4 color is required");
    ensure!(entry.function.arguments.len() <= 1, "only position input is admitted");
    let position = |ty, binding: &Option<naga::Binding>| {
        vec4(ty) && matches!(binding, Some(naga::Binding::BuiltIn(naga::BuiltIn::Position { .. })))
    };
    for argument in &entry.function.arguments {
        let valid = match &module.types[argument.ty].inner {
            naga::TypeInner::Struct { members, .. } => {
                members.len() == 1 && position(members[0].ty, &members[0].binding)
            },
            _ => position(argument.ty, &argument.binding),
        };
        ensure!(valid, "only position input is admitted");
    }
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|error| anyhow!(error.to_string()))?;
    let entry = entry.name.clone();
    Ok(Source { module, info, entry, animated, periodic: false })
}
