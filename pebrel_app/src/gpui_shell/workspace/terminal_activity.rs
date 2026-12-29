//! Terminal presentation activity and semantic event routing for the workspace.

use super::*;

/// Chrome animation reuses the terminal's painted subtree until its own state,
/// bounds or inherited text style changes. Both pane layouts use this boundary.
pub(super) fn terminal_surface(pane: &TerminalPane) -> gpui::ViewElement<Entity<TerminalView>> {
    pane.view.clone().cached(gpui::StyleRefinement::default().size_full())
}

impl WorkspaceTab {
    /// Shared with the zoomed/single-pane renderer, including its empty-focus fallback.
    pub(super) fn primary_terminal_pane(&self) -> Option<&TerminalPane> {
        let Self::Terminal { panes, focused, .. } = self else { return None };
        panes.iter().find(|pane| pane.id == *focused).or_else(|| panes.first())
    }
}

impl NebulaWorkspace {
    /// 创建一个 pane 实体（分配 id、spawn 会话、挂宿主订阅）；调用方决定
    /// 它进新 tab 还是接进某棵分屏树。
    pub(super) fn new_pane(
        &mut self,
        grid: (u16, u16),
        launch: crate::gpui_shell::terminal::view::TerminalLaunch,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TerminalPane {
        self.new_pane_with_env(grid, launch, command, &Default::default(), window, cx)
    }

    pub(super) fn new_pane_with_env(
        &mut self,
        grid: (u16, u16),
        launch: crate::gpui_shell::terminal::view::TerminalLaunch,
        command: Option<String>,
        env: &crate::profile_environment::ProfileEnvironment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TerminalPane {
        let pane_id = live_recovery::allocate(&mut self.next_pane_id, cx);
        let view = cx.new(|cx| TerminalView::start(pane_id, grid, launch, None, env, window, cx));
        let pane = Self::subscribe_pane(pane_id, view, window, cx);
        if let Some(command) = command {
            pane.view.update(cx, |view, cx| view.run_command(command, cx));
        }
        pane
    }

    pub(super) fn subscribe_pane(
        pane_id: u64,
        view: Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TerminalPane {
        let subscription = cx.subscribe_in(&view, window, Self::on_terminal_event);
        TerminalPane {
            id: pane_id,
            custom_name: None,
            name_history: Vec::new(),
            view,
            _subscription: subscription,
        }
    }

    pub(super) fn add_terminal_with_hold(
        &mut self,
        launch: crate::session::LaunchSession,
        cwd: Option<std::path::PathBuf>,
        hold: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let pane_id = self.add_terminal_with(launch, cwd, None, window, cx);
        // Creation and exit subscription delivery run on the UI thread, so this
        // is installed before even an immediately exiting child is dispatched.
        if hold && let Some(view) = self.tabs[self.active].focused_view() {
            view.update(cx, |view, _| view.hold_on_exit());
        }
        pane_id
    }

    pub(super) fn on_terminal_event(
        &mut self,
        view: &Entity<TerminalView>,
        event: &TerminalViewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalViewEvent::SessionIdentityChanged => {
                if let Err(error) = windowing::save_current_window_session(
                    self.runtime_window_id,
                    self.snapshot_session(cx),
                    session_persistence::SaveReason::Checkpoint,
                    window,
                    cx,
                ) {
                    log::warn!("Could not checkpoint native recovery identity: {error}");
                }
            },
            // OSC 7 cwd 与标题共用这条事件。只有当前聚焦 pane 能驱动共享文件树；
            // 后台 pane 的提示符更新不能把前台目录覆盖掉。
            TerminalViewEvent::TitleChanged => {
                let is_active_pane = self
                    .tabs
                    .get(self.active)
                    .and_then(WorkspaceTab::focused_view)
                    .is_some_and(|active| active.entity_id() == view.entity_id());
                if is_active_pane {
                    self.sync_side_panel_to_active(false, cx);
                }
                cx.notify();
            },
            TerminalViewEvent::HostIconChanged => cx.notify(),
            TerminalViewEvent::Exited => {
                if let Some((tab_ix, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.runtime_hub.record_pane_exited(self.runtime_window_id, pane_id);
                    if view.read(cx).retain_on_exit() {
                        cx.notify();
                    } else {
                        self.close_pane(tab_ix, pane_id, window, cx);
                    }
                }
            },
            TerminalViewEvent::ChooseShell => self.open_shell_palette(window, cx),
            TerminalViewEvent::FocusRequested => {
                if let Some((tab_ix, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.focus_pane(tab_ix, pane_id, window, cx);
                }
            },
            // SSH 连接卡片的取消/关闭：这个 pane 除了这条连接没有别的
            // 内容（旧壳 TabRequest::Close 同一裁定）。
            TerminalViewEvent::RequestClose => {
                if let Some((tab_ix, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.request_close_pane(tab_ix, pane_id, window, cx);
                }
            },
            TerminalViewEvent::RetrySsh(destination) => {
                if let Some((tab_ix, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.retry_ssh_pane(tab_ix, pane_id, destination.clone(), window, cx);
                }
            },
            TerminalViewEvent::FontSizeChanged => self.apply_runtime_settings(cx),
            // 任务栏是窗口级的，只反映**正被看着的那个 pane**：后台 tab 里的
            // 构建进度投到同一个按钮上只会互相覆盖，读数还不如没有。
            TerminalViewEvent::ProgressChanged(progress) => {
                if let Some((tab_ix, pane_id)) = self.locate_pane(view.entity_id())
                    && tab_ix == self.active
                    && matches!(
                        self.tabs.get(tab_ix),
                        Some(WorkspaceTab::Terminal { focused, .. }) if *focused == pane_id
                    )
                {
                    crate::taskbar::apply(windowing::native_hwnd(window).unwrap_or(0), *progress);
                }
                // 后台 pane 也要刷新自己的 tab badge；一次协议事件只触发一次
                // workspace render，只有 Running 状态会在 render 后续接共享时钟。
                cx.notify();
            },
            TerminalViewEvent::Bell => {
                if let Some((tab_ix, _)) = self.locate_pane(view.entity_id())
                    && tab_ix != self.active
                {
                    if let Some(meta) = self.tab_meta.get_mut(tab_ix) {
                        meta.has_bell = true;
                    }
                    cx.notify();
                }
            },
            // 视图无条件上报用户输入，宿主在事件发生时检查广播开关并扇出。
            TerminalViewEvent::UserInput(input) => {
                if let Some((_, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.fan_out_broadcast(pane_id, input, cx);
                }
            },
            TerminalViewEvent::AiAttention(attention) => {
                if let Some((_, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.deliver_pane_notification(
                        pane_id,
                        crate::notify::Notification::AiTurn {
                            program: attention.source.clone(),
                            message: Some(attention.summary_for_pane(pane_id)),
                            attention: true,
                        },
                        window,
                        cx,
                    );
                }
            },
            TerminalViewEvent::ZmodemCancelled => {
                let text = crate::gpui_shell::config::ui_language(cx)
                    .text(crate::i18n::Message::TerminalZmodemCancelled);
                crate::gpui_shell::toast::toast(
                    window,
                    cx,
                    crate::display::ToastKind::Warning,
                    text,
                );
            },
            TerminalViewEvent::AiTurnDone(event) => {
                if self.runtime_hub.has_delegation_work() {
                    let event = event.clone();
                    cx.defer(move |cx| windowing::complete_ai_turn(&event, cx));
                }
            },
            TerminalViewEvent::Notification(notification) => {
                if let Some((_, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.deliver_pane_notification(pane_id, notification.clone(), window, cx);
                }
            },
            TerminalViewEvent::SelectionContextMenuRequested { position, text } => {
                if let Some((_, pane_id)) = self.locate_pane(view.entity_id()) {
                    self.open_terminal_selection_context_menu(
                        view.clone(),
                        pane_id,
                        *position,
                        text.clone(),
                        window,
                        cx,
                    );
                }
            },
        }
    }

    pub(super) fn set_window_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        self.window_hidden = hidden;
        // A hidden native window may never get another frame. On reveal, render
        // chooses the final tab and panes after the caller has restored focus.
        if hidden {
            self.sync_terminal_activity(false, cx);
        }
    }

    pub(super) fn sync_terminal_activity(&self, foreground_frame: bool, cx: &mut Context<Self>) {
        let hidden = match self.window_role {
            windowing::WindowRole::Regular => self.window_hidden,
            windowing::WindowRole::QuickTerminal => windowing::quick_terminal_hidden(self, cx),
        };
        for (index, tab) in self.tabs.iter().enumerate() {
            let WorkspaceTab::Terminal { panes, tree, zoomed, .. } = tab else { continue };
            let active = index == self.active && !self.settings_open && !hidden;
            let show_all = active && !*zoomed && !tree.is_leaf();
            let primary = if active && !show_all {
                tab.primary_terminal_pane().map(|pane| pane.id)
            } else {
                None
            };
            for pane in panes {
                let visible = show_all || primary == Some(pane.id);
                let view = pane.view.read(cx);
                let changed = view.output_visible() != visible;
                let read = foreground_frame && visible && view.has_unread_completion();
                if !changed && !read {
                    continue;
                }
                pane.view.update(cx, |view, cx| {
                    if changed {
                        view.set_output_visible(visible, cx);
                    }
                    if read {
                        view.mark_completion_seen();
                    }
                });
                #[cfg(all(test, feature = "gpui-test-support"))]
                if changed && let Some(count) = cx.try_global::<tests::VisibilityUpdates>() {
                    count.0.set(count.0.get() + 1);
                }
            }
        }
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    mod session_failure;
    mod sidebar_wheel;

    use super::*;
    use crate::gpui_shell::prelude::IconName;
    use crate::gpui_shell::terminal::element::snapshot_probe::{self, PaintedSnapshot};
    use crate::gpui_shell::terminal::view::TerminalLaunch;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use pebrel_terminal::event::Event;
    use pebrel_terminal::event_loop::Msg;
    use std::cell::Cell;
    use std::sync::mpsc::Receiver;

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.run_until_parked();
    }

    fn feed(terminal: &mut TerminalView, bytes: &[u8]) {
        let mut term = terminal.session.as_ref().unwrap().term.lock();
        let mut parser = pebrel_terminal::vte::ansi::Processor::<
            pebrel_terminal::vte::ansi::StdSyncHandler,
        >::default();
        parser.advance(&mut *term, bytes);
    }

    fn painted(terminal: &Entity<TerminalView>, cx: &mut VisualTestContext) -> PaintedSnapshot {
        cx.update(|_, cx| snapshot_probe::last(terminal.entity_id(), cx))
    }

    fn open_painted_workspace(
        pane_counts: &[usize],
        cx: &mut TestAppContext,
    ) -> (Entity<NebulaWorkspace>, Vec<Entity<TerminalView>>, Vec<Receiver<Msg>>, VisualTestContext)
    {
        cx.set_assets(crate::gpui_shell::assets::NebulaAssets);
        cx.update(|cx| {
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            cx.set_reduce_motion(true);
            snapshot_probe::enable(cx);
        });
        let mut workspace = None;
        let mut terminals = Vec::new();
        let mut receivers = Vec::new();
        let (_, window) = cx.add_window_view(|window, cx| {
            let entity = cx.new(|cx| {
                let mut workspace = NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                );
                workspace.tabs_position = pebrel_settings::TabsPositionName::Sidebar;
                for &pane_count in pane_counts {
                    let panes: Vec<_> = (0..pane_count)
                        .map(|_| {
                            let pane = workspace.new_pane(
                                (80, 24),
                                TerminalLaunch::Local {
                                    cwd: None,
                                    shell: Some(pebrel_terminal::tty::Shell::new(
                                        "pebrel-test-missing-shell-executable".into(),
                                        vec![],
                                    )),
                                    shell_name: None,
                                },
                                None,
                                window,
                                cx,
                            );
                            receivers.push(pane.view.update(cx, |view, _| {
                                let receiver = view.install_completion_test_session();
                                feed(view, b"\x1b[2 qcache-output");
                                view.running_program = Some("cache-fixture-command".into());
                                receiver
                            }));
                            pane
                        })
                        .collect();
                    terminals.extend(panes.iter().map(|pane| pane.view.clone()));
                    let focused = panes[0].id;
                    let mut tree = SplitTree::Leaf(focused);
                    if panes.len() == 2 {
                        tree.split_leaf(focused, panes[1].id, SplitDirection::LeftRight, 0.5);
                    }
                    workspace.tabs.push(WorkspaceTab::Terminal {
                        panes,
                        tree,
                        focused,
                        zoomed: false,
                        broadcast: false,
                    });
                    workspace.tab_meta.push(TabMeta::default());
                }
                let focus = terminals[0].read(cx).focus_handle.clone();
                window.focus(&focus, cx);
                workspace
            });
            workspace = Some(entity.clone());
            Root::new(entity, window, cx)
        });
        let mut window = window.clone();
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        window.update(|window, cx| {
            assert!(window.is_window_active());
            assert!(terminals[0].read(cx).focus_handle.is_focused(window));
        });
        window.simulate_resize(size(px(1280.0), px(900.0)));
        draw(&mut window);
        // Let the real startup viewport deadline land before measuring stable frames.
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        draw(&mut window);
        settle_sidebar_group_anchor(&mut window);
        for terminal in terminals.iter().take(pane_counts[0]) {
            assert!(painted(terminal, &mut window).text.contains("cache-output"));
        }
        (workspace.unwrap(), terminals, receivers, window)
    }

    fn assert_spinner_reuses_terminal_paint(
        workspace: &Entity<NebulaWorkspace>,
        terminals: &[Entity<TerminalView>],
        cx: &mut VisualTestContext,
    ) {
        let before: Vec<_> = terminals.iter().map(|terminal| painted(terminal, cx).count).collect();
        cx.update(|_, cx| cx.set_global(render::WorkspaceRenders(Cell::new(0))));
        let phase = workspace.read_with(cx, |workspace, _| {
            assert!(workspace.spinner_visible, "a real running badge must be painted");
            workspace.spinner_phase
        });
        for _ in 0..8 {
            assert_eq!(spinner_tick(cx), 1);
        }
        workspace.read_with(cx, |workspace, cx| {
            assert_ne!(workspace.spinner_phase, phase);
            assert_eq!(
                cx.global::<render::WorkspaceRenders>().0.get(),
                0,
                "inline rotation must not redraw workspace"
            );
        });
        // An unrelated ordinary redraw must still reuse the cached terminal subtree.
        draw(cx);
        let after: Vec<_> = terminals.iter().map(|terminal| painted(terminal, cx).count).collect();
        assert_eq!(after, before, "spinner frames must reuse actual terminal paint");
    }

    fn settle_sidebar_group_anchor(cx: &mut VisualTestContext) {
        // The grouping popover requests one frame when it first measures its
        // anchor. Settle the mount before measuring ongoing spinner demand.
        cx.update(|window, cx| window.simulate_next_frame(cx));
        draw(cx);
    }

    fn spinner_tick(cx: &mut VisualTestContext) -> usize {
        cx.executor().advance_clock(Duration::from_nanos(1_000_000_000 / 60));
        cx.run_until_parked();
        // GPUI flushes dirty windows automatically. Never force a draw here:
        // the next inline update must come from the retained arc alone.
        let callbacks = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        callbacks
    }

    #[track_caller]
    fn assert_spinner_running(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) {
        let phase = workspace.read_with(cx, |workspace, _| {
            assert!(workspace.spinner_visible);
            workspace.spinner_phase
        });
        assert_eq!(spinner_tick(cx), 1, "visible badges share one workspace frame callback");
        assert_ne!(workspace.read_with(cx, |workspace, _| workspace.spinner_phase), phase);
        assert_eq!(spinner_tick(cx), 1, "a retained inline arc must renew frame demand");
    }

    #[track_caller]
    fn assert_spinner_stopped(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) {
        let phase = workspace.read_with(cx, |workspace, _| {
            assert!(!workspace.spinner_visible);
            workspace.spinner_phase
        });
        // The last visible paint may already have queued one callback. It must
        // expire without advancing phase or renewing itself after the hide.
        assert!(spinner_tick(cx) <= 1);
        assert_eq!(workspace.read_with(cx, |workspace, _| workspace.spinner_phase), phase);
        assert_eq!(spinner_tick(cx), 0, "hidden badges must leave no frame demand");
    }

    fn click_tabs_header(cx: &mut VisualTestContext) {
        let position = cx.debug_bounds("sidebar-tabs-header").unwrap().center();
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
        draw(cx);
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        draw(cx);
    }

    fn scroll_top_tabs(
        position: gpui::Point<Pixels>,
        delta: gpui::Point<Pixels>,
        cx: &mut VisualTestContext,
    ) {
        cx.simulate_event(gpui::ScrollWheelEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(delta),
            touch_phase: gpui::TouchPhase::Moved,
            modifiers: Modifiers::default(),
        });
        cx.simulate_mouse_move(point(px(1200.0), px(850.0)), None, Modifiers::default());
        draw(cx);
    }

    #[gpui::test]
    fn remote_host_icon_changes_the_existing_tab_presentation(cx: &mut TestAppContext) {
        use crate::gpui_shell::workspace::tab_presentation::TabIcon;

        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        terminals[0].update(&mut window, |view, cx| {
            view.ssh_destination = Some("fixture-host".into());
            view.running_program = None;
            view.apply_ssh_host_icon(None, cx);
        });
        let icon = |window: &VisualTestContext| {
            workspace
                .read_with(window, |workspace, cx| workspace.tab_presentation(0, cx, false).icon)
        };
        assert!(matches!(icon(&window), TabIcon::Symbol(IconName::Network)));
        terminals[0].update(&mut window, |view, cx| view.apply_ssh_host_icon(Some("ubuntu"), cx));
        draw(&mut window);
        assert!(matches!(icon(&window), TabIcon::Host(host) if host.id == "ubuntu"));
    }

    #[gpui::test]
    fn tab_leading_slot_keeps_its_position_during_ssh_and_icon_changes(cx: &mut TestAppContext) {
        use crate::gpui_shell::workspace::tab_presentation::TabIcon;
        use pebrel_settings::TabsPositionName::{Sidebar, Top};

        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        let artwork = crate::shell_detect::shell_artwork("pwsh").unwrap();
        for (position, icon_id, title_id) in [
            (Sidebar, "sidebar-tab-icon-0", "sidebar-tab-title-0"),
            (Top, "top-tab-icon-0", "top-tab-title-0"),
        ] {
            window.simulate_resize(size(px(840.0), px(560.0)));
            workspace.update(&mut window, |workspace, cx| {
                workspace.tabs_position = position;
                cx.notify();
            });
            terminals[0].update(&mut window, |view, cx| {
                view.running_program = None;
                view.progress = crate::taskbar::TaskProgress::None;
                view.shell_artwork = Some(artwork);
                cx.notify();
            });
            draw(&mut window);
            let bounds = window.debug_bounds(icon_id).unwrap();
            let title_left = window.debug_bounds(title_id).unwrap().left();
            assert!(bounds.right() <= title_left);
            for (program, shell_visible) in [("ssh", true), ("git", false)] {
                terminals[0].update(&mut window, |view, cx| {
                    view.running_program = Some(program.into());
                    view.progress = crate::taskbar::TaskProgress::Indeterminate;
                    cx.notify();
                });
                draw(&mut window);
                assert_eq!(window.debug_bounds(icon_id), Some(bounds));
                assert_eq!(window.debug_bounds(title_id).unwrap().left(), title_left);
                workspace.read_with(&window, |workspace, cx| {
                    let presentation = workspace.tab_presentation(0, cx, false);
                    assert_eq!(presentation.activity, SidebarActivity::Running);
                    assert_eq!(
                        matches!(presentation.icon, TabIcon::Shell(icon) if icon == artwork),
                        shell_visible
                    );
                });
            }
        }
    }

    #[gpui::test]
    fn split_layout_control_updates_the_focused_shell_icon(cx: &mut TestAppContext) {
        use crate::gpui_shell::workspace::tab_presentation::TabIcon;
        use pebrel_settings::TabsPositionName::{Sidebar, Top};

        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[2], cx);
        let [bash, powershell] =
            ["bash", "pwsh"].map(|id| crate::shell_detect::shell_artwork(id).unwrap());
        for (terminal, artwork) in terminals.iter().zip([bash, powershell]) {
            terminal.update(&mut window, |view, cx| {
                view.running_program = None;
                view.shell_artwork = Some(artwork);
                cx.notify();
            });
        }
        let icon = |window: &VisualTestContext| {
            workspace.read_with(window, |workspace, cx| {
                let presentation = workspace.tab_presentation(0, cx, false);
                assert_eq!(presentation.pane_count, 2);
                assert!(presentation.shell_tag.is_none());
                presentation.icon
            })
        };
        for (position, icon_id, layout_id) in [
            (Sidebar, "sidebar-tab-icon-0", "sidebar-pane-count-0"),
            (Top, "top-tab-icon-0", "top-pane-count-0"),
        ] {
            workspace.update(&mut window, |workspace, cx| {
                workspace.tabs_position = position;
                cx.notify();
            });
            draw(&mut window);
            let slot = window.debug_bounds(icon_id).unwrap();
            assert!(matches!(icon(&window), TabIcon::Shell(artwork) if artwork == bash));
            for expected in [powershell, bash] {
                let layout = window.debug_bounds(layout_id).unwrap().center();
                window.simulate_mouse_down(layout, MouseButton::Left, Modifiers::default());
                window.simulate_mouse_up(layout, MouseButton::Left, Modifiers::default());
                draw(&mut window);
                assert!(matches!(icon(&window), TabIcon::Shell(artwork) if artwork == expected));
                assert_eq!(window.debug_bounds(icon_id), Some(slot));
            }
        }
    }

    #[gpui::test]
    fn switching_away_does_not_restore_a_viewed_completion(cx: &mut TestAppContext) {
        use crate::runtime_api::RuntimeTaskState;

        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1, 1], cx);
        let finish = |window: &mut VisualTestContext, sequence: u64| {
            terminals[0].update(window, |view, cx| {
                for (name, seq) in [("UserPromptSubmit", sequence), ("Stop", sequence + 1)] {
                    let payload = serde_json::json!({
                        "hook_event_name": name,
                        "bridge_sequence": seq,
                    });
                    let wire = format!("pebrel-hook/1 source=claude process=badge:1347\n{payload}");
                    view.remote_files_test_event(Event::AiHookEnvelope(wire.into_bytes()), cx);
                }
                assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
            });
        };
        let select = |window: &mut VisualTestContext, ix: usize| {
            let id = if ix == 0 { "sidebar-tab-0" } else { "sidebar-tab-1" };
            let row = window.debug_bounds(id).unwrap().center();
            window.simulate_mouse_down(row, MouseButton::Left, Modifiers::default());
            window.simulate_mouse_up(row, MouseButton::Left, Modifiers::default());
            draw(window);
            assert_eq!(workspace.read_with(window, |workspace, _| workspace.active), ix);
        };
        let badge = |window: &VisualTestContext| {
            workspace.read_with(window, |workspace, cx| {
                workspace.tab_presentation(0, cx, false).activity
            })
        };

        finish(&mut window, 1);
        draw(&mut window);
        select(&mut window, 1);
        assert_eq!(badge(&window), SidebarActivity::Idle);
        assert!(window.debug_bounds("sidebar-tab-activity-0").is_none());

        finish(&mut window, 3);
        draw(&mut window);
        assert!(matches!(badge(&window), SidebarActivity::Done | SidebarActivity::Completed));
        assert!(window.debug_bounds("sidebar-tab-activity-0").is_some());
        select(&mut window, 0);
        select(&mut window, 1);
        assert_eq!(badge(&window), SidebarActivity::Idle);
        assert!(window.debug_bounds("sidebar-tab-activity-0").is_none());
        assert_eq!(
            terminals[0].read_with(&window, |view, _| view.runtime_task_state()),
            RuntimeTaskState::Finished
        );

        // The selected tab in a background window is still unattended.
        select(&mut window, 0);
        window.deactivate_window();
        draw(&mut window);
        finish(&mut window, 5);
        draw(&mut window);
        assert!(matches!(
            terminals[0].read_with(&window, |view, _| view.sidebar_activity()),
            SidebarActivity::Done | SidebarActivity::Completed
        ));
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        draw(&mut window);
        select(&mut window, 1);
        assert_eq!(badge(&window), SidebarActivity::Idle);

        // An independent notification on the same tab is not a duplicate
        // completion. Reading the result must not acknowledge that bell.
        select(&mut window, 0);
        finish(&mut window, 7);
        workspace.update(&mut window, |ws, cx| {
            ws.tab_meta[0].has_bell = true;
            cx.notify();
        });
        draw(&mut window);
        assert!(workspace.read_with(&window, |ws, _| ws.tab_meta[0].has_bell));
        assert_eq!(
            terminals[0].read_with(&window, |view, _| view.sidebar_activity()),
            SidebarActivity::Idle
        );
    }

    #[gpui::test]
    fn sidebar_activity_shares_the_center_of_the_hover_close_button(cx: &mut TestAppContext) {
        let (_, _, _receivers, mut window) = open_painted_workspace(&[1], cx);
        let row = window.debug_bounds("sidebar-tab-0").unwrap();
        let activity = window.debug_bounds("sidebar-tab-activity-0").unwrap();
        window.simulate_mouse_move(row.center(), None, Modifiers::default());
        draw(&mut window);
        let close = window.debug_bounds("sidebar-close-tab-0").unwrap();
        assert!((activity.center().x - close.center().x).abs() <= px(0.5));
        assert!((activity.center().y - close.center().y).abs() <= px(0.5));
        assert!((row.center().y - close.center().y).abs() <= px(0.5));
    }

    #[gpui::test]
    fn dragging_sidebar_tabs_reorders_the_visible_recent_list(cx: &mut TestAppContext) {
        use crate::gpui_shell::workspace::sidebar_groups::{SidebarTabOrder, SidebarTabRow};

        let (workspace, _terminals, _receivers, mut window) =
            open_painted_workspace(&[1, 1, 1, 1], cx);
        workspace.update(&mut window, |workspace, cx| {
            let now = std::time::Instant::now();
            for (ix, age) in [3, 0, 4, 1].into_iter().enumerate() {
                let meta = &mut workspace.tab_meta[ix];
                meta.custom_name = Some(ix.to_string());
                meta.sidebar_selected = Some(now - Duration::from_secs(age));
            }
            workspace.sidebar_tab_layout.order = SidebarTabOrder::Recent;
            cx.notify();
        });
        draw(&mut window);
        let names = |window: &VisualTestContext| {
            workspace.read_with(window, |workspace, cx| {
                let rows = workspace.sidebar_tab_rows(cx);
                (0..rows.len())
                    .filter_map(|slot| match rows.row(slot) {
                        Some(SidebarTabRow::Tab(ix)) => workspace.tab_meta[ix].custom_name.clone(),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        let drag = |from: &'static str, to: &'static str, window: &mut VisualTestContext| {
            let start = window.debug_bounds(from).unwrap().center();
            let end = window.debug_bounds(to).unwrap().center();
            window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
            draw(window);
            window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            window.simulate_mouse_move(point(px(1200.0), px(850.0)), None, Modifiers::default());
            draw(window);
        };
        assert_eq!(names(&window), ["1", "3", "0", "2"]);
        drag("sidebar-tab-0", "sidebar-tab-1", &mut window);
        assert_eq!(names(&window), ["0", "1", "3", "2"]);
        drag("sidebar-tab-2", "sidebar-tab-3", &mut window);
        assert_eq!(names(&window), ["0", "1", "2", "3"]);
        workspace.read_with(&window, |workspace, _| {
            assert!(workspace.sidebar_tab_layout.order == SidebarTabOrder::Manual);
            assert_eq!(workspace.tab_meta[workspace.active].custom_name.as_deref(), Some("0"));
        });
    }

    #[gpui::test]
    fn losing_activation_cancels_tab_capture_without_committing_a_late_release(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[1, 1], cx);
        let start = window.debug_bounds("sidebar-tab-0").unwrap().center();
        let end = window.debug_bounds("sidebar-tab-1").unwrap().center();
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        window.simulate_mouse_down(start, MouseButton::Left, alt);
        // The first motion starts GPUI's cross-window payload and is consumed
        // by the row. A subsequent motion arms the local reorder overlay.
        window.simulate_mouse_move(start + point(px(0.0), px(10.0)), Some(MouseButton::Left), alt);
        window.update(|_, cx| assert!(cx.has_active_drag()));
        window.simulate_mouse_move(end, Some(MouseButton::Left), alt);
        draw(&mut window);
        workspace.read_with(&window, |workspace, _| {
            let drag = workspace.tab_drag.as_ref().unwrap();
            assert!(drag.active && drag.force_tear_out);
        });
        window.deactivate_window();
        draw(&mut window);
        assert!(!workspace.read_with(&window, |workspace, _| workspace.pointer_drag_active()));
        window.update(|_, cx| assert!(!cx.has_active_drag()));
        window.update(|window, _| window.activate_window());
        draw(&mut window);
        window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        draw(&mut window);
        workspace.read_with(&window, |workspace, _| {
            assert_eq!(workspace.tabs.len(), 2);
            assert_eq!(workspace.tabs[0].focused_view().unwrap(), &terminals[0]);
            assert_eq!(workspace.tabs[1].focused_view().unwrap(), &terminals[1]);
        });
        // A new click must get through the old full-window drag overlay.
        window.simulate_mouse_down(end, MouseButton::Left, Modifiers::default());
        window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        draw(&mut window);
        assert_eq!(workspace.read_with(&window, |workspace, _| workspace.active), 1);
        window.simulate_keystrokes("ctrl-a");
        assert!(
            receivers[1].try_iter().any(|m| matches!(m, Msg::Input(b) if b.as_ref() == b"\x01"))
        );
    }

    #[gpui::test]
    fn stale_divider_release_cannot_close_a_different_pane_or_steal_the_next_click(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[2], cx);
        let ids = |window: &VisualTestContext| {
            workspace.read_with(window, |ws, _| {
                let WorkspaceTab::Terminal { tree, .. } = &ws.tabs[0] else { panic!("lost tab") };
                tree.leaves()
            })
        };
        let original = ids(&window);
        for action in ["escape", "new-press", "swap"] {
            let divider = window.debug_bounds("split-divider-0-[]").unwrap().center();
            let edge = point(px(1278.0), divider.y);
            window.simulate_mouse_down(divider, MouseButton::Left, Modifiers::default());
            window.simulate_mouse_move(edge, Some(MouseButton::Left), Modifiers::default());
            draw(&mut window);
            assert!(workspace.read_with(&window, |ws, _| ws.split_drag.is_some()));
            match action {
                "escape" => window.simulate_keystrokes("escape"),
                "new-press" => {
                    let first = painted(&terminals[0], &mut window);
                    let inside = first.origin + point(px(16.0), px(8.0));
                    window.simulate_mouse_down(inside, MouseButton::Left, Modifiers::default());
                },
                _ => window.update(|window, cx| {
                    workspace.update(cx, |ws, cx| {
                        ws.swap_pane(pebrel_split::SplitNav::Right, window, cx)
                    });
                }),
            }
            window.simulate_mouse_up(edge, MouseButton::Left, Modifiers::default());
            draw(&mut window);
            assert!(!workspace.read_with(&window, |ws, _| ws.split_drag.is_some()));
            let mut expected = original.clone();
            if action == "swap" {
                expected.reverse();
            }
            assert_eq!(ids(&window), expected, "{action}");
            assert!(window.debug_bounds("split-drag-preview-line").is_none());
            assert!(window.debug_bounds("confirm-dialog-ok").is_none());
            for receiver in &receivers {
                assert!(!receiver.try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
            }
        }
    }

    #[gpui::test]
    fn tab_scroll_capture_ends_on_blur_escape_and_outside_release(cx: &mut TestAppContext) {
        let (workspace, _, _, mut window) = open_painted_workspace(&[1; 12], cx);
        window.simulate_resize(size(px(900.0), px(360.0)));
        draw(&mut window);
        for action in ["blur", "escape", "outside"] {
            let row = window.debug_bounds("sidebar-tab-0").unwrap().center();
            window.simulate_mouse_move(row, None, Modifiers::default());
            draw(&mut window);
            let thumb = window.debug_bounds("sidebar-tabs-scroll-thumb").unwrap().center();
            window.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
            draw(&mut window);
            assert!(workspace.read_with(&window, |w, _| w.tabs_scroll_grab.is_some()));
            match action {
                "blur" => window.deactivate_window(),
                "escape" => window.simulate_keystrokes("escape"),
                _ => window.simulate_mouse_up(
                    point(px(-10.0), px(-10.0)),
                    MouseButton::Left,
                    Modifiers::default(),
                ),
            }
            draw(&mut window);
            assert!(!workspace.read_with(&window, |w, _| w.pointer_drag_active()), "{action}");
            if action == "blur" {
                window.update(|window, _| window.activate_window());
            }
            if action != "outside" {
                window.simulate_mouse_up(thumb, MouseButton::Left, Modifiers::default());
            }
            draw(&mut window);
        }
    }

    #[gpui::test]
    fn spinner_frames_reuse_single_terminal_snapshot(cx: &mut TestAppContext) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        assert_spinner_reuses_terminal_paint(&workspace, &terminals, &mut window);
    }

    pub(super) struct VisibilityUpdates(pub(super) Cell<usize>);
    impl gpui::Global for VisibilityUpdates {}

    #[gpui::test]
    fn spinner_frames_skip_unchanged_pane_visibility(cx: &mut TestAppContext) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 4], cx);
        window.update(|_, cx| cx.set_global(VisibilityUpdates(Cell::new(0))));
        for _ in 0..4 {
            assert_spinner_running(&workspace, &mut window);
        }
        window.update(|_, cx| assert_eq!(cx.global::<VisibilityUpdates>().0.get(), 0));

        workspace.update(&mut window, |workspace, cx| {
            workspace.active = 1;
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        window.update(|_, cx| {
            assert_eq!(cx.global::<VisibilityUpdates>().0.get(), 2);
            for (index, terminal) in terminals.iter().enumerate() {
                assert_eq!(terminal.read(cx).output_visible(), index == 1);
            }
        });
    }

    #[gpui::test]
    fn sidebar_spinner_follows_real_collapse_and_window_focus(cx: &mut TestAppContext) {
        let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        assert_spinner_running(&workspace, &mut window);
        let row = window.debug_bounds("sidebar-tab-0").unwrap();
        window.simulate_mouse_move(row.center(), None, Modifiers::default());
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        window.simulate_mouse_move(point(px(800.0), px(600.0)), None, Modifiers::default());
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);

        click_tabs_header(&mut window);
        assert!(window.debug_bounds("sidebar-tab-0").is_some());
        assert_spinner_running(&workspace, &mut window);

        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        assert!(workspace.read_with(&window, |workspace, _| workspace.sidebar_collapsed));
        assert_spinner_stopped(&workspace, &mut window);
        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        settle_sidebar_group_anchor(&mut window);
        assert_spinner_running(&workspace, &mut window);

        window.update(|window, _| assert!(window.is_window_active()));
        window.deactivate_window();
        draw(&mut window);
        assert!(!workspace.read_with(&window, |workspace, _| workspace.spinner_window_active));
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn software_spinner_limits_five_tab_redraws_without_delaying_pty_output(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 5], cx);
        // Stop the initial clock before injecting the software adapter policy.
        for terminal in &terminals {
            terminal.update(&mut window, |view, cx| {
                view.running_program = None;
                cx.notify();
            });
        }
        draw(&mut window);
        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        workspace.update(&mut window, |workspace, _| {
            workspace.spinner_clock = agents::SpinnerClock::for_renderer(true);
        });
        for (index, terminal) in terminals.iter().enumerate() {
            terminal.update(&mut window, |view, cx| {
                view.running_program = (index == 0).then(|| "yarn".into());
                cx.notify();
            });
        }
        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        settle_sidebar_group_anchor(&mut window);
        let phase = |cx: &VisualTestContext| workspace.read_with(cx, |w, _| w.spinner_phase);
        let before = phase(&window);
        for _ in 0..2 {
            assert_eq!(spinner_tick(&mut window), 0);
        }
        terminals[0].update(&mut window, |view, cx| {
            feed(view, b"\r\x1b[2Klistening");
            view.remote_files_test_event(Event::Wakeup, cx);
        });
        draw(&mut window);
        assert!(painted(&terminals[0], &mut window).text.contains("listening"));
        assert_eq!(before, phase(&window));
        for _ in 0..2 {
            assert_eq!(spinner_tick(&mut window), 0);
        }
        assert_eq!(spinner_tick(&mut window), 1);
        assert_ne!(before, phase(&window));

        // Hiding stops the timer, but must not change this window's renderer policy.
        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        window.executor().advance_clock(Duration::from_millis(100));
        window.run_until_parked();
        assert_spinner_stopped(&workspace, &mut window);
        window.dispatch_action(ToggleSidebar);
        draw(&mut window);
        settle_sidebar_group_anchor(&mut window);
        let callbacks: usize = (0..60).map(|_| spinner_tick(&mut window)).sum();
        assert_eq!(callbacks, 12);
    }

    #[gpui::test]
    fn quiet_running_tabs_keep_rotating_without_workspace_redraws(cx: &mut TestAppContext) {
        use crate::runtime_api::RuntimeTaskState;

        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 5], cx);
        let set_busy = |index: usize, busy: bool, cx: &mut VisualTestContext| {
            terminals[index].update(cx, |view, cx| {
                view.running_program = busy.then(|| "yarn".into());
                cx.notify();
            });
        };
        for index in 1..5 {
            set_busy(index, false, &mut window);
        }
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        let before = workspace.read_with(&window, |ws, _| ws.spinner_phase);
        window.executor().advance_clock(Duration::from_millis(3250));
        window.run_until_parked();
        assert_eq!(window.update(|window, cx| window.simulate_next_frame(cx)), 1);
        workspace.read_with(&window, |ws, cx| {
            assert_eq!(ws.tab_presentation(0, cx, false).activity, SidebarActivity::Running);
            let turns = (ws.spinner_phase - before).rem_euclid(1.0);
            assert!((turns - 0.25).abs() < 0.001, "expected a quarter turn, got {turns}");
        });
        assert_spinner_reuses_terminal_paint(&workspace, &terminals[..1], &mut window);
        terminals[0].update(&mut window, |view, cx| {
            feed(view, b"\r\x1b[2Klistening");
            view.remote_files_test_event(Event::Wakeup, cx);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        });
        draw(&mut window);
        assert!(painted(&terminals[0], &mut window).text.contains("listening"));
        assert_spinner_running(&workspace, &mut window);
        // One shared clock survives the second badge disappearing, not the last.
        set_busy(1, true, &mut window);
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        set_busy(1, false, &mut window);
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        set_busy(0, false, &mut window);
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        set_busy(0, true, &mut window);
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn busy_tab_tooltips_resolve_only_on_demand_and_follow_the_original_pane(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1, 1], cx);
        workspace.update(&mut window, |workspace, _| {
            workspace.tab_meta[0].custom_name = Some("Preview".into());
            workspace.tab_meta[1].custom_name = Some("Other".into());
        });
        for terminal in &terminals {
            terminal.update(&mut window, |view, cx| {
                view.cwd = "/work/initial".into();
                view.running_program = Some("yarn".into());
                cx.notify();
            });
        }
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        let hints = workspace.read_with(&window, |workspace, cx| {
            [workspace.tab_presentation(0, cx, false), workspace.top_tab_presentation(0, cx, false)]
                .map(|row| row.tooltip.unwrap())
        });
        terminals[0].update(&mut window, |view, _| view.cwd = "/work/shop".into());
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.move_tab(0, 1, window, cx));
            for hint in hints {
                assert_eq!(&*hint.text(cx), "Preview\n/work/shop\nyarn");
            }
        });
    }

    #[gpui::test]
    fn busy_tabs_share_one_deadline_and_stop_before_a_hidden_frame(cx: &mut TestAppContext) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 4], cx);
        for terminal in terminals {
            terminal.update(&mut window, |view, cx| {
                view.running_program = Some("yarn".into());
                cx.notify();
            });
        }
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        let advance = |window: &mut VisualTestContext, ms| {
            window.executor().advance_clock(Duration::from_millis(ms));
            window.run_until_parked();
            window.update(|window, cx| window.simulate_next_frame(cx))
        };
        let phase = workspace.read_with(&window, |w, _| w.spinner_phase);
        // Several unrelated paints in the first 12ms must not request vsync.
        for _ in 0..3 {
            workspace.update(&mut window, |_, cx| cx.notify());
            draw(&mut window);
            assert_eq!(advance(&mut window, 4), 0);
        }
        assert_eq!(workspace.read_with(&window, |w, _| w.spinner_phase), phase);
        assert_eq!(advance(&mut window, 5), 1);
        draw(&mut window);
        let phase = workspace.read_with(&window, |w, _| w.spinner_phase);
        workspace.update(&mut window, |workspace, _| workspace.window_hidden = true);
        assert_eq!(advance(&mut window, 500), 0);
        assert_eq!(workspace.read_with(&window, |w, _| w.spinner_phase), phase);
        workspace.update(&mut window, |workspace, cx| {
            workspace.window_hidden = false;
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn fullscreen_tui_paints_no_spinner_until_it_leaves_the_alternate_screen(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        assert_spinner_running(&workspace, &mut window);
        // A full-screen TUI waits for the user (#805): no badge and no frame demand.
        terminals[0].update(&mut window, |view, cx| {
            feed(view, b"\x1b[?1049h");
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        terminals[0].update(&mut window, |view, cx| {
            feed(view, b"\x1b[?1049l");
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn interactive_ssh_paints_no_spinner_or_repeated_frame_demand(cx: &mut TestAppContext) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
        assert_spinner_running(&workspace, &mut window);
        // 主屏上的交互式 SSH 登录在等人操作远端 shell（#857）：不画 badge，也不续帧。
        terminals[0].update(&mut window, |view, cx| {
            view.runtime_run("ssh user@example.test".into(), cx).unwrap();
            view.running_program = Some("ssh".into());
            assert_eq!(view.runtime_task_state(), crate::runtime_api::RuntimeTaskState::Running);
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        terminals[0].update(&mut window, |view, cx| {
            view.running_program = Some("make".into());
            cx.notify();
        });
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn top_tab_spinners_share_frames_and_stop_when_running_tab_scrolls_out(
        cx: &mut TestAppContext,
    ) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 10], cx);
        for terminal in &terminals {
            terminal.update(&mut window, |view, cx| {
                view.running_program = None;
                cx.notify();
            });
        }
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        workspace.update(&mut window, |workspace, cx| {
            workspace.tabs_position = pebrel_settings::TabsPositionName::Top;
            cx.notify();
        });
        draw(&mut window);
        draw(&mut window);
        // GPUI's top-menu Popover requests one frame after first capturing its
        // trigger bounds. Isolate that mount callback with every tab idle.
        assert_eq!(spinner_tick(&mut window), 1, "popover captures its initial bounds once");
        assert_eq!(spinner_tick(&mut window), 0, "settled idle top tabs request no frames");
        for terminal in &terminals {
            terminal.update(&mut window, |view, cx| {
                view.running_program = Some("cache-fixture-command".into());
                cx.notify();
            });
        }
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        for terminal in terminals.iter().skip(1) {
            terminal.update(&mut window, |view, cx| {
                view.running_program = None;
                cx.notify();
            });
        }
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);
        let first = window.debug_bounds("top-tab-0").unwrap();
        window.simulate_mouse_move(first.center(), None, Modifiers::default());
        draw(&mut window);
        assert_spinner_stopped(&workspace, &mut window);
        window.simulate_mouse_move(point(px(1200.0), px(850.0)), None, Modifiers::default());
        draw(&mut window);
        assert_spinner_running(&workspace, &mut window);

        // Wheel over a real tab, including vertical mouse-wheel input. Each
        // event is applied once by GPUI, without another workspace delta.
        for delta in [point(px(-40.0), px(0.0)), point(px(0.0), px(-40.0))] {
            scroll_top_tabs(first.center(), delta, &mut window);
            assert_eq!(
                workspace.read_with(&window, |workspace, _| workspace.top_tabs_scroll.offset().x),
                px(-40.0),
                "one wheel event must apply exactly one horizontal or vertical delta"
            );
            scroll_top_tabs(first.center(), -delta, &mut window);
            assert_eq!(
                workspace.read_with(&window, |workspace, _| workspace.top_tabs_scroll.offset().x),
                px(0.0)
            );
        }
        assert_spinner_running(&workspace, &mut window);
        scroll_top_tabs(first.center(), point(px(-3000.0), px(0.0)), &mut window);
        assert!(workspace.read_with(&window, |workspace, _| {
            workspace.top_tabs_scroll.offset().x < -first.size.width
        }));
        assert_spinner_stopped(&workspace, &mut window);
        let last = window.debug_bounds("top-tab-9").unwrap();
        scroll_top_tabs(last.center(), point(px(3000.0), px(0.0)), &mut window);
        assert_eq!(
            workspace.read_with(&window, |workspace, _| workspace.top_tabs_scroll.offset().x),
            px(0.0)
        );
        assert_spinner_running(&workspace, &mut window);

        // Keyboard activation must still reveal the actual indexed child in
        // ScrollHandle, including the last tab followed by the first tab.
        window.simulate_keystrokes("ctrl-shift-tab");
        draw(&mut window);
        workspace.read_with(&window, |workspace, _| {
            assert_eq!(workspace.active, 9);
            assert!(workspace.top_tabs_scroll.offset().x < px(0.0));
        });
        let last = window.debug_bounds("top-tab-9").unwrap();
        let viewport =
            workspace.read_with(&window, |workspace, _| workspace.top_tabs_scroll.bounds());
        assert_eq!(last.intersect(&viewport), last, "activated last tab must be fully visible");
        assert_spinner_stopped(&workspace, &mut window);
        window.simulate_keystrokes("ctrl-tab");
        draw(&mut window);
        workspace.read_with(&window, |workspace, _| {
            assert_eq!(workspace.active, 0);
            assert_eq!(workspace.top_tabs_scroll.offset().x, px(0.0));
        });
        let first = window.debug_bounds("top-tab-0").unwrap();
        assert_eq!(first.intersect(&viewport), first, "activated first tab must be fully visible");
        assert_spinner_running(&workspace, &mut window);
    }

    #[gpui::test]
    fn spinner_frames_reuse_split_and_zoomed_terminal_snapshots(cx: &mut TestAppContext) {
        let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[2], cx);
        assert_spinner_reuses_terminal_paint(&workspace, &terminals, &mut window);
        let split_grid = painted(&terminals[0], &mut window).grid;
        workspace.update(&mut window, |workspace, cx| {
            let WorkspaceTab::Terminal { zoomed, .. } = &mut workspace.tabs[0] else {
                unreachable!();
            };
            *zoomed = true;
            cx.notify();
        });
        draw(&mut window);
        assert!(painted(&terminals[0], &mut window).grid.1 > split_grid.1);
        assert_spinner_reuses_terminal_paint(&workspace, &terminals, &mut window);
    }

    #[gpui::test]
    fn cached_terminal_updates_output_resize_cursor_input_and_selection(cx: &mut TestAppContext) {
        let (_, terminals, receivers, mut window) = open_painted_workspace(&[1], cx);
        let terminal = &terminals[0];
        let initial = painted(terminal, &mut window);
        terminal.update(&mut window, |view, cx| {
            feed(view, b"\r\x1b[2Kcache-updated");
            view.remote_files_test_event(Event::Wakeup, cx);
        });
        draw(&mut window);
        let output = painted(terminal, &mut window);
        assert!(output.count > initial.count);
        assert!(output.text.contains("cache-updated"));
        assert_eq!(output.cursor, Some((0, 13)));

        window.simulate_resize(size(px(1600.0), px(1000.0)));
        draw(&mut window);
        let resized = painted(terminal, &mut window);
        assert!(resized.count > output.count);
        assert!(resized.grid.0 > output.grid.0 && resized.grid.1 > output.grid.1);
        assert!(resized.text.contains("cache-updated"));

        terminal.update(&mut window, |view, cx| {
            feed(view, b"\x1b[1;3H\x1b[1 q");
            view.remote_files_test_event(Event::CursorBlinkingChange, cx);
        });
        draw(&mut window);
        let moved = painted(terminal, &mut window);
        assert!(moved.count > resized.count);
        assert_eq!(moved.cursor, Some((0, 2)));
        assert!(moved.cursor_visible);
        window.executor().advance_clock(Duration::from_millis(750));
        window.run_until_parked();
        draw(&mut window);
        let blinked = painted(terminal, &mut window);
        assert!(blinked.count > moved.count);
        assert!(!blinked.cursor_visible);

        // Dispatch through the cached subtree's real focus/key listeners.
        window.simulate_keystrokes("ctrl-a");
        draw(&mut window);
        let input: Vec<_> = receivers[0]
            .try_iter()
            .filter_map(|message| match message {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(input, b"\x01");
        let typed = painted(terminal, &mut window);
        assert!(typed.count > blinked.count);
        assert!(typed.cursor_visible, "input must restart the cursor blink phase");

        let start =
            typed.origin + point(typed.cell_size.width * 0.25, typed.cell_size.height * 0.5);
        let end = typed.origin + point(typed.cell_size.width * 4.75, typed.cell_size.height * 0.5);
        window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        draw(&mut window);
        window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        draw(&mut window);
        let selected = painted(terminal, &mut window);
        assert!(selected.count > typed.count);
        assert_eq!(selected.selection, [(0, 0, 5)]);
        assert_eq!(
            terminal.read_with(&window, |view, _| {
                view.session.as_ref().unwrap().term.lock().selection_to_string()
            }),
            Some("cache".into())
        );
    }

    #[gpui::test]
    fn rendered_tabs_splits_zoom_and_settings_restore_only_presented_panes(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            cx.set_reduce_motion(true);
        });
        let mut workspace = None;
        let mut terminals = Vec::new();
        let (_, window) = cx.add_window_view(|window, cx| {
            let entity = cx.new(|cx| {
                let mut workspace = NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                );
                for count in [2, 1] {
                    let panes: Vec<_> = (0..count)
                        .map(|_| {
                            workspace.new_pane(
                                (80, 24),
                                TerminalLaunch::Local {
                                    cwd: None,
                                    shell: Some(pebrel_terminal::tty::Shell::new(
                                        "pebrel-test-missing-shell-executable".into(),
                                        vec![],
                                    )),
                                    shell_name: None,
                                },
                                None,
                                window,
                                cx,
                            )
                        })
                        .collect();
                    terminals.extend(panes.iter().map(|pane| pane.view.clone()));
                    let focused = panes[0].id;
                    let mut tree = SplitTree::Leaf(focused);
                    if panes.len() == 2 {
                        tree.split_leaf(focused, panes[1].id, SplitDirection::LeftRight, 0.5);
                    }
                    workspace.tabs.push(WorkspaceTab::Terminal {
                        panes,
                        tree,
                        focused,
                        zoomed: false,
                        broadcast: false,
                    });
                }
                workspace
            });
            workspace = Some(entity.clone());
            Root::new(entity, window, cx)
        });
        let mut window = window.clone();
        let workspace = workspace.unwrap();
        draw(&mut window);
        let counts: Vec<_> = (0..3).map(|_| Rc::new(Cell::new(0))).collect();
        let _subscriptions: Vec<_> = window.update(|_, cx| {
            terminals
                .iter()
                .zip(&counts)
                .map(|(terminal, count)| {
                    let count = count.clone();
                    cx.observe(terminal, move |_, _| count.set(count.get() + 1))
                })
                .collect()
        });
        let mut check = |active, zoomed, settings_open, hidden, expected: [usize; 3]| {
            for count in &counts {
                count.set(0);
            }
            workspace.update(&mut window, |workspace, cx| {
                workspace.active = active;
                workspace.settings_open = settings_open;
                if let WorkspaceTab::Terminal { zoomed: value, .. } = &mut workspace.tabs[0] {
                    *value = zoomed;
                }
                workspace.set_window_hidden(hidden, cx);
                if hidden {
                    // Deliver before notifying the workspace or drawing a frame.
                    for terminal in &terminals {
                        terminal.update(cx, |view, cx| {
                            view.remote_files_test_event(Event::MouseCursorDirty, cx);
                        });
                    }
                }
                cx.notify();
            });
            draw(&mut window);
            assert_eq!(counts.iter().map(|count| count.get()).collect::<Vec<_>>(), expected);
        };
        check(1, false, false, false, [0, 0, 1]);
        check(0, false, false, false, [1, 1, 0]);
        check(0, true, false, false, [0, 0, 0]);
        check(0, false, false, false, [0, 1, 0]);
        check(0, false, true, false, [0, 0, 0]);
        check(0, false, false, false, [1, 1, 0]);
        check(0, false, false, true, [0, 0, 0]);
        check(0, false, false, false, [1, 1, 0]);
        check(0, false, false, true, [0, 0, 0]);
        check(1, false, false, false, [0, 0, 1]);
    }
}
