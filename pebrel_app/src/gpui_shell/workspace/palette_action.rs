//! Palette/launcher row models and actions.
//!
//! Lives beside the palette projection instead of the workspace root: the rows
//! and their commands change together, and `workspace.rs` sits at its line
//! budget. Execution stays in `palette::run_workspace_palette_action`.

use gpui::SharedString;

#[derive(Clone, Copy)]
pub(crate) enum WorkspacePaletteHintStyle {
    /// 路径、会话来源、连接种类等补充身份信息。
    Metadata,
    /// 可直接触发该动作的键位；渲染为独立 keycap，不与普通说明混淆。
    Shortcut,
}

#[derive(Clone)]
pub(crate) struct PaletteHoverAction {
    pub(crate) label: String,
    pub(crate) action: WorkspacePaletteAction,
    pub(crate) primary: bool,
}

#[derive(Clone)]
pub(crate) struct WorkspacePaletteRow {
    pub(crate) group_order: usize,
    pub(crate) group: String,
    pub(crate) label: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) hint: String,
    pub(crate) hint_style: WorkspacePaletteHintStyle,
    pub(crate) search: String,
    pub(crate) action: WorkspacePaletteAction,
    pub(crate) hover_actions: Vec<PaletteHoverAction>,
    pub(crate) icon: Option<PaletteIcon>,
}

impl WorkspacePaletteRow {
    pub(crate) fn row_height(&self, single_line: f32, two_line: f32) -> f32 {
        if self.subtitle.is_some() { two_line } else { single_line }
    }
}

#[derive(Clone)]
pub(crate) enum PaletteIcon {
    Shell(crate::gpui_shell::widgets::ShellIcon),
    Host(&'static crate::display::ui::os_icons::OsIcon),
    Agent(crate::ai_agents::AgentKind),
    Symbol(SharedString),
}

#[derive(Clone)]
pub(crate) enum WorkspacePaletteAction {
    TerminalReading {
        commands: bool,
    },
    Shared(crate::display::command_palette::PaletteAction),
    /// 聚焦已经存在的工作区标签，不创建副本。
    FocusTab(usize),
    LayoutRecipes,
    SetDragToScroll(bool),
    /// 先激活标签，再把焦点交给其中的明确 pane。
    FocusPane {
        tab: usize,
        pane: u64,
    },
    /// 在 frecency 目录中新建终端；已有目录中的 pane 由上面的 FocusPane 命中。
    OpenDirectory(std::path::PathBuf),
    RunAiSession {
        command: String,
        cwd: Option<std::path::PathBuf>,
    },
    /// 启动器混排的 SSH 主机行（数据源 = 共享主机列表权威）。
    LaunchSshHost(String),
    /// 检索无命中时的兜底行：预填 SSH 编辑器，保存成功后自动连接。
    AddSshHostAndConnect(String),
    /// 新建终端弹窗里的一台已检测 shell（旧壳 `ProfileRow::Shell`）。
    LaunchShell(crate::shell_detect::DetectedShell),
    /// 设置页“导入终端目录”落盘的可执行文件快照。
    LaunchProfile(crate::config::ui_config::Profile),
}
