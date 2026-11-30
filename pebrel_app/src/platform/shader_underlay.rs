//! Native procedural wallpaper resources; callers own source selection and cadence.
#[cfg(all(target_os = "macos", feature = "shader-background"))]
mod macos;
#[cfg(all(target_os = "macos", feature = "shader-background"))]
pub(crate) use macos::{Frame, Program, Target};

#[cfg(not(all(target_os = "macos", feature = "shader-background")))]
mod unavailable {
    use std::sync::Arc;
    pub(crate) struct Program;
    pub(crate) struct Target;
    pub(crate) struct Frame;
    impl Program {
        pub(crate) fn available() -> bool {
            false
        }
        pub(crate) fn compile(_: &str, _: &str) -> anyhow::Result<Self> {
            anyhow::bail!("native procedural wallpaper is unavailable")
        }
    }
    impl Target {
        pub(crate) fn new(
            _: Arc<Program>,
            _: &gpui::StreamImageBudgets,
            _: &gpui::Window,
        ) -> anyhow::Result<Self> {
            anyhow::bail!("native procedural wallpaper is unavailable")
        }
        pub(crate) fn arrange(&self, _: &super::super::video_underlay::Layout, _: &gpui::Window) {}
        pub(crate) fn active(&self) -> bool {
            false
        }
        pub(crate) fn set_enabled(&self, _: bool) {}
        pub(crate) fn frame(&self) -> Frame {
            Frame
        }
    }
    impl Frame {
        pub(crate) async fn render(self, _: [f32; 4]) -> anyhow::Result<()> {
            anyhow::bail!("native procedural wallpaper is unavailable")
        }
    }
}
#[cfg(not(all(target_os = "macos", feature = "shader-background")))]
pub(crate) use unavailable::{Frame, Program, Target};
