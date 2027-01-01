//! 平台闸门层。
//!
//! 目的是让业务代码不再自己写 `#[cfg(windows)]`。三平台的差异全部收在
//! 这里的子模块中，对外只暴露平台无关的签名。
//!
//! 设计裁定：**不用 trait 对象**。把平台差异塞进一个二十来个方法的
//! `dyn` trait 适合运行期替换实现，但在这里使用只会换来强制动态分发
//! 和造假实现的测试负担——平台实现本就是编译期确定的。这里改用「按能力
//! 切模块 + 模块内 `#[cfg]` 分派」，只保留真正值钱的两点：单一入口，以及
//! 能力探测（让 UI 隐藏入口，而不是让功能在别的平台报错）。

#[cfg(feature = "gpui-shell")]
pub(crate) mod acrylic;
pub(crate) mod agent_launch;
pub(crate) mod ai_session_identity;
pub(crate) mod antigravity_annotations;
pub(crate) mod app_icon;
pub(crate) mod appimage;
#[cfg(all(feature = "gpui-shell", feature = "video-background"))]
pub(crate) mod background_media;
pub mod capabilities;

/// Only a clipboard generation already offering text can be retried. A zero
/// sequence means that the caller cannot establish ownership of the snapshot.
#[cfg(windows)]
pub(crate) fn clipboard_text_sequence() -> Option<u32> {
    use windows_sys::Win32::System::DataExchange::{
        GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    };
    const CF_UNICODETEXT: u32 = 13;
    let sequence = unsafe { GetClipboardSequenceNumber() };
    (sequence != 0 && unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } != 0)
        .then_some(sequence)
}

#[cfg(not(windows))]
pub(crate) fn clipboard_text_sequence() -> Option<u32> {
    None
}
pub mod credentials;
pub mod dirs;
pub(crate) mod distribution;
#[cfg(feature = "gpui-shell")]
pub(crate) mod effect_activity;
pub(crate) mod elevation;
pub(crate) mod environment;
pub(crate) mod file_drag;
pub mod file_manager;
#[cfg(feature = "gpui-shell")]
pub(crate) mod file_picker;
pub(crate) mod file_preview;
#[cfg(feature = "gpui-shell")]
pub mod fonts;
#[cfg(feature = "gpui-shell")]
pub(crate) mod global_shortcut;
#[cfg(all(windows, feature = "gpui-shell"))]
pub(crate) mod keyboard;
pub(crate) mod launch_directory;
pub(crate) mod local_paths;
pub mod notifications;
pub(crate) mod pi_session;
#[cfg(feature = "gpui-shell")]
pub(crate) mod pointer;
pub(crate) mod private_file;
#[cfg(windows)]
mod privileged_storage;
pub(crate) mod process;
pub(crate) mod process_output;
pub(crate) mod process_snapshot;
#[cfg(all(windows, feature = "gpui-shell"))]
pub(crate) mod quick_window;
#[cfg(all(feature = "gpui-shell", any(target_os = "macos", target_os = "linux")))]
#[cfg_attr(target_os = "linux", path = "reduced_motion/linux.rs")]
mod reduced_motion;
pub(crate) mod regular_file;
pub(crate) mod serial_port;
#[cfg(feature = "gpui-shell")]
pub(crate) mod session_end;
pub(crate) mod session_storage;
pub mod shell;
pub mod shell_integration;
#[cfg(unix)]
mod sound;
pub(crate) mod ssh_agent;
#[cfg(all(test, target_os = "macos"))]
mod ssh_config_probe_tests;
pub(crate) mod ssh_key_path;
pub mod startup;
#[cfg(all(windows, feature = "gpui-shell"))]
pub(crate) mod status_island;
pub(crate) mod tcp;
#[cfg(unix)]
pub(crate) mod tray_native;
pub(crate) mod update_installation;
pub(crate) mod uri;
#[cfg(feature = "gpui-shell")]
pub(crate) mod video_underlay;
#[cfg(feature = "gpui-shell")]
pub(crate) mod window_capture;
#[cfg(feature = "gpui-shell")]
pub(crate) mod window_chrome;
#[cfg(feature = "gpui-shell")]
pub(crate) mod window_material;
#[cfg(all(unix, feature = "gpui-shell"))]
pub(crate) mod window_visibility;
pub(crate) mod wsl_guest_shell;
pub(crate) mod wsl_hooks;

pub use capabilities::CAPABILITIES;

#[cfg(all(feature = "gpui-shell", any(target_os = "macos", target_os = "linux")))]
pub(crate) use reduced_motion::observe as observe_reduced_motion;
#[cfg(all(feature = "gpui-shell", not(any(target_os = "macos", target_os = "linux"))))]
pub(crate) fn observe_reduced_motion(_: &mut gpui::App) {}

/// Play the system's default notification sound.
///
/// Used for the audible terminal bell (BEL / `\a`), which is the primary
/// "an AI CLI turn finished / needs you" cue when Nebula is focused on a
/// different tab. Throttled internally so a bell-happy program (a build
/// looping BEL, PSReadLine ringing on every ambiguous completion) cannot
/// machine-gun the sound; distinct events a fraction of a second apart still
/// each get one beep.
///
/// The actual playback is handed to a throwaway thread so a wedged audio
/// service can never stall the winit event loop — the same discipline the
/// toast path in [`crate::notify`] follows. False keeps the visual fallback.
pub fn beep() -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Minimum spacing between beeps. Long enough to coalesce a tight BEL
    /// loop into a steady tick rather than a screech, short enough that two
    /// separate turns finishing back to back are still both heard.
    const COOLDOWN: Duration = Duration::from_millis(200);
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    let mut last = {
        // A poisoned lock only means a prior beep thread panicked mid-check;
        // the state is a plain Option, safe to keep using.
        let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        match *last {
            Some((at, accepted)) if at.elapsed() < COOLDOWN => return accepted,
            _ => last,
        }
    };

    #[cfg(windows)]
    let accepted = {
        // MessageBeep(MB_OK) plays the user's configured "Default Beep"
        // sound and returns before it finishes, but we still isolate it on a
        // named worker thread: best-effort by contract, a failure or stall
        // costs the sound, never the terminal.
        std::thread::Builder::new()
            .name("nebula-beep".into())
            .spawn(|| {
                // SAFETY: MessageBeep takes a plain sound-type flag and has no
                // pointer arguments or shared state.
                unsafe {
                    windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(
                        windows_sys::Win32::UI::WindowsAndMessaging::MB_OK,
                    );
                }
            })
            .is_ok()
    };
    #[cfg(unix)]
    let accepted = sound::play();
    *last = Some((Instant::now(), accepted));
    accepted
}

/// 运行平台。与「配置平台」分离：前者是我真正跑在哪，后者是
/// 该套用哪份键位/修饰键默认值——Mac 用户在 Windows 上可以选 ⌘ 语义。
/// 配置平台待 L5 键位分文件时落地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOS,
    Linux,
}

impl Platform {
    pub const fn current() -> Self {
        #[cfg(windows)]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOS
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

#[cfg(test)]
pub(crate) mod profile_test_isolation;
