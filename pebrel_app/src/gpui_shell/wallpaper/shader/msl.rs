//! Translate the validated background fragment without changing its source ABI.
#[path = "source.rs"]
mod source;
use anyhow::{Context as _, Result, ensure};
use pebrel_settings::BackgroundEffects;

pub(super) struct Program {
    pub source: String,
    pub entry: String,
    pub animated: bool,
    pub periodic: bool,
}

pub(super) fn compile(settings: &BackgroundEffects) -> Result<Option<Program>> {
    source::load(settings)?.map(|source| translate(&source)).transpose()
}

fn translate(source: &source::Source) -> Result<Program> {
    let mut resources = naga::back::msl::EntryPointResources::default();
    if source.animated {
        resources.resources.insert(
            naga::ResourceBinding { group: 0, binding: 0 },
            naga::back::msl::BindTarget { buffer: Some(0), ..Default::default() },
        );
    }
    let mut options = naga::back::msl::Options {
        lang_version: (2, 1),
        fake_missing_bindings: false,
        ..Default::default()
    };
    options.per_entry_point_map.insert(source.entry.clone(), resources);
    let pipeline = naga::back::msl::PipelineOptions {
        entry_point: Some((naga::ShaderStage::Fragment, source.entry.clone())),
        ..Default::default()
    };
    let (text, reflection) =
        naga::back::msl::write_string(&source.module, &source.info, &options, &pipeline)?;
    ensure!(text.len() <= 256 * 1024, "translated background exceeds 256 KiB");
    let entry = reflection
        .entry_point_names
        .into_iter()
        .next()
        .context("missing translated background entry")??;
    Ok(Program { source: text, entry, animated: source.animated, periodic: source.periodic })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui_shell::shader_source::Language;

    #[test]
    fn native_metal_builtins_keep_the_time_and_parameter_uniform() {
        for text in [
            source::GRAIN,
            include_str!("neon_vortex.wgsl"),
            include_str!("aurora_ribbons.wgsl"),
            include_str!("liquid_silk.wgsl"),
        ] {
            let source = source::validate(text, Language::Wgsl).unwrap();
            let program = translate(&source).unwrap();
            assert_eq!(program.animated, text != source::GRAIN);
            assert!(program.source.contains(&program.entry));
            if program.animated {
                assert!(program.source.contains("[[buffer(0)]]"));
            }
            if crate::platform::shader_underlay::Program::available() {
                crate::platform::shader_underlay::Program::compile(&program.source, &program.entry)
                    .unwrap();
            }
        }
    }

    #[test]
    fn metal_uses_the_shared_resource_and_source_limits() {
        assert!(source::validate("@group(0) @binding(1) var<uniform> data:vec4<f32>; @fragment fn main()->@location(0) vec4<f32>{return data;}", Language::Wgsl).is_err());
        assert!(source::validate(&" ".repeat(64 * 1024 + 1), Language::Wgsl).is_err());
        let disabled =
            BackgroundEffects { wgsl_path: Some("missing.wgsl".into()), ..Default::default() };
        assert!(compile(&disabled).unwrap().is_none());
    }
}
