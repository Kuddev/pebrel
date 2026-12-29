//! Workspace snapshot capture, live attachment and cold restoration.

use super::*;
use crate::i18n::Message;
use crate::session::{LaunchSession, TabSession};

/// Background agent restores are spaced slightly apart during multi-tab cold
/// start so twenty restored shells do not launch their CLIs and hooks in one
/// simultaneous burst. The active tab always restores immediately.
const AGENT_RESTORE_STAGGER: std::time::Duration = std::time::Duration::from_millis(250);

enum TabRestore<'a> {
    Manual(usize),
    Startup(Option<&'a mut usize>),
}

impl TabMeta {
    pub(super) fn from_session(tab: &TabSession, launch: LaunchSession) -> Self {
        Self {
            custom_name: tab.custom_name.clone(),
            color: tab.color,
            shell_tag: NebulaWorkspace::launch_shell_tag(&launch),
            launch: Some(launch),
            ..Self::default()
        }
    }
}

impl NebulaWorkspace {
    pub(super) fn save_clean_window_session(
        &mut self,
        window: &Window,
        cx: &mut App,
    ) -> std::io::Result<()> {
        windowing::save_current_window_session(
            self.runtime_window_id,
            self.snapshot_session(cx),
            session_persistence::SaveReason::WindowClose,
            window,
            cx,
        )
    }

    /// 冷启动回退（没有恢复出任何标签）时首个终端的 cwd：与 `add_terminal`
    /// 同一合同，设置页「启动目录」优先，未设置或失效时才继承进程启动目录。
    pub(super) fn cold_start_cwd() -> Option<std::path::PathBuf> {
        let settings = pebrel_settings::RuntimeSettings::load();
        let wsl = crate::platform::launch_directory::is_wsl(
            super::shell_launch::startup_shell_in(None, &settings).as_ref(),
        );
        cold_start_cwd(
            super::shell_launch::configured_directory_in(&settings, || wsl),
            (!wsl).then(|| std::env::current_dir().ok()).flatten(),
        )
    }

    pub(super) fn restore_prepared_session(
        &mut self,
        session: &crate::session::Session,
        resume_ai: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let restored = self.restore_session_tabs(session, resume_ai, window, cx) > 0;
        if restored {
            self.active = session.active_tab.min(self.tabs.len().saturating_sub(1));
            self.focus_active(window, cx);
        }
        restored
    }

    fn restore_session_tabs(
        &mut self,
        session: &crate::session::Session,
        resume_ai: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let active_tab = session.active_tab.min(session.tabs.len().saturating_sub(1));
        let mut slots = 0usize;
        session
            .tabs
            .iter()
            .enumerate()
            .filter(|(index, tab)| {
                if let Some(title) = session.sleeping_tabs.get(index)
                    && live_recovery::recovering(cx)
                {
                    return self.restore_sleeping_tab(tab, title, cx);
                }
                let restore = TabRestore::Startup((*index != active_tab).then_some(&mut slots));
                self.restore_tab_with_stagger(tab, resume_ai, restore, window, cx)
            })
            .count()
    }

    /// 启动恢复：断路器跳闸就隔离现场并走干净路径；标签重建后提示
    /// 会话仍在启动（崩溃现场多一句来源说明）。返回是否恢复出了 tab。
    pub(super) fn try_restore_session(
        &mut self,
        resume_ai: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::display::ToastKind;
        let language = crate::gpui_shell::config::ui_language(cx);

        let Some(mut session) = crate::session::load() else { return false };
        if !crate::session::should_restore(&session) {
            if !session.tabs.is_empty() {
                // 连续几次启动都没活到第一次自动保存：把「一恢复就崩」的
                // 现场挪去隔离文件（唯一的诊断材料），本次干净启动。
                if let Some(path) = crate::session::quarantine() {
                    crate::gpui_shell::toast::banner(
                        window,
                        cx,
                        ToastKind::Warning,
                        language.format(
                            Message::WorkspaceRecoverySkipped,
                            &[("path", &path.display().to_string())],
                        ),
                    );
                }
            }
            // Quarantine applies to the crashed layout. A surviving host can
            // still supply clean tabs without any input from that snapshot.
            let mut orphans = crate::session::Session::new(0, Vec::new());
            live_recovery::reconcile(std::slice::from_mut(&mut orphans), cx);
            return self.restore_prepared_session(&orphans, false, window, cx);
        }
        let crashed = crate::session::was_crash(&session);
        crate::session::mark_boot_attempt(&mut session);
        live_recovery::reconcile(std::slice::from_mut(&mut session), cx);
        let restored = self.restore_session_tabs(&session, resume_ai, window, cx);
        if restored == 0 {
            return false;
        }
        self.active = session.active_tab.min(self.tabs.len().saturating_sub(1));
        self.focus_active(window, cx);
        let message = if crashed {
            Message::SessionTabsReopenedAfterCrash
        } else {
            Message::SessionTabsReopened
        };
        let text = language.format(message, &[("count", &restored.to_string())]);
        crate::gpui_shell::toast::toast(window, cx, ToastKind::Info, text);
        cx.notify();
        true
    }

    /// 按保存的逐 pane 启动环境重建分屏树。旧文件缺少逐 pane 描述时，
    /// 首 pane 沿用 tab launch，其余 pane 保持旧格式的默认 shell 回退。
    pub(super) fn restore_tab(
        &mut self,
        tab: &crate::session::TabSession,
        resume_ai: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.restore_tab_at(tab, resume_ai, self.tabs.len(), window, cx)
    }

    pub(super) fn restore_tab_at(
        &mut self,
        tab: &crate::session::TabSession,
        resume_ai: bool,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.restore_tab_with_stagger(tab, resume_ai, TabRestore::Manual(at), window, cx)
    }

    fn restore_tab_with_stagger(
        &mut self,
        tab: &crate::session::TabSession,
        resume_ai: bool,
        source: TabRestore<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::session::LayoutSession;

        let (at, mut background_agent_slots, automatic) = match source {
            TabRestore::Manual(at) => (at, None, false),
            TabRestore::Startup(slots) => (self.tabs.len(), slots, true),
        };
        let live_startup = automatic && live_recovery::recovering(cx);
        let layout = tab.layout.clone().unwrap_or(LayoutSession::Pane {
            pane_id: None,
            pty_identity: None,
            custom_name: None,
            launch: None,
            cwd: tab.cwd.clone(),
            agent: None,
        });
        // v1-v3 / 早期 GPUI 快照没有 launch，按共享 schema 回退 Default；
        // v4 的 Shell/Profile/Ssh 必须原样用于首 Pane，不能再次读取当前默认。
        let saved_launch = tab.launch.clone().unwrap_or(LaunchSession::Default);
        let grid = self.initial_grid;
        let mut panes: Vec<TerminalPane> = Vec::new();
        for (index, leaf) in layout.leaves().into_iter().enumerate() {
            let LayoutSession::Pane { pane_id, pty_identity, cwd, agent, launch, custom_name } =
                leaf
            else {
                continue;
            };
            let mut launch_session = launch.clone().unwrap_or_else(|| {
                if index == 0 { saved_launch.clone() } else { LaunchSession::Default }
            });
            let attach = live_startup && live_recovery::is_local(&launch_session);
            if !attach && matches!(launch_session, LaunchSession::Default) {
                launch_session = super::shell_launch::configured_local_launch(cx);
            }
            let command_owns_input = matches!(launch_session, LaunchSession::Command { .. });
            let guest_directory =
                tab_duplication::inherit_guest_directory(&mut launch_session, cwd);
            let local_cwd =
                if guest_directory || matches!(launch_session, LaunchSession::Ssh { .. }) {
                    None
                } else {
                    crate::session::valid_dir(cwd)
                };
            let launch = match &launch_session {
                LaunchSession::Ssh { host } => {
                    crate::gpui_shell::terminal::view::TerminalLaunch::Ssh {
                        destination: host.clone(),
                        cwd: (!cwd.is_empty()).then(|| cwd.clone()),
                        resume_target: None,
                    }
                },
                _ => Self::terminal_launch_from_session(&launch_session, local_cwd),
            };
            let mut pane = if attach {
                let Some((id, identity)) = pane_id.zip(pty_identity.as_deref()) else {
                    return false;
                };
                let view =
                    cx.new(|cx| TerminalView::attach(id, identity, grid, launch, window, cx));
                if let Some(agent) = agent {
                    view.update(cx, |view, _| view.attach_agent(agent.clone()));
                }
                Self::subscribe_pane(id, view, window, cx)
            } else {
                self.new_pane(grid, launch, None, window, cx)
            };
            pane.custom_name = custom_name.as_deref().and_then(rename::normalized_name);
            if !matches!(
                launch_session,
                LaunchSession::Default
                    | LaunchSession::Profile { .. }
                    | LaunchSession::Command { .. }
            ) {
                pane.view.update(cx, |view, _| view.session_launch = launch_session);
            }
            // Display and persist the restored location while the guest shell
            // starts; subsequent OSC reports remain authoritative.
            if guest_directory {
                pane.view.update(cx, |view, cx| {
                    view.seed_restored_cwd(cwd.clone(), cx);
                });
            }
            if resume_ai
                && !attach
                && !command_owns_input
                && let Some(agent) = agent
            {
                let delay = match background_agent_slots.as_deref_mut() {
                    Some(slots) => {
                        *slots = slots.saturating_add(1);
                        AGENT_RESTORE_STAGGER.saturating_mul(*slots as u32)
                    },
                    None => std::time::Duration::ZERO,
                };
                pane.view.update(cx, |view, cx| {
                    view.restore_agent_with_delay(agent.clone(), delay, cx);
                });
            }
            panes.push(pane);
        }
        if panes.is_empty() {
            return false;
        }
        let mut ids = panes.iter().map(|pane| pane.id).collect::<Vec<_>>().into_iter();
        let (tree, _) = crate::gpui_shell::session_restore::tree_from_layout(&layout, &mut || {
            ids.next().unwrap_or(0)
        });
        let focused =
            panes.get(tab.active_pane).or_else(|| panes.first()).map(|pane| pane.id).unwrap_or(0);
        // 冷恢复由调用方追加，复制标签则使用新标签插入位置。
        // 重命名与色标随会话一起回来（旧壳同合同）。
        self.insert_tab_at(
            at,
            WorkspaceTab::Terminal { panes, tree, focused, zoomed: false, broadcast: false },
            TabMeta::from_session(tab, saved_launch),
        );
        true
    }

    /// 当前工作区 → 共享 v4 快照。设置/文档/图片 tab 不进会话（旧壳同
    /// 合同）；AI 会话身份优先取 hook 直报的精确 id，退而取可解析的前台
    /// 程序名（claude 无 id 恢复成 `--continue`，安全判定在 schema 层）。
    ///
    /// 快照一律带 `boot_attempts = 0`：断路器只回答「这次启动活到了第一次
    /// 自动保存没有」（session.rs 模块合同）。agent 恢复目标尚未被 hook /
    /// 探针确认是另一回事——codex 停在 hooks 信任、目录选择或「已在别处
    /// 打开」的提示上可以是几小时，正常退出照样算一次失败的话，三次就把
    /// 整个工作区（含所有普通 tab）隔离掉了。未确认的目标本身仍随
    /// `session_agent()` 落盘，下次启动照旧接续。
    pub(crate) fn snapshot_session(&self, cx: &App) -> crate::session::Session {
        self.capture_session(cx, crate::session_host::identity)
    }

    pub(super) fn export_snapshot(&self, cx: &App) -> crate::session::Session {
        let mut session = self.capture_session(cx, |_| None);
        session.sleeping_tabs.clear();
        session
    }

    fn capture_session(
        &self,
        cx: &App,
        identity: impl Fn(u64) -> Option<String>,
    ) -> crate::session::Session {
        use crate::session::Session;

        let mut session = Session::new(0, Vec::new());
        let tabs = &mut session.tabs;
        for (ix, tab) in self.tabs.iter().enumerate() {
            if let WorkspaceTab::Sleeping(saved) = tab {
                if ix == self.active {
                    session.active_tab = tabs.len();
                }
                session.sleeping_tabs.insert(tabs.len(), saved.title.to_string());
                tabs.push(saved.session(self.meta(ix)));
                continue;
            }
            let WorkspaceTab::Terminal { panes, tree, focused, .. } = tab else { continue };
            if ix == self.active {
                session.active_tab = tabs.len();
            }
            let leaf_data = |id: u64| {
                let Some(pane) = panes.iter().find(|pane| pane.id == id) else {
                    return (String::new(), None, None, None, None);
                };
                let view = pane.view.read(cx);
                let agent = view.session_agent();
                (
                    view.cwd.clone(),
                    agent,
                    Some(view.session_launch.clone()),
                    pane.custom_name.clone(),
                    if view.session.is_some() && live_recovery::is_local(&view.session_launch) {
                        identity(id)
                    } else {
                        None
                    },
                )
            };
            let layout = crate::gpui_shell::session_restore::layout_from_tree(tree, &leaf_data);
            let cwd = panes
                .iter()
                .find(|pane| pane.id == *focused)
                .map(|pane| pane.view.read(cx).cwd.clone())
                .unwrap_or_default();
            let meta = self.meta(ix);
            let first_leaf = tree.first_leaf();
            let launch = meta.launch.clone().unwrap_or_else(|| {
                // 兼容本次修复前已经在内存中的 Tab：SSH 仍可从首 Pane 取回；
                // 旧本地 Tab 已经没有身份信息，只能诚实落为 Default。
                panes
                    .iter()
                    .find(|pane| pane.id == first_leaf)
                    .and_then(|pane| pane.view.read(cx).ssh_destination.clone())
                    .map(|host| LaunchSession::Ssh { host })
                    .unwrap_or(LaunchSession::Default)
            });
            let active_pane = tree.leaves().iter().position(|id| id == focused).unwrap_or(0);
            tabs.push(TabSession {
                cwd,
                custom_name: meta.custom_name,
                color: meta.color,
                launch: Some(launch),
                layout: Some(layout),
                active_pane,
            });
        }
        session
    }
}

/// 开机自启动快捷方式把进程启动目录固定为 `%USERPROFILE%`；只看进程 cwd
/// 会让首个终端无视「启动目录」，与 Ctrl+T 新标签不一致（#479）。
fn cold_start_cwd(
    startup_directory: Option<std::path::PathBuf>,
    launch_cwd: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    startup_directory.or(launch_cwd)
}

#[cfg(test)]
mod cold_start_tests {
    use super::cold_start_cwd;
    use std::path::PathBuf;

    #[test]
    fn configured_startup_directory_wins_over_the_launch_directory() {
        let home = PathBuf::from("C:/Users/fixture");
        let configured = PathBuf::from("C:/Users/fixture/workspace");
        assert_eq!(cold_start_cwd(Some(configured.clone()), Some(home)), Some(configured));
    }

    #[test]
    fn unset_startup_directory_keeps_inheriting_the_launch_directory() {
        let home = PathBuf::from("C:/Users/fixture");
        assert_eq!(cold_start_cwd(None, Some(home.clone())), Some(home));
        assert_eq!(cold_start_cwd(None, None), None);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn multi_tab_restore_runs_active_tab_immediately_and_staggers_background_agents(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::{AGENT_RESTORE_STAGGER, NebulaWorkspace, WorkspaceTab, windowing};
        use crate::session::{AgentSession, LaunchSession, LayoutSession, Session, TabSession};
        use gpui::AppContext as _;
        use gpui_component::Root;
        use pebrel_terminal::event::Event;
        use pebrel_terminal::event_loop::Msg;
        use pebrel_terminal::vte::ansi::Processor;
        use std::time::Duration;

        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            cx.set_reduce_motion(true);
        });
        let mut workspace = None;
        let (_, window) = cx.add_window_view(|window, cx| {
            let entity = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            workspace = Some(entity.clone());
            Root::new(entity, window, cx)
        });
        let mut window = window.clone();
        let workspace = workspace.unwrap();

        let make_tab = |source: &str, id: &str| {
            let launch = LaunchSession::Shell {
                name: "missing".into(),
                program: "pebrel-test-missing-shell-executable".into(),
                args: vec![],
            };
            let agent = AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                source: source.into(),
                session_id: Some(id.into()),
                session_file: None,
            };
            TabSession {
                cwd: String::new(),
                custom_name: None,
                color: None,
                launch: Some(launch.clone()),
                layout: Some(LayoutSession::Pane {
                    pane_id: None,
                    pty_identity: None,
                    custom_name: None,
                    cwd: String::new(),
                    agent: Some(agent),
                    launch: Some(launch),
                }),
                active_pane: 0,
            }
        };
        let session = Session::new(
            1,
            vec![
                make_tab("antigravity", "bg-first"),
                make_tab("codex", "active-center"),
                make_tab("claude", "bg-last"),
            ],
        );

        let receivers = window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                assert!(workspace.restore_prepared_session(&session, true, window, cx));
                assert_eq!((workspace.tabs.len(), workspace.active), (3, 1));

                // Every saved agent must already be durable in snapshots before any timer elapses.
                let snapshot = workspace.snapshot_session(cx);
                let ids: Vec<_> = snapshot
                    .tabs
                    .iter()
                    .filter_map(|tab| match &tab.layout {
                        Some(LayoutSession::Pane { agent: Some(agent), .. }) => {
                            agent.session_id.as_deref()
                        },
                        _ => None,
                    })
                    .collect();
                assert_eq!(ids, ["bg-first", "active-center", "bg-last"]);

                // Install test PTYs and feed shell prompt readiness into all 3 tabs.
                let receivers = workspace
                    .tabs
                    .iter()
                    .map(|tab| {
                        let WorkspaceTab::Terminal { panes, .. } = tab else {
                            panic!("expected terminal tab");
                        };
                        panes[0].view.update(cx, |view, cx| {
                            let receiver = view.install_completion_test_session();
                            let mut parser: Processor = Processor::new();
                            parser.advance(
                                &mut *view.session.as_ref().unwrap().term.lock(),
                                b"\x1b]133;A\x07user@host:~$ ",
                            );
                            view.remote_files_test_event(Event::Wakeup, cx);
                            receiver
                        })
                    })
                    .collect::<Vec<_>>();
                let checkpoint = workspace.capture_session(cx, |id| Some(format!("pty-{id}")));
                let export = workspace.export_snapshot(cx);
                for (index, tab) in checkpoint.tabs.iter().enumerate() {
                    let id = workspace.tabs[index].focused_view().unwrap().read(cx).pane_id;
                    assert!(matches!(
                        &tab.layout,
                        Some(LayoutSession::Pane { pane_id: Some(saved), pty_identity: Some(token), .. })
                            if *saved == id && token == &format!("pty-{id}")
                    ));
                    assert!(matches!(
                        export.tabs[index].layout,
                        Some(LayoutSession::Pane { pane_id: None, pty_identity: None, .. })
                    ));
                }
                receivers
            })
        });

        let submitted_text = |receiver: &std::sync::mpsc::Receiver<Msg>| {
            let bytes: Vec<u8> = receiver
                .try_iter()
                .filter_map(|msg| match msg {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        };

        // Active tab (index 1) launches immediately; background tabs wait.
        assert_eq!(submitted_text(&receivers[1]), "codex resume active-center");
        assert!(submitted_text(&receivers[0]).is_empty());
        assert!(submitted_text(&receivers[2]).is_empty());

        // First stagger slot releases background tab 0 while tab 2 still waits.
        window.executor().advance_clock(AGENT_RESTORE_STAGGER);
        window.run_until_parked();
        assert_eq!(submitted_text(&receivers[0]), "agy --conversation bg-first");
        assert!(submitted_text(&receivers[2]).is_empty());

        // Focusing background tab 2 releases its stagger immediately without duplicate replay.
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.activate_tab(2, window, cx));
        });
        assert_eq!(submitted_text(&receivers[2]), "claude --resume bg-last");
        window.executor().advance_clock(AGENT_RESTORE_STAGGER + Duration::from_millis(50));
        window.run_until_parked();
        assert!(submitted_text(&receivers[2]).is_empty());
    }
}
