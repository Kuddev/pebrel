//! 终端视图：持有会话、处理输入与 IME、驱动重绘。

#[cfg(all(test, feature = "gpui-test-support"))]
mod activity_tests;
mod agent_activity;
mod application_mouse;
mod broadcast;
mod completion;
#[cfg(all(test, feature = "gpui-test-support"))]
mod completion_native_tests;
mod confirmation;
mod conversation;
pub(super) mod cursor;
mod cwd_report;
mod editor;
pub(in crate::gpui_shell) mod hibernation;
mod image_paste;
mod layout;
mod native_clipboard;
#[cfg(all(test, feature = "gpui-test-support"))]
mod native_clipboard_tests;
#[cfg(all(test, windows, feature = "gpui-test-support"))]
mod native_cmd_tests;
mod notifications;
#[cfg(all(test, feature = "gpui-test-support"))]
mod output_tests;
mod path_drop;
mod pointer;
mod program_status;
mod reading;
mod recent_output;
#[cfg(all(test, feature = "gpui-test-support"))]
mod recent_output_tests;
mod remote_activity;
mod runtime;
mod session_failure;
mod shell_pointer;
mod ssh_reconnect;
mod startup;
mod startup_command;
#[cfg(all(test, feature = "gpui-test-support"))]
pub(super) mod startup_tests;
mod tab_identity;
mod typography;
mod wheel_zoom;

pub use broadcast::TerminalInput;
pub use runtime::InputOrigin;

use gpui::{
    App, AppContext as _, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    Font, FontStyle, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    ScrollWheelEvent, SharedString, Size, StatefulInteractiveElement as _, Styled as _,
    UTF16Selection, Window, div, point, px,
};
use gpui_component::Sizable as _;
use pebrel_settings::CellWidthModeName;
use pebrel_terminal::event::{Event as TermEvent, Notify as _, OnResize as _, WindowSize};
use pebrel_terminal::event_loop::Msg;
use pebrel_terminal::grid::{Dimensions as _, Scroll};
use pebrel_terminal::index::{Column, Line, Point as TermPoint, Side};
use pebrel_terminal::render::{CellMetrics, TerminalViewport, ViewportTracker};
use pebrel_terminal::selection::{Selection, SelectionType};
use pebrel_terminal::term::TermMode;
use pebrel_terminal::vte::ansi::CursorStyle;

use std::sync::Arc;

use super::colors::Palette;
use super::element::{TerminalElement, completion_popup_layout};
use super::keymap;
use super::mouse_protocol;
use super::session::{self, TerminalSession};
use super::suggest;
use super::{KEY_CONTEXT, TerminalBackTab, TerminalTab};
use crate::gpui_shell::config::Settings;
use crate::gpui_shell::prelude::{ActiveTheme as _, Colorize as _};
use crate::{config::UiConfig, font_install::REQUIRED_FONT_FAMILY};
use typography::mono_font;

/// Overlay 滚动条的拇指宽度、最小高度与命中放宽量（逻辑 px；旧壳
/// `scrollbar_geometry` 的 4/24/8 设备 px 在同一 DPI 语义下等值）。4px 的细条
/// 不好抓，所以命中带比可见拇指左右各宽 `SLOP`。
const SCROLLBAR_W: f32 = 4.0;
const SCROLLBAR_MIN_THUMB: f32 = 24.0;
const SCROLLBAR_SLOP: f32 = 8.0;

/// 拖选越过网格上/下边界后的自动回滚：tick 间隔与「每远离 20px 加一行」的
/// 速度分档取自旧壳 `SELECTION_SCROLLING_INTERVAL` / `SELECTION_SCROLLING_STEP`
/// （旧壳按设备像素存常量再乘 DPI；GPUI 的 `Pixels` 本就是逻辑像素，这里直接
/// 是逻辑口径）。
const SELECTION_SCROLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(15);
const SELECTION_SCROLL_STEP: f32 = 20.0;

/// 「刚成功」的对勾停留多久再沉降为圆点。看门狗按 1Hz 复核，所以实际停留是
/// 这个值到 +1s；取 1.2s 是为了让它至少跨过一个复核点，不会一闪就没。
pub(super) const COMPLETION_FLASH: std::time::Duration = std::time::Duration::from_millis(1200);

/// 一次自动回滚该滚几行：指针在网格上方为正（往回滚历史）、下方为负，网格
/// 内为 0。贴边即 1 行，之后每远离 `SELECTION_SCROLL_STEP` 像素加一档。
///
/// `max_lines` 是每 tick 的上限。旧壳不需要它——winit 不捕获指针，`mouse_y`
/// 永远落在窗口内；GPUI 在 Windows 上按下即 `SetCapture`，指针甩到屏幕外时
/// y 可以是很大的负数，不封顶就会「一抖到底」。
fn selection_scroll_lines(y: f32, top: f32, bottom: f32, max_lines: i32) -> i32 {
    let step = SELECTION_SCROLL_STEP.max(1.0);
    let max = max_lines.max(1);
    if y < top {
        (1 + ((top - y) / step) as i32).min(max)
    } else if y >= bottom {
        -((1 + ((y - bottom) / step) as i32).min(max))
    } else {
        0
    }
}

fn cursor_blink_allowed(
    terminal_blinking: bool,
    vi_mode: bool,
    show_cursor: bool,
    ime_preedit: bool,
    window_active: bool,
    pane_focused: bool,
) -> bool {
    terminal_blinking && (vi_mode || show_cursor) && !ime_preedit && window_active && pane_focused
}

fn restart_cursor_blink_phase(cursor_visible: &mut bool, cursor_blink_epoch: &mut u64) -> u64 {
    *cursor_visible = true;
    *cursor_blink_epoch = cursor_blink_epoch.wrapping_add(1);
    *cursor_blink_epoch
}

/// 空闲停闪的静默阈值：输入与 PTY 输出连续静默这么久后，750ms 翻转链
/// 停止翻转、保持常亮并断链（桌面终端的通行停闪惯例）。静止终端
/// 由此不再产生任何渲染帧；任何输入/输出/IME/模式事件走
/// `restart_cursor_blink` 立即重启。输出只刷新静默计时，不停链重启。
const CURSOR_BLINK_IDLE_PAUSE: std::time::Duration = std::time::Duration::from_secs(8);

/// 纯判定：静默时长是否已到停闪阈值。
fn cursor_blink_silence_pauses(silence: std::time::Duration) -> bool {
    silence >= CURSOR_BLINK_IDLE_PAUSE
}

/// 输出驱动帧的最小间隔（输出批合并的通行做法）：PTY 每读到一批就发一次
/// Wakeup，TUI 动画高频输出时逐批 `cx.notify()` 逐帧渲染；8ms 下限把风暴
/// 收敛到 ≤125fps，视觉上无差别（远高于显示器刷新率的渲染本就丢帧）。
const OUTPUT_FRAME_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(8);

/// 输出帧的合并决策（纯函数）：距上一帧不足最小间隔就并入一次尾帧
/// （等待剩余时长补渲染），否则立即渲染。
#[derive(Debug, PartialEq, Eq)]
enum OutputFrameTiming {
    Now,
    Trail(std::time::Duration),
}

fn output_frame_timing(since_last_frame: Option<std::time::Duration>) -> OutputFrameTiming {
    match since_last_frame {
        Some(elapsed) if elapsed < OUTPUT_FRAME_MIN_INTERVAL => {
            OutputFrameTiming::Trail(OUTPUT_FRAME_MIN_INTERVAL - elapsed)
        },
        _ => OutputFrameTiming::Now,
    }
}

/// 粘贴体量按「落到终端算几行」数，不用 `str::lines`。
///
/// `str::lines` 只认 `\n`，纯 `\r` 的剪贴板内容（老式 Mac 换行、部分 Windows
/// 程序导出的选区）会被算成一行，可它进了 PTY 一样是回车。这里 `\r\n` 算一次
/// 换行，末尾那个换行不额外多算一行。
fn paste_line_count(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let breaks = text.replace("\r\n", "\n").matches(['\n', '\r']).count();
    if text.ends_with('\n') || text.ends_with('\r') { breaks } else { breaks + 1 }
}

/// 只在粘贴可能被当前 shell 立即执行时确认。
///
/// Bracketed paste 与全屏 TUI 都会把内容作为应用输入处理；继续按行数拦截只会
/// 给右键粘贴平添一层。裸 shell 则对换行、提权命令和控制字符保持保守，这与
/// 与常见终端的 Paste Protection 风险模型一致。
fn paste_needs_confirmation(text: &str, mode: TermMode) -> bool {
    if mode.intersects(TermMode::BRACKETED_PASTE | TermMode::ALT_SCREEN) {
        return false;
    }

    let has_line_break = text.contains(['\n', '\r']);
    let has_unsafe_control = text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'));
    let starts_privileged_command = text
        .split(['\n', '\r'])
        .any(|line| matches!(line.split_ascii_whitespace().next(), Some("sudo" | "su")));

    has_line_break || has_unsafe_control || starts_privileged_command
}

/// 当前 UI 语言。`RuntimeSettings` 每次读盘，所以只在用户动作（复制提示、
/// 粘贴确认）时取，不进渲染热路径。
fn ui_language() -> crate::display::UiLanguage {
    crate::display::LanguagePreference::from(pebrel_settings::RuntimeSettings::load().language)
        .resolved()
}

/// 终端视图对宿主（Panel/Workspace）暴露的状态变化。
pub enum TerminalViewEvent {
    /// OSC 标题变化，宿主应刷新 Tab 标题。
    TitleChanged,
    HostIconChanged,
    /// Newly confirmed native recovery metadata must reach a checkpoint promptly.
    SessionIdentityChanged,
    /// 会话结束（子进程退出或 PTY 故障），只发一次。
    Exited,
    /// 用户在本视图内按下鼠标：分屏宿主据此更新聚焦 pane（键盘焦点已由
    /// 视图自己 `window.focus` 拿走，这里只同步宿主的 pane 级焦点记账）。
    FocusRequested,
    /// 连接卡片的取消/关闭（旧壳 TabRequest::Close 的对应物）。
    RequestClose,
    /// 失败后在当前分屏叶原位重建同一 SSH 目标。
    RetrySsh(String),
    /// A failed local session needs an explicit choice of a working shell.
    ChooseShell,
    /// Ctrl+滚轮改了终端字号：宿主应对所有 pane 热应用并写盘。
    FontSizeChanged,
    /// BEL（`^G`）。后台 tab 记铃点；本 tab 的闪烁/声音由视图自己处理。
    Bell,
    /// 用户语义输入。宿主可按 tab 的广播状态扇出；接收 pane 必须重新编码，
    /// 不能复用发送方已经受终端 mode 影响的字节。
    UserInput(TerminalInput),
    /// Provider 明确上报的 permission/awaiting-input 上下文。宿主拥有 Window，
    /// 由它负责驻留提示、后台 Tab 标记和系统通知；raw context 不进入文案。
    AiAttention(crate::ai_hook::AttentionContext),
    /// Completed turn accepted by the pane that owns this hook.
    AiTurnDone(Arc<crate::ai_hook::AiHookEvent>),
    Notification(crate::notify::Notification),
    /// 非应用鼠标模式下右键命中真实终端选区。菜单由 workspace 根持有，
    /// 避免每个 pane 都渲染一份带叠加阴影的 PopupMenu。
    SelectionContextMenuRequested {
        position: Point<Pixels>,
        text: String,
    },
    /// 程序上报的任务进度（OSC 9;4）变了。宿主把 pane 级状态投到 tab badge，
    /// 并且只把当前聚焦 pane 投到窗口级任务栏。
    ProgressChanged(crate::taskbar::TaskProgress),
    /// 远端 rz/sz 发起的 ZMODEM 已被终端核心取消；宿主负责提示用户。
    ZmodemCancelled,
}

/// 会话种类：本地 shell 或 SSH 直连（russh，共享旧壳业务层）。
///
/// `shell` 是 Tab 创建/恢复时已经裁定好的启动命令。不能只传 cwd 再在
/// `TerminalView::new` 里读取“此刻的默认 Shell”，否则恢复混合的 PowerShell /
/// WSL 工作区时，每个 Tab 都会被重新解释成同一个当前默认值。
mod launch;
pub use launch::TerminalLaunch;

pub(crate) fn last_path_component(path: &str) -> Option<String> {
    let name = path
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())?;
    Some(name.to_owned())
}

/// 侧边栏只消费稳定的枚举态，不直接窥探终端/SSH 的内部错误字段。
/// `Done`/`Attention` 是旧壳 `AgentStatus::Done`/`Blocked` 的呈现位：
/// 回合结束≠会话结束，转圈必须停，但要留下「有结果没看」的痕迹。
///
/// 成员分两类，决定它在什么时候该消失（呈现规则在
/// `workspace::sidebar::tab_presentation`，两种 tab 布局共用那一处）：
///
/// - **事件**（`Done` / `Completed`）——「刚发生了一件你不在场的事」。你到场就
///   没有信息量了，所以当前 tab 一律不显示。
/// - **状态**（`Running` / `Paused` / `WaitingInput` / `Attention` /
///   `CommandFailed` / `Failed`）——「此刻仍是这个样子」。你看不看它都还成立，
///   所以永远显示。
///   `CommandFailed` 归到这一类：命令失败是需要你处理的结果，不是「未读输出」，
///   看一眼不等于处理完了。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarActivity {
    Idle,
    Running,
    /// 程序通过 OSC 9;4 报告暂停。它仍是进行中状态，但不应继续驱动 spinner。
    Paused,
    /// Agent 回合完成，等待下一条指令（旧壳蓝点语义）。唯一的「事件」态。
    Done,
    /// 刚刚完成（`COMPLETION_FLASH` 之内）：闪一个对勾再沉降为 [`Self::Done`]
    /// 的圆点。与 `Done` 同属「事件」，当前 tab 一样不显示。
    Completed,
    /// 上一条命令以非 0 退出（OSC 133;D）。与 [`Self::Failed`] 不是一件事：这条
    /// 说「最近那条命令失败了」，下一条命令起跑即清；`Failed` 说「这个 pane 本身
    /// 坏了」（进程没了、SSH 连不上），不会自己好。
    CommandFailed,
    /// 命令停在交互提示上等人打字（`[y/n]`、口令、Press ENTER）。
    ///
    /// 与 `Attention` 拆开而不是合并：两者都画开掌（要求用户做的事是同一件），
    /// 差别走颜色轴——`Attention` 是 agent 被授权卡住、整个回合就此阻塞，取
    /// warning；停在 `[y/n]` 是常态，取 primary，不抢警示色。
    WaitingInput,
    /// Agent 停在授权/提问上，需要用户表态（旧壳手掌语义，现在形状也回到手掌）。
    Attention,
    Failed,
}

pub struct TerminalView {
    pub(super) native_results: super::native_results::Views,
    pub(super) character_art: super::character_art::Layout,
    pub(super) answers: crate::assistant_answer::AnswerInbox,
    confirmation: super::confirmation::ConfirmationState,
    pub(super) answer_reader: Option<gpui::Entity<super::answer_reader::AnswerReader>>,
    pub(super) reading: super::reading::ReadingState,
    pub pane_id: u64,
    pub session: Option<TerminalSession>,
    pub focus_handle: FocusHandle,
    /// 公式覆盖层（探测/持久化状态复用旧壳 `terminal_math`，每 pane 一份）。
    pub math: super::math_overlay::MathOverlay,

    pub(super) effect: Option<gpui::Entity<super::effects::TerminalEffect>>,
    pub font: Font,
    pub font_bold: Font,
    pub font_italic: Font,
    pub font_bold_italic: Font,
    pub font_size: Pixels,
    pub ligatures: bool,
    cell_width_mode: pebrel_settings::CellWidthModeName,
    /// Cell offsets use physical pixels, matching the legacy crossfont
    /// contract. They are applied after GPUI has shaped the actual face.
    font_offset_x: f32,
    font_offset_y: f32,
    /// Optional theme line-height multiplier. `None` preserves the shaped
    /// font metrics; a value is applied to the logical font size.
    line_height_multiplier: Option<f32>,
    pub palette: Arc<Palette>,
    /// 把**应用写死的**颜色按当前主题矫正（最低对比度 + 旧主题表面重映射）。
    ///
    /// 与旧壳 `Display::terminal_color_resolver` 是同一个类型、同一份缓存语义：
    /// grid 里存的始终是 PTY 给的原色，只有**绘制结果**进缓存，所以换主题时连
    /// 已经躺在 scrollback 里的历史输出也会跟着重算——这是修历史输出唯一的手段。
    /// 每个 pane 一份：缓存键含底色，不同 pane 的底色可以不同。
    pub color_resolver: crate::display::terminal_color::TerminalColorResolver,
    pub marked_text: Option<String>,
    pub ime_bounds: Bounds<Pixels>,
    pub title: String,
    /// shell 集成 `NEBULA|cwd|branch|program` 标题上报的工作目录；tab 标签
    /// 的第一优先来源（与旧壳 `nebula_state.cwd` 同源同义）。
    pub cwd: String,
    /// 同上标题协议的 git 分支字段（当前仅存备用）。
    pub branch: String,
    /// 标题协议第 4 字段：远端 `nebula ssh` 上报的运行中程序，本地为空。
    pub running_program: Option<String>,
    /// OSC 133;C 起、133;D 止：命令正在执行。自带 PowerShell prompt 靠
    /// `NEBULA|` 标题报 `running_program`，装了 OSC133 集成的 bash/zsh/nu 只
    /// 发这一对语义标记——两条路都要能点亮侧栏的「运行中」。
    command_running: bool,
    recent_output: crate::recent_output::RecentOutput,
    recent_output_restore_closed: bool,
    recent_output_enabled: bool,
    reveal_recent_output_on_restore: bool,
    restored_viewport_offset: Option<usize>,
    /// 进程树给出的反证：`command_running` 为真、但 shell 树下只剩交互式
    /// shell 与 console plumbing 时置位，转圈据此熄灭（issue #42）。判据与
    /// 节流都在 `runtime::reconcile_shell_activity`，裁定理由见那里。
    command_running_disproved: bool,
    /// 前台命令是用户提交的交互式 SSH 登录（`ssh host`，无远端命令）。只在确知
    /// 提交行的边界判定，命令结束即清除；粘贴等看不到命令行的提交不判定（#857）。
    interactive_login: bool,
    /// `command_running` 置位的时刻，进程树探测的节流窗口从这里起算。
    command_started: Option<std::time::Instant>,
    /// 延迟回车（`pending_runtime_submit`）真正写进 PTY 的时刻；进程树对账的
    /// 静默宽限从真正提交起算，避免命令回显耗时吃掉冷启动窗口。
    runtime_submit_sent_at: Option<std::time::Instant>,
    /// 当前前台命令是否已在进程树或 Hook 中观测到真实子进程。观测到之后再消失
    /// 可立即判退出；尚未观测到子进程时按冷启动宽限防误杀。
    command_child_observed: bool,
    /// 上次跑进程树探测的时刻，用于节流。
    last_process_probe: Option<std::time::Instant>,
    /// 看门狗的进程树探测在后台线程在途：缓存未命中时 `ps` 全机枚举可阻塞
    /// 秒级，主线程只收结果；同一时刻至多一条在途。
    activity_probe_pending: bool,
    prompt_process_probe: Option<gpui::Task<()>>,
    prompt_input_epoch: u64,
    native_prompt_seen: bool,
    native_prompt_epoch: Option<u64>,
    last_prompt_process_probe: Option<std::time::Instant>,
    active_run: Option<crate::runtime_api::RuntimePaneRun>,
    last_run: Option<crate::runtime_api::RuntimeRunOutcome>,
    /// Shared lifecycle owns hook authority, session scope and fallback evidence.
    agent_activity: crate::ai_hook::lifecycle::AgentActivity,
    remote_activity: remote_activity::RemoteActivity,
    program_status: Option<program_status::ProgramStatus>,
    program_status_seen: bool,
    pty_failed: bool,
    /// 程序上报的任务进度（OSC 9;4）。存在 pane 上、由宿主投到任务栏：一个
    /// 窗口只有一个任务栏按钮，谁被看着只有宿主知道。
    pub progress: crate::taskbar::TaskProgress,
    pending_runtime_submit: Option<crate::display::state::RuntimeSubmitBarrier>,
    pending_shell_command: Option<startup_command::PendingShellCommand>,
    pending_shell_command_epoch: u64,
    recovery: startup_command::SessionRecovery,
    pub(crate) session_launch: crate::session::LaunchSession,
    pub(in crate::gpui_shell) shell_artwork: Option<crate::shell_detect::ShellArtwork>,
    /// OSC 1337 图片的串行后台解码队列和有界像素缓存。图片不进入字符网格，
    /// 只用事件携带的绝对行锚定到对应的 scrollback 位置。
    pub(super) inline_images: super::inline_image::InlineImageStore,
    image_paste: image_paste::ImagePasteState,
    native_clipboard: native_clipboard::NativeClipboard,
    shell_pointer: shell_pointer::Pointer,
    path_drop: path_drop::PathDropState,
    /// SSH 直连目的地（`user@host[:port]`）；本地会话为 None。
    pub ssh_destination: Option<String>,
    ssh_host_icon: Option<&'static crate::display::ui::os_icons::OsIcon>,
    /// 本 pane 拥有的本地端口转发；pane 销毁即停止监听。
    pub(crate) port_forwards: Vec<crate::ssh_session::LocalForward>,
    pub(crate) port_forward_task: Option<gpui::Task<()>>,
    ssh_label: Option<String>,
    /// Cached host name for the outer SSH connection typed into a local pane.
    manual_ssh_label: Option<tab_identity::ManualSshLabel>,
    /// 创建本地 PTY 时冻结的受控环境，供独立 `pane.exec` child 复用。
    pub(crate) exec_context: Option<crate::runtime_exec::PaneExecContext>,
    /// SSH 连接阶段（业务层上报）：Ready 前画连接横幅，Failed 驻留错误。
    ssh_stage: Option<crate::ssh_session::SshStage>,
    ssh_retry_pending: bool,
    /// SSH 连接卡片状态（旧壳 `display::ssh_connect::SshConnectState` 的
    /// 直接复用：阶段日志、粒子相位、进度插值、350ms 显示门槛都在里面）。
    pub(super) ssh_connect: Option<crate::display::ssh_connect::SshConnectState>,
    /// 上一次动画帧时刻（卡片 step 的 delta 来源）。
    ssh_connect_last_step: std::time::Instant,
    /// Hook-reported identity for exact resume/fork. Process/title inference is
    /// never accepted here because a wrong id would continue the wrong chat.
    pub ai_session: Option<crate::display::AiSessionIdentity>,
    /// A hook is not guaranteed to be present when a pane starts. The Codex
    /// rollout probe runs in the background and uses this generation to reject
    /// a result from a previous foreground command.
    pub(super) ai_session_probe_pending: bool,
    pub(super) ai_session_from_probe: bool,
    active_codex_profile: Option<String>,
    active_launch_options: Option<crate::session::launch_options::LaunchOptions>,
    pub(super) ai_session_probe_epoch: u64,
    pub(super) last_ai_session_probe: Option<std::time::Instant>,
    error: Option<String>,
    exited: Option<String>,
    retain_failed_session: bool,
    hold_on_exit: bool,
    /// 滚动条拖拽中：按下时记下的「指针在拇指内的 y 偏移」，拖动全程据此
    /// 反算 `display_offset`，拇指不会在按下那一刻跳到指针中心。
    scrollbar_drag: Option<f32>,
    scrollbar_hovered: bool,
    scrollbar_visibility: pebrel_settings::ScrollbarVisibility,
    origin: Point<Pixels>,
    pub(super) cell_width: Pixels,
    pub(super) line_height: Pixels,
    cols: usize,
    rows: usize,
    /// 子进程已被告知的几何。`cols`/`rows`
    /// 是屏幕上正在渲染的视口，交互式拖拽期间它每帧跟手、本地网格随之 reflow，
    /// 而这里停在最后一次真正下发给 ConPTY 的边界上。判断"要不要通知子进程"
    /// 只能拿这个字段比，拿 `cols`/`rows` 比会把每一帧都当成新几何。
    window_size: WindowSize,
    /// 启动稳定闸：开窗 resize 是异步落地的，首帧可能还是旧尺寸。闸门
    /// 关着时不向 Term/ConPTY 下发布局，直到布局命中 spawn 网格（零下发
    /// 收口）或宽限期超时（小屏收拢等真实差异，放行一次性纠正）。没有
    /// 这道闸，ConPTY 会在 shell 首屏输出中途被 目标→旧→目标 来回重排
    /// （shrink 重排具破坏性，参见 WT Terminal::UserResize 注释），
    /// PSReadLine 的坐标缓存随之错位——表现为打字回显落到陈旧行。
    grid_synced: bool,
    spawn_at: std::time::Instant,
    viewports: ViewportTracker,
    /// Final visual viewport waiting for the trailing-edge resize commit.
    /// 只等 PTY 那一半——网格已在观测当帧 reflow 过。
    pending_resize: Option<TerminalViewport>,
    /// 下一次网格变化是"结构性"的，子进程立即知道、不进尾沿去抖。
    ///
    /// 旧壳 `resize_active_layout()`（split.rs 的 Full variant）在分屏创建/
    /// 关闭、tab 新建这类一次性结构变化上同步下发 grid + PTY，只有交互式拖拽
    /// 才走"先只改 grid、PTY 等 settle"的两段式；结构性变化则立即同步两边。
    /// GPUI 壳原先把两者混成一条尾沿去抖路径，于是分屏后有 150ms
    /// 窗口期：子进程仍按旧宽度输出，那些字节按旧几何进网格，等提交时本地
    /// reflow 与 conhost rewrap 各折一套行数——提示符与回显从此错开几行（旧壳
    /// 同样的分屏动作没有这个窗口期，所以不复现）。
    structural_resize: bool,
    /// Invalidates older settle timers when a newer layout observation wins.
    resize_epoch: u64,
    scroll_px: f32,
    wheel_zoom: wheel_zoom::WheelZoom,
    selecting: bool,
    /// 拖选越界后的自动回滚 tick 世代：停止或重开一轮就 +1，让在途的旧
    /// 定时器链自行失效（同 `cursor_blink_epoch` 的模式）。
    selection_scroll_epoch: u64,
    /// 是否已有一条自动回滚定时器链在跑——每次 move 都开一条会叠出 N 倍速。
    selection_scroll_active: bool,
    /// OSC 8 / 正则 URL：虚线下划线、悬停预览、平台修饰键+点击打开。
    pub(super) hint_config: Arc<UiConfig>,
    pub(super) link_hover: Option<super::osc_links::LinkHover>,
    pending_link_open: bool,
    /// 选中即复制（旧壳 `copy_on_select`）；关闭时复制交给右键路径。
    copy_on_select: bool,
    /// 鼠标模式下最后上报的单元格：move 事件按"进入新单元格"去重。
    last_report_point: Option<TermPoint>,
    application_mouse: Option<application_mouse::Gesture>,
    /// GPUI 没有旧壳 scheduler 的 `BlinkCursor` 事件，视图自己只维护可见相位；
    /// 光标是否允许闪烁仍由共享 `Term::cursor_style()` 裁定。
    cursor_visible: bool,
    cursor_animation: cursor::CursorAnimation,
    cursor_blink_epoch: u64,
    cursor_blink_tick: Option<gpui::Task<()>>,
    /// 最近一次「用户可感知的活动」时刻（输入 / PTY 输出 / IME / 模式变化
    /// 都刷新）。翻转链每 tick 对照 [`CURSOR_BLINK_IDLE_PAUSE`]：静默满阈值
    /// 即停闪断链，把静止终端的渲染帧归零。
    cursor_blink_last_activity: std::time::Instant,
    /// 停闪断链后为 true：PTY 输出到来时据此（且仅据此）重启闪烁——输出
    /// 期间只刷新静默计时，不逐批重启相位。
    cursor_blink_paused: bool,
    /// OS 窗口前台状态与 pane 内焦点是两层独立条件。缓存它们是因为 blink
    /// timer 回调没有 `Window`，状态变化由 GPUI observer 立即重启相位。
    cursor_window_active: bool,
    cursor_pane_focused: bool,
    /// Workspace presentation is independent of keyboard/window focus.
    output_visible: bool,
    history_compaction: Option<gpui::Task<()>>,
    sleep_idle_since: std::time::Instant,
    power_shell_sleep_epoch: Option<u64>,
    /// 上一次输出驱动帧的时刻（[`Self::schedule_output_frame`] 的合并基准）。
    last_output_frame: Option<std::time::Instant>,
    /// 在途的输出尾帧定时器（间隔内批次的补帧）。
    output_trailing_frame: Option<gpui::Task<()>>,
    _cursor_blink_subscriptions: [gpui::Subscription; 4],
    _history_subscription: gpui::Subscription,
    /// 最近一次由设置页下发的默认样式。只在它真正变化时清理 shell 的
    /// DECSCUSR/DEC mode 12 覆盖，避免无关设置变更打断 vim 等程序光标。
    default_cursor_style: CursorStyle,
    /// 补全运行时状态（行镜像/ghost 余量/弹窗候选），引擎与旧壳共享：
    /// 计算在 `display::suggest_engine`，数据源在 `terminal::suggest` 的
    /// 进程级单例。cwd 由 NEBULA| 标题协议同步进来。
    pub(super) suggest: crate::display::NebulaPaneState,
    pub(super) completion_viewport: super::completion_viewport::CompletionViewport,
    /// `suggest` 取样时的可视光标位置。旧壳在一次 Term 锁内同时读取提示行
    /// 与光标；GPUI 的 render/paint 分两次取锁，因此用此锚点拒绝跨世代组合
    /// （典型是退格回显夹在两次取锁之间造成 ghost 左右跳）。
    pub(super) suggest_anchor: Option<(usize, usize)>,
    suggestion_task: Option<suggest::Pending>,
    completion_session: crate::completion::Session,
    completion_editor: editor::Editor,
    editor_query_task: Option<gpui::Task<()>>,
    ghost_enabled: bool,
    completion_style: crate::display::CompletionStyle,
    inline_shell_tab: bool,
    /// BEL 后暂停侧栏转圈，直到用户再往 PTY 打字（旧壳 `awaiting_input`）。
    awaiting_input: bool,
    /// 上一条命令的退出码非 0（OSC 133;D 报的）。下一条命令起跑即作废
    /// （`mark_command_running`）——徽章说的是「最近那条失败了」，不是「这个
    /// pane 坏了」，后者是 `SidebarActivity::Failed`。
    last_command_failed: bool,
    /// Presentation only: reading a completion does not consume the Agent or OSC result.
    completion_badge: runtime::CompletionBadge,
    /// 上一次看门狗观察到的任务状态，用来认出「刚刚进入完成」这个边沿。
    last_task_state: Option<crate::runtime_api::RuntimeTaskState>,
    /// BEL 视觉闪烁：整 pane 盖一层前景 12%，约 150ms。
    pub(super) bell_flash: bool,
    bell_flash_epoch: u64,
}

impl TerminalView {
    /// 默认画布（旧壳 `display` 的 `Dimensions { columns: 116, lines: 30 }`
    /// 同源）：窗口按基准字号定形，spawn 网格再按当前缩放字号反推。
    pub const DEFAULT_GRID_COLUMNS: u16 = 116;
    pub const DEFAULT_GRID_LINES: u16 = 30;

    pub(super) fn cell_width_for_advance(&self, raw_width: f32, scale: f32) -> Pixels {
        typography::effective_cell_width(raw_width, self.cell_width_mode, scale, self.font_offset_x)
    }

    pub(super) fn line_height_for_metrics(&self, natural_height: f32, scale: f32) -> Pixels {
        typography::line_height_for_view(
            self.font_size,
            self.line_height_multiplier,
            natural_height,
            self.font_offset_y,
            scale,
        )
    }

    /// 启动稳定闸的宽限期：等待开窗 resize 落地到布局的最长时间。超时
    /// 即认定差异是真实的（如小屏收拢），按当前视口放行纠正。
    const STARTUP_GRID_GRACE: std::time::Duration = std::time::Duration::from_millis(400);

    /// 尾沿去抖窗口：视口静默这么久才向 Term/ConPTY 提交一次 resize。
    /// 见 `set_layout` 内的合同注释（conhost rewrap 漂移取证）。
    const RESIZE_SETTLE_DELAY: std::time::Duration = std::time::Duration::from_millis(150);
    /// 与 legacy `config::cursor::Cursor::default().blink_interval` 保持一致。
    const CURSOR_BLINK_INTERVAL: std::time::Duration = std::time::Duration::from_millis(750);

    /// 首帧前的当前单元格度量（与 element prepaint 同一公式：shape "M" 的
    /// advance / ascent / descent + 配置 offset）。让 spawn 网格与首帧布局一致，避免启动
    /// 即触发一次 ConPTY resize（DA 探询与回显竞态的温床）。
    pub fn cell_metrics(window: &Window, cx: &App) -> (Pixels, Pixels) {
        typography::cell_metrics(window, cx)
    }

    /// 旧壳窗口定形使用配置基准字号，不使用持久化缩放；缩放后的字号只
    /// 影响最终能容纳的行列数。否则放大一级就会把 116 列全部加到窗宽上。
    pub fn startup_cell_metrics(window: &Window, cx: &App) -> (Pixels, Pixels) {
        typography::startup_cell_metrics(window, cx)
    }

    pub(in crate::gpui_shell) fn startup_cell_metrics_at_scale(
        scale: f32,
        cx: &App,
    ) -> (Pixels, Pixels) {
        typography::startup_cell_metrics_at_scale(scale, cx)
    }

    pub(in crate::gpui_shell) fn output_visible(&self) -> bool {
        self.output_visible
    }

    pub(super) fn effect_output_visible(&self) -> bool {
        self.output_visible && self.answer_reader.is_none()
    }

    pub(super) fn effect_pane_focused(&self) -> bool {
        self.cursor_pane_focused
    }

    pub(in crate::gpui_shell) fn set_output_visible(
        &mut self,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        if !visible {
            self.shell_pointer.invalidate();
            self.cancel_pointer_gesture();
            self.clear_output_hover(cx);
        }
        if self.output_visible != visible {
            self.sleep_idle_since = std::time::Instant::now();
            self.history_compaction = None;
            self.cursor_animation.reset();
            if !visible {
                self.cursor_blink_tick = None;
                self.cursor_visible = true;
                self.output_trailing_frame = None;
                self.native_results.prune_hidden(cx);
                self.schedule_history_compaction(cx);
                // 隐藏即输出帧时间线的终结：恢复可见后的第一批输出按「无上一
                // 帧」立即渲染。不清的话，快速翻转（隐藏不足 8ms）会让恢复后
                // 的首批输出并入隐藏前遗留的合并窗口，白等一个尾帧才上屏。
                self.last_output_frame = None;
            }

            super::effects::visibility_changed(self, cx);
        }
        if std::mem::replace(&mut self.output_visible, visible) != visible && visible {
            // Hidden output deliberately did not invalidate the cached view.
            // The workspace declares visibility during render, where GPUI can
            // absorb notifications. Invalidate after that draw so a cached child
            // cannot keep showing the old grid when output has already stopped.
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = view.update(cx, |view, cx| {
                    if view.output_visible {
                        view.restart_cursor_blink(cx);
                    }
                });
            });
        }
    }

    fn schedule_history_compaction(&mut self, cx: &mut Context<Self>) {
        let Some(delay) = cx.try_global::<Settings>().and_then(|s| s.tab_sleep.timeout()) else {
            return;
        };
        let Some(session) = self.session.as_ref() else { return };
        let terminal = Arc::downgrade(&session.term);
        let executor = cx.background_executor().clone();
        self.history_compaction = Some(cx.spawn(async move |this, cx| {
            executor.timer(delay).await;
            let clock = executor.clone();
            executor
                .spawn(async move {
                    let mut offset = 0;
                    // A brief lock collision may be the last activity of an idle pane.
                    // Bound retries across the entire pass, not per batch.
                    let mut retries = 3;
                    loop {
                        {
                            let Some(term) = terminal.upgrade() else { break };
                            if let Some(mut term) = term.try_lock_unfair() {
                                let Some(next) = term.compact_scrollback_batch(offset) else {
                                    break;
                                };
                                offset = next;
                            } else if retries > 0 {
                                retries -= 1;
                            } else {
                                break;
                            }
                        }
                        clock.timer(std::time::Duration::from_millis(2)).await;
                    }
                })
                .await;
            let _ = this.update(cx, |view, _| view.history_compaction = None);
        }));
    }

    pub(super) fn process_event(&mut self, event: TermEvent, cx: &mut Context<Self>) {
        let cwd_changed = cwd_report::apply(&mut self.cwd, &event);
        // Both shell metadata channels update completion and directory history.
        if cwd_changed
            || ((matches!(&event, TermEvent::CwdReport(_))
                || matches!(&event, TermEvent::Title(title) if pebrel_terminal::event::shell_title_payload(title).is_some()))
                && self.suggest.cwd != self.cwd)
        {
            self.suggest.cwd = self.cwd.clone();
            if self.suggest.suggest_env.is_this_machine() {
                super::suggest::record_directory(&self.cwd);
            }
        }
        match event {
            TermEvent::Wakeup => {
                self.sleep_idle_since = std::time::Instant::now();
                self.follow_restored_viewport();
                self.restore_shell_pointer_selection();
                self.observe_reading_output(cx);
                self.flush_pending_runtime_submit(cx);
                self.flush_pending_shell_command(cx);
                // PTY 输出也是「活动」：只刷新停闪静默计时，链活着就不动；
                // 已停闪断链才重启闪烁（逐批重启相位会让输出风暴期光标
                // 常亮并额外加帧）。
                self.cursor_blink_last_activity = std::time::Instant::now();
                if self.cursor_blink_paused {
                    self.restart_cursor_blink(cx);
                }
                self.schedule_output_frame(cx);
            },
            TermEvent::MouseCursorDirty => {
                if self.output_visible {
                    cx.notify();
                }
            },
            TermEvent::CursorBlinkingChange => self.restart_cursor_blink(cx),
            TermEvent::Title(title) => {
                if self.observing_tmux() {
                    self.sync_remote_activity(cx);
                    return;
                }
                // `NEBULA|cwd|branch|program` 标题协议（与旧壳 event.rs 的
                // 解析同构）：shell 集成把 cwd/分支塞在标题里喂玻璃 powerline
                // 与 tab 标签，而不是真拿来当窗口标题。
                if let Some(rest) = pebrel_terminal::event::shell_title_payload(&title) {
                    let mut parts = rest.splitn(3, '|');
                    parts.next();
                    self.branch = parts.next().unwrap_or("").trim().to_owned();
                    if let Some(program) = parts.next()
                        && !self.agent_activity.hook_seen()
                    {
                        self.running_program =
                            (!program.trim().is_empty()).then(|| program.trim().to_owned());
                    }
                    // 协议串不是窗口标题，更不是 tab 名。
                } else {
                    self.title = title;
                    self.observe_agent_title(std::time::Instant::now(), cx);
                }
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            },
            TermEvent::ResetTitle => {
                if self.observing_tmux() {
                    return;
                }
                self.title = String::from("shell");
                self.observe_agent_title(std::time::Instant::now(), cx);
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            },
            // OSC 9;4：程序自报任务进度。只在真的变了的时候上报——任务栏那条
            // 路要过 COM，`cargo build` 每秒发好几次进度更新，逐条投过去纯属
            // 浪费。
            TermEvent::ProgramStatusChanged => self.refresh_program_status(cx),
            TermEvent::Progress { state, value } => {
                if self.program_status_seen {
                    return;
                }
                let progress = crate::taskbar::TaskProgress::from_osc(state, value);
                if progress != self.progress {
                    self.progress = progress;
                    cx.emit(TerminalViewEvent::ProgressChanged(progress));
                }
            },
            TermEvent::PtyWrite(text) => self.write_bytes(text.into_bytes()),
            TermEvent::ZmodemCancelled(_) => cx.emit(TerminalViewEvent::ZmodemCancelled),
            TermEvent::ClipboardStore(_, text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            },
            TermEvent::ClipboardLoad(_, formatter) => {
                let text =
                    cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
                self.write_bytes(formatter(&text).into_bytes());
            },
            TermEvent::ColorRequest(index, formatter) => {
                let reply = self.session.as_ref().map(|session| {
                    let term = session.term.lock();
                    self.palette.query_reply(index, term.colors())
                });
                if let Some(rgb) = reply {
                    self.write_bytes(formatter(rgb).into_bytes());
                }
            },
            TermEvent::TextAreaSizeRequest(formatter) => {
                // The geometry captured at spawn can lag the live grid by a whole
                // resize: a reader that divides this answer by its cell size then
                // lays pages out for a pane that no longer exists. Answer from the
                // grid the session is actually rendering.
                let mut size = self.window_size;
                let grid = self.session.as_ref().map(|session| {
                    let term = session.term.lock();
                    (term.screen_lines(), term.columns())
                });
                if let Some((lines, columns)) = grid {
                    size.num_lines = lines.min(usize::from(u16::MAX)) as u16;
                    size.num_cols = columns.min(usize::from(u16::MAX)) as u16;
                }
                self.write_bytes(formatter(size).into_bytes());
            },
            TermEvent::ChildExit(code) => {
                self.retain_failed_session |= !code.success() && self.local_startup_unconfirmed();
                let message = crate::gpui_shell::config::ui_language(cx).format(
                    crate::i18n::Message::TerminalProcessExited,
                    &[("code", &format!("{code:?}"))],
                );
                self.mark_exited(message, cx);
            },
            TermEvent::PtyFailure(reason) => {
                self.pty_failed = true;
                self.retain_failed_session |= self.ssh_destination.is_none();
                let message = crate::gpui_shell::config::ui_language(cx)
                    .format(crate::i18n::Message::TerminalPtyFailure, &[("error", &reason)]);
                self.mark_exited(message, cx);
            },
            TermEvent::Exit => {
                let message = crate::gpui_shell::config::ui_language(cx)
                    .text(crate::i18n::Message::TerminalSessionEnded)
                    .to_owned();
                self.mark_exited(message, cx);
            },
            TermEvent::CwdReport(_) => {
                // 标准 OSC 7 / 9;9 的目录上报。只动 cwd，`NEBULA|` 标题带来的
                // branch/program 保持不变——两条通道并存（旧壳 event.rs:3142
                // 同合同）。少了这一条，只有自带 PowerShell prompt 的 tab 能被
                // 目录树/git 跟随，bash/zsh/nu 一律跟不动。
                if cwd_changed {
                    // GPUI 没有旧壳每次 chrome 刷新都 `sync_chrome_tabs()` 的
                    // 循环；侧栏标题画在 workspace 里，cwd 变了必须发
                    // TitleChanged，`on_terminal_event` 才会 `cx.notify()` 重绘。
                    cx.emit(TerminalViewEvent::TitleChanged);
                    cx.notify();
                }
                // 无集成的嵌套交互 shell（Cygwin fish、MSYS bash…）没有
                // 133;D 完成边：Enter 提交靠弱推断标记运行中。OSC 7 随这类
                // shell 的每次提示符渲染到达，是「回到提示符」的候选证据——
                // 但 OSC 7 本身只是 cwd 信号，运行中的命令同样能发它
                // （`bash -c 'printf OSC7; sleep 60'`）。清运行态必须等进程树
                // 证据：pane 进程树里只剩交互 shell（无命令子进程）才算回到
                // 提示符；证据在途期间维持运行态。带集成的 shell 先收到
                // 133;D，这条弱边只是兜底；hook 拥有的 agent 会话不走它。
                // SSH pane 的进程树在远端，本地看不见命令子进程——该形态
                // 维持提示符渲染推断（远端进程可见性是已知边界，见 note）。
                if self.command_running
                    && !self.command_running_disproved
                    && !self.agent_activity.hook_seen()
                {
                    self.probe_osc7_prompt_evidence(cx);
                }
            },
            TermEvent::InlineImage { data, placement } => {
                match self.inline_images.enqueue_inline(data, placement, &self.palette) {
                    Ok(()) => self.drive_inline_image_decode(cx),
                    Err(error) => log::warn!("terminal image dropped: {error}"),
                }
            },
            // APC graphics: raw pixels arrive already placed in the grid, so
            // decoding is the only work left — and it happens off the UI thread.
            // A container (PNG) is inflated on that same thread.
            TermEvent::KittyImage { data, channels, placement } => {
                match self.inline_images.enqueue_kitty(data, channels, placement) {
                    Ok(()) => self.drive_inline_image_decode(cx),
                    Err(error) => log::warn!("APC image dropped: {error}"),
                }
            },
            TermEvent::CommandStart => {
                self.native_clipboard.clear();
                self.shell_pointer.revoke();
                self.on_command_start(cx);
            },
            // 退出码接到「上一条命令失败」的未读徽章上（⚠ 三角）；`Some(0)` 与
            // `None`（没带退出码的 133;D）都算过关。记在下面那道 barrier 之后：
            // 属于上一轮/初始化的那个边沿不能改写徽章。
            TermEvent::CommandDone { exit_code, empty_prompt_zone } => {
                // 新 PTY 初始化提示符也可能先发一个 CommandDone。Runtime
                // 文本还在等待回显 barrier 时，这个边沿属于上一轮/初始化，
                // 不能清掉尚未发送的 Enter 或把新请求提前投影成 idle。
                if self.pending_runtime_submit.is_some()
                    || self.pending_shell_command.is_some()
                    || self.recovery.preparing()
                {
                    return;
                }
                // OMP emits a successful command boundary when it paints a user message.
                if empty_prompt_zone && self.local_omp_foreground() {
                    return;
                }
                self.finish_foreground_command(exit_code, cx);
            },
            TermEvent::Notify(body) => {
                let body = body.trim().to_owned();
                if !body.is_empty() {
                    cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::Text {
                        body,
                        program: self.running_program.clone(),
                    }));
                }
            },
            TermEvent::AiHookEnvelope(envelope) => {
                // SSH/WSL pane 里的 agent 靠私有 OSC 把 hook 信封带回本地（原生本地
                // agent 走 workspace 的 ai_events 通道）。信封在 event_loop 里
                // 已核过通道令牌，这里解析出来喂进同一个应用路径。
                //
                // hook 自报客户端名（claude/codex），是**程序身份的权威来源**
                // ——比 OSC 133 的命令行嗅探准，后者漏掉包装启动和没有 shell
                // 集成的会话。少了这一条，远端 agent 的侧栏图标和会话身份
                // （fork/恢复要用）全都缺席。
                if let Some(hook) =
                    crate::ai_hook::parse_remote_envelope(&envelope, Some(self.pane_id))
                {
                    self.handle_ai_hook(&hook, cx);
                }
            },
            TermEvent::Bell => self.on_bell(cx),
            TermEvent::UserVar { name, value } => {
                if name == "pebrel_cmd_prompt"
                    && value == "1"
                    && self.suggest.suggest_env.is_this_machine()
                {
                    self.on_native_cmd_prompt(cx);
                }
                self.suggest.completion_shell_report(&name, &value);
                self.observe_sleep_readiness(&name, &value);
                if self.refresh_manual_ssh_label() {
                    cx.emit(TerminalViewEvent::TitleChanged);
                }
                self.native_clipboard.observe(&name, &value);
                self.observe_shell_pointer(&name, &value, cx);
                self.handle_completion_editor_report(&name, &value, cx);
                cx.notify();
            },
        }
    }

    fn drive_inline_image_decode(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.inline_images.start_next() else { return };
        let decode =
            cx.background_executor().spawn(async move { super::inline_image::decode(pending) });
        cx.spawn(async move |this, cx| {
            let result = decode.await;
            let _ = this.update(cx, |view, cx| {
                if let Err(error) = view.inline_images.finish(result) {
                    log::warn!("terminal image dropped: {error}");
                }
                view.drive_inline_image_decode(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// `Exited` 只对宿主发一次；重复的退出信号（ChildExit 之后必然跟 Exit）只更新文案。
    fn mark_exited(&mut self, message: String, cx: &mut Context<Self>) {
        self.shell_pointer.revoke();
        self.application_mouse = None;
        self.cancel_pointer_gesture();
        self.clear_output_hover(cx);
        self.reading.cancel_query();
        self.reading.cancel_copy();
        if let Some(panel) = self.reading.panel.as_mut() {
            panel.running = false;
            panel.feedback.update(cx, |feedback, cx| feedback.clear(cx));
        }
        self.port_forward_task = None;
        self.port_forwards.clear();
        self.confirmation.invalidate();
        self.pending_runtime_submit = None;
        self.runtime_submit_sent_at = None;
        self.command_child_observed = false;
        self.pending_shell_command = None;
        self.suggest.pending_command_prompt = None;
        if self.exited.is_none() {
            self.exited = Some(message);
            cx.emit(TerminalViewEvent::Exited);
        }
        self.sync_program_progress(cx);
        cx.notify();
    }

    /// 让 EventLoop 退出并回收 ConPTY/子进程。幂等：重复调用只会得到发送失败。
    pub fn shutdown(&self) {
        if let Some(session) = &self.session {
            let _ = session.notifier.0.send(Msg::Shutdown);
        }
    }

    fn write_bytes(&self, bytes: Vec<u8>) {
        if self.ssh_failed() {
            return;
        }
        if let Some(session) = &self.session {
            session.notifier.notify(bytes);
        }
    }

    /// 输入后回到底部并请求重绘。
    fn write_input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let preserves_prompt = super::event_mailbox::preserves_native_prompt(&bytes)
            || self.shell_pointer_preserves_native_undo(&bytes);
        self.write_editor_input(bytes, preserves_prompt, cx);
    }

    /// Only a verified native-editor operation can override the byte-stream gate.
    fn write_editor_input(
        &mut self,
        bytes: Vec<u8>,
        preserves_prompt: bool,
        cx: &mut Context<Self>,
    ) {
        if self.ssh_failed() {
            return;
        }
        self.shell_pointer.invalidate();
        self.completion_editor.invalidate();
        self.editor_query_task = None;
        self.cursor_animation.note_input(&bytes);
        self.prompt_input_epoch = self.prompt_input_epoch.wrapping_add(1);
        self.sleep_idle_since = std::time::Instant::now();
        self.path_drop.observe_input(&bytes);
        self.image_paste.observe_input(&bytes);
        self.confirmation.observe_input(&bytes);
        self.awaiting_input = false;
        let mut status_acknowledged = false;
        if let Some(session) = &self.session {
            {
                let mut term = session.term.lock();
                if !bytes.is_empty() {
                    status_acknowledged = term.acknowledge_program_status_results();
                    term.note_prompt_input(matches!(bytes.as_slice(), b"\r" | b"\n" | b"\x03"));
                }
                // Match the parser's Term-lock order before attributing queued prompts.
                session.native_prompt.observe_input(self.prompt_input_epoch, preserves_prompt);
                if !preserves_prompt {
                    term.nebula_end_prompt();
                }
                if self.restored_viewport_offset.is_none() {
                    term.scroll_display(Scroll::Bottom);
                }
                term.selection = None;
            }
            session.notifier.notify(bytes);
        }
        self.follow_restored_viewport();
        if status_acknowledged {
            self.refresh_program_status(cx);
        }
        self.sync_native_prompt();
        self.restart_cursor_blink(cx);
        cx.notify();
    }

    fn cursor_should_blink(&self) -> bool {
        self.session.as_ref().is_some_and(|session| {
            let term = session.term.lock();
            let mode = term.mode();
            cursor_blink_allowed(
                term.cursor_style().blinking,
                mode.contains(TermMode::VI),
                mode.contains(TermMode::SHOW_CURSOR),
                self.marked_text.is_some(),
                self.cursor_window_active,
                self.cursor_pane_focused,
            )
        })
    }

    fn restart_cursor_blink(&mut self, cx: &mut Context<Self>) {
        if !self.output_visible {
            return;
        }
        self.cursor_blink_last_activity = std::time::Instant::now();
        self.cursor_blink_paused = false;
        let epoch =
            restart_cursor_blink_phase(&mut self.cursor_visible, &mut self.cursor_blink_epoch);
        self.schedule_cursor_blink_tick(epoch, cx);
        cx.notify();
    }

    fn schedule_cursor_blink_tick(&mut self, epoch: u64, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        self.cursor_blink_tick = Some(cx.spawn(async move |this, cx| {
            executor.timer(Self::CURSOR_BLINK_INTERVAL).await;
            let _ = this.update(cx, |view, cx| {
                if !view.output_visible || view.cursor_blink_epoch != epoch {
                    return;
                }
                view.cursor_blink_tick = None;
                if !view.cursor_should_blink() {
                    if !view.cursor_visible {
                        view.cursor_visible = true;
                        cx.notify();
                    }
                    return;
                }
                // 空闲停闪：静默满阈值后保持常亮并断链。链死了就没有下一
                // tick，静止终端的渲染帧归零；恢复由 restart_cursor_blink
                // （输入/IME/模式）与 PTY 输出（Wakeup 里按 paused 重启）负责。
                if cursor_blink_silence_pauses(view.cursor_blink_last_activity.elapsed()) {
                    view.cursor_blink_paused = true;
                    if !view.cursor_visible {
                        view.cursor_visible = true;
                        cx.notify();
                    }
                    return;
                }
                view.cursor_visible = !view.cursor_visible;
                view.schedule_cursor_blink_tick(epoch, cx);
                cx.notify();
            });
        }));
    }

    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    /// 输出驱动的渲染帧按 [`OUTPUT_FRAME_MIN_INTERVAL`] 合并：间隔内的批次
    /// 只挂一次尾帧定时器（在途则不重挂，最早的补点生效），间隔外立即渲染
    /// 并取消等待中的尾帧。邮箱侧的 Wakeup 原子去重只塌缩「已有一条在排队」
    /// 的并发，持续输出流仍近似逐帧——这里的下限才是风暴期的节流阀。
    fn schedule_output_frame(&mut self, cx: &mut Context<Self>) {
        if !self.output_visible {
            self.native_results.prune_hidden(cx);
            if self.history_compaction.is_none() {
                self.schedule_history_compaction(cx);
            }
            return;
        }
        match output_frame_timing(self.last_output_frame.map(|at| at.elapsed())) {
            OutputFrameTiming::Now => {
                self.output_trailing_frame = None;
                self.last_output_frame = Some(std::time::Instant::now());
                cx.notify();
            },
            OutputFrameTiming::Trail(wait) => {
                if self.output_trailing_frame.is_some() {
                    return;
                }
                let executor = cx.background_executor().clone();
                self.output_trailing_frame = Some(cx.spawn(async move |this, cx| {
                    executor.timer(wait).await;
                    let _ = this.update(cx, |view, cx| {
                        view.output_trailing_frame = None;
                        if view.output_visible {
                            view.last_output_frame = Some(std::time::Instant::now());
                            cx.notify();
                        }
                    });
                }));
            },
        }
    }

    fn on_bell(&mut self, cx: &mut Context<Self>) {
        // Typed hooks own this agent's result and attention notifications.
        // BEL carries neither success nor error metadata and must not add a
        // second completion card or sound to each failed retry.
        if self.agent_activity.hook_seen() {
            return;
        }
        if !self.play_bell_cue(cx) {
            return;
        }
        cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::Bell {
            program: self.running_program.clone(),
        }));
        cx.emit(TerminalViewEvent::Bell);
        cx.notify();
    }

    /// Flash and/or beep according to the bell mode; false when the mode is `none`.
    pub(crate) fn play_bell_cue(&mut self, cx: &mut Context<Self>) -> bool {
        let mode = pebrel_settings::RuntimeSettings::load().bell;
        if mode == pebrel_settings::BellModeName::None {
            return false;
        }
        let audible_ok = if mode.audible() { Self::ring_audible() } else { false };
        if mode.visual() || (mode.audible() && !audible_ok) {
            self.flash_bell(cx);
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn bell_flash_generation(&self) -> u64 {
        self.bell_flash_epoch
    }

    fn ring_audible() -> bool {
        crate::platform::beep()
    }

    fn flash_bell(&mut self, cx: &mut Context<Self>) {
        self.bell_flash = true;
        self.bell_flash_epoch = self.bell_flash_epoch.wrapping_add(1);
        let epoch = self.bell_flash_epoch;
        cx.notify();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            executor.timer(std::time::Duration::from_millis(150)).await;
            let _ = this.update(cx, |view, cx| {
                if view.bell_flash_epoch == epoch {
                    view.bell_flash = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 旧壳 `change_font_size`：一步 1 逻辑 px，钳 4–64。写盘后通知宿主
    /// 给所有 pane 热应用，chrome 仍锚定 toml 字号。
    fn zoom_font_size(&mut self, step: f32, cx: &mut Context<Self>) {
        let current =
            cx.try_global::<Settings>().map(|settings| settings.font_size_px).unwrap_or(15.0);
        let next = (current.round() + step).clamp(4.0, 64.0);
        if (next - current).abs() < f32::EPSILON {
            return;
        }
        if let Err(err) = pebrel_settings::persist_keys(&[("font_size", format!("{next:.2}"))]) {
            crate::gpui_shell::try_write_stderr(format_args!(
                "[nebula:gpui] failed to persist font size: {err}"
            ));
            return;
        }
        let settings = Settings::load_current(cx);
        cx.set_global(settings);
        self.apply_settings(cx);
        cx.emit(TerminalViewEvent::FontSizeChanged);
        cx.notify();
    }

    /// 热应用运行时设置（设置页改动后由宿主调用）。默认光标样式只更新
    /// `Term` 的 fallback；程序通过 DECSCUSR 设置的临时样式仍保持权威。
    pub fn apply_settings(&mut self, cx: &mut Context<Self>) {
        self.shell_pointer.invalidate();
        crate::gpui_shell::font_loading::ensure_selected(cx);
        self.cursor_animation.reset();
        self.refresh_ssh_label();
        let Some(settings) = cx.try_global::<Settings>() else { return };
        let families = [
            settings.font_family.clone(),
            settings.font_bold_family.clone(),
            settings.font_italic_family.clone(),
            settings.font_bold_italic_family.clone(),
        ];
        let font_size = px(settings.font_size_px);
        let palette = Arc::new(settings.palette.clone());
        let copy_on_select = settings.copy_on_select;
        let command_output_enabled = settings.command_output_enabled;
        let default_cursor_style = settings.term_config().default_cursor_style;
        let cursor_style_changed = self.default_cursor_style != default_cursor_style;
        self.ghost_enabled = settings.ghost;
        self.completion_style = settings.completion_style;
        self.inline_shell_tab = settings.inline_shell_tab;
        // 样式/开关热切换即作废当前提示：缓存键留着会挡住新样式的首次重算。
        self.suggestion_task = None;
        self.suggest.clear_completion_hints();
        self.suggest.completion_popup_requested = false;
        self.completion_editor.invalidate();
        self.editor_query_task = None;

        self.font =
            mono_font(&families[0], FontWeight::NORMAL, FontStyle::Normal, settings.ligatures);
        self.font_bold =
            mono_font(&families[1], FontWeight::BOLD, FontStyle::Normal, settings.ligatures);
        self.font_italic =
            mono_font(&families[2], FontWeight::NORMAL, FontStyle::Italic, settings.ligatures);
        self.font_bold_italic =
            mono_font(&families[3], FontWeight::BOLD, FontStyle::Italic, settings.ligatures);
        self.font_size = font_size;
        self.ligatures = settings.ligatures;
        self.cell_width_mode = settings.cell_width_mode;
        self.font_offset_x = settings.font_offset_x;
        self.font_offset_y = settings.font_offset_y;
        self.line_height_multiplier = settings.theme_line_height;
        // 底色换了就把矫正缓存作废，并记下「旧底色 → 新底色」这一跳：应用当初
        // 按旧主题底色画的连续表面（面板、状态栏）要跟着搬过去，否则浅色主题上
        // 会留一整块旧的深色板。旧壳 `apply_nebula_theme` 同一时机做同一件事。
        let previous_background = self.palette.background;
        if previous_background != palette.background {
            self.color_resolver.theme_changed(
                super::element::rgb_from_rgba(previous_background),
                super::element::rgb_from_rgba(palette.background),
            );
        }
        self.palette = palette;
        self.copy_on_select = copy_on_select;
        self.scrollbar_visibility = settings.scrollbar_visibility;
        self.default_cursor_style = default_cursor_style;
        if !self.output_visible {
            self.history_compaction = None;
            self.schedule_history_compaction(cx);
        }
        if let Some(session) = &self.session {
            let mut term = session.term.lock();
            term.set_default_cursor_style(default_cursor_style);
            // 主题/底色变了要告诉订阅了 DECSET 2031 的子进程（`CSI ? 997;N n`）。
            // 没有这一步，已经跑着的 codex/cc/nvim 只知道它启动那一刻用 OSC 11
            // 问到的背景色：深色主题切成浅色之后，它继续用为深底挑的配色画在白
            // 底上。`set_color_scheme` 自己做变化检测，这里无条件调。
            term.set_color_scheme(self.palette.is_dark());
            if cursor_style_changed {
                // 与旧壳 apply_default_cursor_style 同合同：用户显式改光标后，
                // 立即解除 shell 启动阶段钉住的旧样式，让新默认当场可见。
                term.reset_cursor_style_override();
            }
        }
        self.set_recent_output_enabled(command_output_enabled);
        self.restart_cursor_blink(cx);
        cx.notify();
    }

    pub fn grid_rows(&self) -> usize {
        self.rows
    }

    pub fn grid_cols(&self) -> usize {
        self.cols
    }

    /// Local cwd reported by shell integration, for host chrome services
    /// (file tree/directory picker). Remote POSIX paths naturally fail
    /// `is_dir` at the host boundary and are left to the SFTP adapter.
    pub fn local_cwd(&self) -> Option<std::path::PathBuf> {
        let path = std::path::PathBuf::from(self.cwd.trim());
        path.is_dir().then_some(path)
    }

    /// WSL 发行版：spawn 时 pin 进启动参数的 [`crate::shell_detect::wsl_spawn_distro`]
    /// 快照，裸 `wsl` / 默认 shell 也有确定的来宾身份，事后改默认发行版不会串台。
    pub(crate) fn wsl_distro(&self) -> Option<&str> {
        self.exec_context.as_ref()?.wsl_distribution().flatten()
    }

    /// Absolute remote cwd reported by OSC 7/title integration. Unlike
    /// [`Self::local_cwd`], this deliberately does not consult the host
    /// filesystem; a POSIX path belongs to the SSH endpoint.
    pub fn remote_cwd(&self) -> Option<String> {
        self.ssh_destination.as_ref()?;
        let path = self.cwd.as_str();
        (path.starts_with('/') && !path.chars().any(char::is_control)).then(|| path.to_owned())
    }

    /// 这个 pane 的远端身份，仅当会话**已经就绪**时才给。
    ///
    /// 两个条件都必须成立：既要是 SSH pane，又要已经握手认证完成。只看
    /// `ssh_destination` 的话，连接卡片还在转圈时远端浏览器就会去开 SFTP
    /// 通道，撞上一个还没建立的传输——用户看到的是文件面板先报一个错，然后
    /// 终端才连上。
    pub fn ready_ssh_destination(&self) -> Option<&str> {
        if self.exited.is_some() {
            return None;
        }
        let destination = self.ssh_destination.as_deref()?;
        matches!(self.ssh_stage, Some(crate::ssh_session::SshStage::Ready)).then_some(destination)
    }

    fn term_mode(&self) -> TermMode {
        self.session.as_ref().map(|s| *s.term.lock().mode()).unwrap_or_default()
    }

    /// 复制选区并返回是否实际写入剪贴板。`notify` 表示显式复制
    /// （Ctrl+Shift+C、右键或自定义 Copy）：成功后清除选区并弹确认 toast；
    /// copy_on_select 刻意静默且保留选区，避免鼠标抬手后立刻失去视觉反馈。
    pub fn copy_selection(
        &mut self,
        notify: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(session) = &self.session else { return false };
        let text = session.term.lock().selection_to_string();
        let Some(text) = text.filter(|text| !text.is_empty()) else { return false };

        let lines = text.lines().count().max(1);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if notify {
            // 原始按键可能紧接着再次到来；先清除选区，下一次 Copy 才能按
            // “未处理”传播回终端，而不是重复复制并再次弹 toast。
            session.term.lock().selection = None;
            let message = ui_language()
                .format(crate::i18n::Message::CommonCopiedLines, &[("lines", &lines.to_string())]);
            crate::gpui_shell::toast::toast(window, cx, crate::display::ToastKind::Info, message);
            cx.notify();
        }
        true
    }

    fn paste_now(&mut self, text: &str, cx: &mut Context<Self>) {
        // A held pane can outlive its session while paste confirmation is open.
        // Reject the stale action before updating the input mirror or broadcasting.
        if self.session.is_none() || self.exited.is_some() {
            return;
        }
        self.paste_now_impl(text, true, cx);
    }

    fn paste_now_impl(&mut self, text: &str, emit: bool, cx: &mut Context<Self>) {
        let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
        self.capture_native_paste_submission(&normalized, cx);
        // 行镜像吃粘贴的字面文本；多行/控制字符由引擎侧作废（与旧壳
        // `nebula_input_text` 的防注入契约一致）。
        if !self.term_mode().contains(TermMode::ALT_SCREEN) {
            crate::display::nebula_input_text(&mut self.suggest, &normalized);
        }
        let bytes = if self.term_mode().contains(TermMode::BRACKETED_PASTE) {
            let mut b = b"\x1b[200~".to_vec();
            // 过滤粘贴内容里的收尾哨兵，防止注入截断。
            b.extend_from_slice(normalized.replace("\x1b[201~", "").as_bytes());
            b.extend_from_slice(b"\x1b[201~");
            b
        } else {
            normalized.into_bytes()
        };
        if emit {
            self.write_user_text(text.to_owned(), true, bytes, cx);
        } else {
            self.write_input(bytes, cx);
        }
    }

    fn track_encoded_key(&mut self, ks: &gpui::Keystroke, mode: &TermMode, cx: &mut Context<Self>) {
        self.path_drop.observe_key(ks);
        self.image_paste.observe_key(ks);
        if self.marked_text.is_some() || mode.contains(TermMode::ALT_SCREEN) {
            return;
        }
        let mods = &ks.modifiers;
        let plain_mods = !mods.control && !mods.alt && !mods.platform;
        match ks.key.as_str() {
            "enter" if keymap::preserves_enter_modifiers(ks, mode) => {
                crate::display::nebula_clear_line(&mut self.suggest);
            },
            "enter" => self.commit_line(cx),
            "backspace" if mods.control && !mods.alt && !mods.platform => {
                crate::display::nebula_input_delete_word(&mut self.suggest);
            },
            "backspace" if plain_mods => {
                crate::display::nebula_input_backspace(&mut self.suggest);
            },
            key => {
                let is_modifier = matches!(
                    key,
                    "shift" | "control" | "alt" | "platform" | "function" | "capslock"
                );
                // key_char 非空 = 平台判定它产生文本（随后从 IME 管道到达）。
                let produces_text = ks.key_char.as_deref().is_some_and(|text| !text.is_empty());
                if !is_modifier && !produces_text {
                    crate::display::nebula_clear_line(&mut self.suggest);
                }
            },
        }
    }

    fn powershell_owns_line_selection(&self) -> bool {
        if self.ssh_destination.is_some() || !self.suggest.suggest_env.is_this_machine() {
            return false;
        }
        if self.running_program.is_some() || self.command_running && !self.command_running_disproved
        {
            return false;
        }
        if let Some(token) = self.suggest.completion_context.current_shell_token() {
            return token.starts_with("pwsh:");
        }
        self.exec_context.as_ref().and_then(|context| context.shell_program()).is_some_and(
            |program| {
                use pebrel_completions::command_context::ShellSyntax;
                ShellSyntax::for_program(program) == ShellSyntax::PowerShell
            },
        )
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // 搜索输入具有独立焦点，祖先终端不得再次把同一按键写入 PTY。
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if self.exited.is_some() || self.answer_reader.is_some() {
            return;
        }
        // IME 组合和 Windows 原生窗口快捷键不编码、不拦截。GPUI Windows
        // 在 `stop_propagation` 后会跳过 `TranslateMessage` 和 `DispatchMessage`，
        // 必须保留输入法组合、窗口关闭和系统菜单的默认处理。
        if self.marked_text.is_some() || keymap::is_native_window_shortcut(&event.keystroke) {
            return;
        }
        let ks = &event.keystroke;
        let mods = &ks.modifiers;

        if self.handle_ssh_reconnect_key(event, cx) {
            cx.stop_propagation();
            return;
        }

        if self.reading.panel.is_some() && ks.key.as_str() == "escape" {
            self.close_reading(window, cx);
            cx.stop_propagation();
            return;
        }
        if !mods.alt
            && !mods.function
            && ((mods.control && mods.shift && ks.key.as_str() == "h")
                || (crate::platform::Platform::current() == crate::platform::Platform::MacOS
                    && mods.platform
                    && !mods.shift
                    && ks.key.as_str() == "f"))
        {
            self.open_reading(false, window, cx);
            cx.stop_propagation();
            return;
        }

        // 终端惯例快捷键优先于编码器。
        if mods.control && mods.shift {
            match ks.key.as_str() {
                "c" => {
                    self.copy_selection(true, window, cx);
                    cx.stop_propagation();
                    return;
                },
                "v" => {
                    self.paste(window, cx);
                    cx.stop_propagation();
                    return;
                },
                // 应用级快捷键（新建/关闭 Tab、折叠侧栏、分屏、缩放、标签
                // 位置移动）：不编码、不拦截，让按键冒泡到 workspace 的 action
                // 绑定。少写一个键位，症状就是"快捷键没反应"外加一串 CSI
                // 序列被打进 PTY——本文件下面的回滚翻页分支只吃**不带 ctrl**
                // 的 shift+pageup，所以 ctrl+shift 这一组必须在这里放行。
                "t" | "w" | "b" | "p" | "f" | "d" | "s" | "g" | "o" | "enter" | "pageup"
                | "pagedown" => return,
                _ => {},
            }
        }
        // 分屏焦点导航（ctrl+alt+方向）同样冒泡给 workspace，不编码成
        // CSI 1;7 序列（旧壳 FocusPane* 绑定的对应物）。
        if mods.control && mods.alt && matches!(ks.key.as_str(), "left" | "right" | "up" | "down") {
            return;
        }
        // 工作区切 tab（ctrl+tab / ctrl+shift+tab）：不编码进 PTY。
        if mods.control && !mods.alt && ks.key.as_str() == "tab" {
            return;
        }

        let mode = self.term_mode();

        // ---- 补全接管（对齐旧壳 keyboard.rs 的弹窗/ghost 协议）----
        // IME 组合中不截流；备用屏（TUI）没有提示可接；修饰组合全部放行，
        // 列表关闭后按键立即恢复原义（上下键回到 shell 历史）。
        let plain = !mods.control
            && !mods.alt
            && !mods.platform
            && !mods.function
            && !mods.shift
            && self.marked_text.is_none()
            && !mode.intersects(TermMode::ALT_SCREEN | TermMode::VI);
        if plain && self.delete_shell_pointer_selection(ks.key.as_str(), cx) {
            cx.stop_propagation();
            return;
        }
        if plain && self.handle_completion_key(ks.key.as_str(), cx) {
            cx.notify();
            cx.stop_propagation();
            return;
        }

        // 回滚快捷键（对齐旧壳默认绑定，仅主屏）：Shift+PageUp/PageDown
        // 翻页、Shift+Home/End 到顶/到底。PowerShell 提示符用后者选区；备用屏交给编码器
        // 把带修饰的键序发给应用（less 自己处理 Shift+PageUp）。
        if mods.shift && !mods.control && !mods.alt && !mode.contains(TermMode::ALT_SCREEN) {
            let scroll = match ks.key.as_str() {
                "pageup" => Some(Scroll::PageUp),
                "pagedown" => Some(Scroll::PageDown),
                "home" | "end"
                    if !mode.contains(TermMode::VI) && self.powershell_owns_line_selection() =>
                {
                    None
                },
                "home" => Some(Scroll::Top),
                "end" => Some(Scroll::Bottom),
                _ => None,
            };
            if let Some(scroll) = scroll {
                let (offset, history) = self.scroll_state();
                let target = match scroll {
                    Scroll::PageUp => offset.saturating_add(self.rows).min(history),
                    Scroll::PageDown => offset.saturating_sub(self.rows),
                    Scroll::Top => history,
                    Scroll::Bottom => 0,
                    Scroll::Delta(delta) => {
                        (offset as i64 + i64::from(delta)).clamp(0, history as i64) as usize
                    },
                };
                self.scroll_to_offset(target, offset);
                cx.notify();
                cx.stop_propagation();
                return;
            }
        }

        // ---- 提示行镜像（旧壳 prompt-line tracker 同构）----
        // 可打印字符走 IME 管道、在 replace_text_in_range 镜像；这里只看
        // 编码器处理的键。凡是让 shell 编辑器偏离"直排追加"假设的键（方向、
        // Tab、Esc、Home、Ctrl+C……）一律作废本行镜像与提示，宁缺毋滥。
        self.track_encoded_key(ks, &mode, cx);

        if let Some(bytes) = keymap::encode_for_program(ks, &mode, self.running_program.as_deref())
        {
            keymap::trace_enter(ks, &mode, &bytes);
            self.write_user_key(ks.clone(), bytes, cx);
            cx.stop_propagation();
        }
    }

    /// 将组件 Root 的 Tab 焦点遍历回灌终端按键路径，未被补全接管时走当前协议编码。
    fn dispatch_terminal_tab(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut modifiers = gpui::Modifiers::default();
        modifiers.shift = shift;
        self.on_key_down(
            &KeyDownEvent {
                keystroke: gpui::Keystroke { modifiers, key: "tab".to_owned(), key_char: None },
                is_held: false,
                prefer_character_input: false,
            },
            window,
            cx,
        );
    }

    fn on_terminal_tab(&mut self, _: &TerminalTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) {
            cx.propagate();
            return;
        }
        self.dispatch_terminal_tab(false, window, cx);
    }

    fn on_terminal_back_tab(
        &mut self,
        _: &TerminalBackTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus_handle.is_focused(window) {
            cx.propagate();
            return;
        }
        self.dispatch_terminal_tab(true, window, cx);
    }

    /// 终端 overlay 滚动条的拇指矩形——渲染与命中测试共用的唯一真值源（旧壳
    /// `scrollbar_geometry` 同合同）。`None` = 不该出现：贴着底部时自动隐藏，
    /// 没有回滚历史时也不画。
    fn marked_utf16_len(&self) -> usize {
        self.marked_text.as_deref().map(|t| t.encode_utf16().count()).unwrap_or(0)
    }
}

impl EventEmitter<TerminalViewEvent> for TerminalView {}

impl Drop for TerminalView {
    fn drop(&mut self) {
        // 兜底清理：无论视图以何种路径销毁（关 Tab、关窗口、退出应用），
        // 都保证 PTY 线程和子进程被回收。
        self.shutdown();
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.answer_reader.as_ref().map_or_else(
            || {
                // 工作区会在分屏聚焦或标签恢复后延迟设置焦点，搜索输入仍须拥有它。
                self.reading.panel.as_ref().map_or_else(
                    || self.focus_handle.clone(),
                    |panel| panel.input.read(cx).focus_handle(cx),
                )
            },
            |reader| reader.read(cx).focus_handle.clone(),
        )
    }
}

impl gpui::EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _range: std::ops::Range<usize>,
        _adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        // 终端没有文本框语义的选区；返回折叠选区让 IME 把组合文本插在光标处。
        let len = self.marked_utf16_len();
        Some(UTF16Selection { range: len..len, reversed: false })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.marked_text.as_ref().map(|_| 0..self.marked_utf16_len())
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.marked_text.take().is_some() {
            self.restart_cursor_blink(cx);
        } else {
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.answer_reader.is_some() || !self.focus_handle.is_focused(window) {
            // 焦点切换后才到达的提交仍结束本次组合，但不能写入旧 PTY。
            if self.marked_text.is_some() {
                self.unmark_text(window, cx);
            }
            return;
        }
        let had_marked_text = self.marked_text.take().is_some();
        if !text.is_empty() && self.exited.is_none() && !self.ssh_failed() {
            // 行镜像吃 IME 管道的字符（含中文提交与普通击键文本）。
            if !self.term_mode().contains(TermMode::ALT_SCREEN) {
                crate::display::nebula_input_text(&mut self.suggest, text);
            }
            self.write_user_text(text.to_owned(), false, text.as_bytes().to_vec(), cx);
        } else if had_marked_text {
            self.restart_cursor_blink(cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 空预编辑与 unmark 一样是取消信号，不能被焦点检查丢弃。
        if new_text.is_empty() {
            self.unmark_text(window, cx);
            return;
        }
        // The focus handle can remain selected while the native window is
        // inactive. A delayed preedit cannot acquire ownership in that gap.
        if self.answer_reader.is_some()
            || !window.is_window_active()
            || !self.focus_handle.is_focused(window)
        {
            return;
        }
        // Starting preedit changes the insertion owner even if it is later
        // cancelled and the PTY never receives a byte.
        self.image_paste.clipboard_retry = None;
        if self.marked_text.as_deref() != Some(new_text) {
            self.marked_text = Some(new_text.to_owned());
            self.restart_cursor_blink(cx);
        } else {
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.ime_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(reader) = &self.answer_reader {
            return div().size_full().child(reader.clone()).into_any_element();
        }
        // 文件树拖到终端时的落点高亮：强调色压到很低的不透明度，与 hover 的
        // 中性灰区分开——用户要能一眼看出"松手会落在这里"。
        let drop_highlight = cx.theme().accent.opacity(0.18);
        let mut root = div()
            .id("nebula-terminal")
            .key_context(if self.reading.panel.is_some() && !self.focus_handle.is_focused(window) {
                "NebulaTerminalReading"
            } else {
                KEY_CONTEXT
            })
            .size_full()
            // SSH 连接卡片使用 absolute + inset_0；本 pane 必须成为它的
            // containing block，否则坐标会逃到工作区/窗口根，轨道和粒子
            // 就会出现在终端卡片之外甚至窗口底部。
            .relative()
            .overflow_hidden()
            // 不画自己的背景：卡容器统一负责"卡底色（带窗口透明度）→
            // 壁纸"两层，这里再铺一层不透明 bg 会把它们全部盖死。圆角也
            // 只属于整个终端卡外壳；分屏 pane 自己带圆角会露出四个独立卡片。
            // 卡内呼吸边距，对齐旧壳网格 reserve 的换算值：上下 8（chrome
            // 64/底 16 各减 8px 卡缝），左右 12（CONTENT_PAD_X 20 − 卡缝 8）。
            // 网格因此不贴圆角；padding 区点击由 grid_point 的钳制兜底。
            .py(px(8.0))
            .px(px(12.0))
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_send_string))
            .on_action(cx.listener(Self::on_terminal_tab))
            .on_action(cx.listener(Self::on_terminal_back_tab))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_middle_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            // 拖出终端范围松手的兜底（含拖到窗口外）：见 `on_mouse_up_out`。
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up_out))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_right_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_middle_up))
            .on_scroll_wheel(cx.listener(Self::on_scroll))
            .drag_over::<gpui::ExternalPaths>(move |style, _, _, _| style.bg(drop_highlight))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                cx.stop_propagation();
                this.drop_external_paths(paths.paths(), window, cx);
            }))
            // 文件树拖进来 = 把路径粘进 shell（旧壳 `FileDrag` 同一合同：只
            // 粘贴，绝不代按 Enter）。`drag_over` 给一层落点高亮，否则用户拖
            // 到一半不知道松手会不会生效。
            .drag_over::<crate::gpui_shell::file_drop::FileTreeDrag>(move |style, _, _, _| {
                style.bg(drop_highlight)
            })
            .on_drop(cx.listener(
                |this,
                 drag: &crate::gpui_shell::file_drop::FileTreeDrag,
                 window: &mut Window,
                 cx| {
                    cx.stop_propagation();
                    if this.ssh_destination.is_some() {
                        this.drop_external_paths(std::slice::from_ref(&drag.local_path), window, cx);
                    } else {
                        this.paste_dropped_paths(&[drag.path_text.clone()], window, cx);
                    }
                },
            ))
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                if !*hovered {
                    this.leave_output_hover(Some(window.mouse_position()), cx);
                    if std::mem::take(&mut this.scrollbar_hovered) {
                        cx.notify();
                    }
                    this.clear_link_hover(cx);
                    if this.completion_viewport.hovered.take().is_some() {
                        cx.notify();
                    }
                }
            }));

        if let Some(error) = &self.error {
            root = root.child(div().p_4().text_color(gpui::red()).child(error.clone()));
        } else {
            root = root.child(TerminalElement::new(cx.entity()));
            root = root.children(self.file_upload_indicator(cx));
            root = root.children(self.native_result_elements(window, cx));
            if self.ssh_disconnected() {
                root = root.child(self.ssh_disconnect_notice(cx));
            }
            // SSH 连接卡片（旧壳 `display::ssh_connect` 的 GPUI 形态）：
            // 状态机/文案/常量直接复用，卡片遮罩盖住空 grid。350ms 显示
            // 门槛由 `visible()` 决定；动画帧驱动粒子与进度插值。
            if let Some(state) = &self.ssh_connect {
                if state.visible() {
                    root = root.child(super::ssh_connect_overlay::overlay(state, cx));
                    if !state.failed() {
                        // 每帧 step + 重绘（旧壳吃共享 motion frame，GPUI 用
                        // 下一帧回调自驱）：notify 触发下一次 render，render
                        // 再续下一帧——环由渲染侧闭合，无需递归闭包。
                        cx.on_next_frame(window, |this, _, cx| {
                            let now = std::time::Instant::now();
                            let dt = now - this.ssh_connect_last_step;
                            this.ssh_connect_last_step = now;
                            if let Some(state) = &mut this.ssh_connect {
                                state.step(dt);
                            }
                            cx.notify();
                        });
                    }
                }
            }
            if let Some(exited) = &self.exited
                && !self.local_session_failed()
            {
                root = root.child(
                    div()
                        .absolute()
                        .bottom_2()
                        .left_2()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(gpui::opaque_grey(0.2, 0.9))
                        .text_sm()
                        .child(exited.clone()),
                );
            }
        }
        if self.local_session_failed() {
            root = root.child(self.session_failure_banner(cx));
        }
        if self.session.is_some() {
            root = root.child(self.reading_chrome(cx));
        }
        root.into_any_element()
    }
}

impl TerminalView {
    fn open_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_output_hover(cx);
        self.reading.cancel_query();
        self.reading.cancel_copy();
        self.reading.panel = None;
        let Some(snapshot) = self.answers.latest.clone() else { return };
        let reader = cx.new(|cx| super::answer_reader::AnswerReader::new(snapshot, cx));
        if self.agent_activity.status() == crate::ai_agents::AgentStatus::Blocked {
            reader.update(cx, |reader, cx| reader.needs_attention(cx));
        }
        cx.subscribe_in(
            &reader,
            window,
            |view, _, _: &super::answer_reader::ReaderEvent, window, cx| {
                view.answer_reader = None;
                window.focus(&view.focus_handle, cx);
                cx.notify();
            },
        )
        .detach();
        let focus = reader.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        self.answer_reader = Some(reader);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
