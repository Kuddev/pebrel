//! 显式启用后才在后台读取和编译；绘制阶段只接收已验证的字节码。
#[cfg(test)]
use crate::gpui_shell::shader_source::Language;
use anyhow::{Context as _, Result, anyhow, ensure};
use pebrel_settings::BackgroundEffects;
use std::sync::Arc;
#[path = "native_compile.rs"]
mod native;
#[path = "source.rs"]
mod source;
use native::compile as native_compile;

pub(super) struct Program {
    pub bytecode: Arc<[u8]>,
    pub animated: bool,
    pub periodic: bool,
}

pub(super) fn compile(settings: &BackgroundEffects) -> Result<Option<Program>> {
    let Some(source) = source::load(settings)? else { return Ok(None) };
    let (hlsl, entry) = translate(&source)?;
    Ok(Some(Program {
        bytecode: native_compile(&hlsl, &entry)?,
        animated: source.animated,
        periodic: source.periodic,
    }))
}

fn translate(source: &source::Source) -> Result<(String, String)> {
    let module = &source.module;
    let info = &source.info;
    let animated = source.animated;
    let mut options = naga::back::hlsl::Options {
        shader_model: naga::back::hlsl::ShaderModel::V5_0,
        fake_missing_bindings: false,
        ..Default::default()
    };
    if animated {
        options.binding_map.insert(
            naga::ResourceBinding { group: 0, binding: 0 },
            naga::back::hlsl::BindTarget { register: 0, ..Default::default() },
        );
    }
    let pipeline = naga::back::hlsl::PipelineOptions {
        entry_point: Some((naga::ShaderStage::Fragment, source.entry.clone())),
    };
    let mut hlsl = String::new();
    let reflection = naga::back::hlsl::Writer::new(&mut hlsl, &options, &pipeline)
        .write(module, info, None)
        .map_err(|error| anyhow!(error.to_string()))?;
    ensure!(hlsl.len() <= 256 * 1024, "translated background exceeds 256 KiB");
    let name = reflection
        .entry_point_names
        .into_iter()
        .next()
        .context("missing translated entry")?
        .map_err(|error| anyhow!("{error:?}"))?;
    Ok((hlsl, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui_shell::shader_source::SOURCE_LIMIT;

    fn translate(text: &str) -> Result<(String, String, bool)> {
        let source = source::validate(text, Language::Wgsl)?;
        let (hlsl, entry) = super::translate(&source)?;
        Ok((hlsl, entry, source.animated))
    }

    #[test]
    fn builtins_translate_with_the_declared_time_abi() {
        assert!(!translate(source::GRAIN).unwrap().2);
        for source in [
            include_str!("neon_vortex.wgsl"),
            include_str!("aurora_ribbons.wgsl"),
            include_str!("liquid_silk.wgsl"),
        ] {
            let (hlsl, entry, animated) = translate(source).unwrap();
            assert!(animated);
            assert!(hlsl.contains("register(b0)"));
            assert!(native_compile(&hlsl, &entry).unwrap().starts_with(b"DXBC"));
        }
    }

    #[test]
    fn disabled_custom_source_is_never_opened() {
        let settings =
            BackgroundEffects { wgsl_path: Some("missing.wgsl".into()), ..Default::default() };
        assert!(compile(&settings).unwrap().is_none());
    }

    #[test]
    fn invalid_binding_and_excess_source_are_rejected() {
        assert!(translate(&" ".repeat(SOURCE_LIMIT + 1)).is_err());
        assert!(translate("@group(0) @binding(1) var<uniform> data:vec4<f32>; @fragment fn main()->@location(0) vec4<f32>{return data;}").is_err());
        assert!(translate("@group(0) @binding(0) var<uniform> data:mat4x4<f32>; @fragment fn main()->@location(0) vec4<f32>{return data[0];}").is_err());
    }
}
