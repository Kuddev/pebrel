//! Select each hosted PTY once across all windows in this UI process.

use std::collections::{BTreeMap, BTreeSet};

use super::hibernation::sleeping_shell;
use super::windowing::WorkspaceStartup;
use crate::session::{self, LaunchSession, LayoutSession, Session, TabSession};
use gpui::App;

struct LivePanes {
    reserved: BTreeSet<u64>,
    next: u64,
}

impl gpui::Global for LivePanes {}

pub(super) fn initialize(cx: &mut App) {
    if let Some(live) = LivePanes::new(crate::session_host::recoverable_ids()) {
        cx.set_global(live);
    }
}

// Keep reservations even after spawn consumes the corresponding host entry.
// New and woken panes share a cursor across windows during live recovery.
pub(super) fn allocate(window_next: &mut u64, cx: &mut App) -> u64 {
    if cx.has_global::<LivePanes>() {
        return cx.global_mut::<LivePanes>().allocate();
    }
    let id = *window_next;
    *window_next = id.saturating_add(1);
    id
}

impl LivePanes {
    fn new(ids: Vec<u64>) -> Option<Self> {
        let reserved: BTreeSet<_> = ids.into_iter().collect();
        let next = reserved.last()?.wrapping_add(1);
        Some(Self { next, reserved })
    }

    fn allocate(&mut self) -> u64 {
        while self.next == 0 || self.reserved.contains(&self.next) {
            self.next = self.next.wrapping_add(1);
        }
        let id = self.next;
        self.next = id.wrapping_add(1);
        id
    }

    fn reconcile(&self, windows: &mut [Session], identity: impl Fn(u64) -> Option<String>) {
        let mut remaining: BTreeMap<_, _> = self
            .reserved
            .iter()
            .filter_map(|&id| {
                identity(id).filter(|token| !token.is_empty()).map(|token| (id, token))
            })
            .collect();
        let mut focus_orphan = false;
        for window in windows.iter_mut() {
            let mut sleeping = std::mem::take(&mut window.sleeping_tabs);
            let mut index = 0;
            let mut kept = 0;
            focus_orphan = false;
            window.tabs.retain_mut(|tab| {
                // A sleeper owns no PTY. Never route a malformed sleep record
                // through a startup launch or let it claim a host entry.
                let keep = match sleeping.remove(&index) {
                    Some(title) if sleeping_shell(tab).is_some() => {
                        window.sleeping_tabs.insert(kept, title);
                        true
                    },
                    Some(_) => false,
                    None => select_tab(tab, &mut remaining),
                };
                index += 1;
                if keep {
                    kept += 1;
                } else if kept == window.active_tab {
                    focus_orphan = true;
                } else if kept < window.active_tab {
                    window.active_tab -= 1;
                }
                keep
            });
            window.active_tab = window.active_tab.min(kept.saturating_sub(1));
        }
        if let Some(window) = windows.last_mut() {
            if focus_orphan && !remaining.is_empty() {
                window.active_tab = window.tabs.len();
            }
            window.tabs.extend(remaining.into_iter().map(|(id, token)| live_tab(id, token)));
        }
    }
}

// A crash before the first autosave can leave the entire local layout from a
// previous host. Keep remote transports and proven local leaves only. Never
// lend an old title, launch, or agent to an uncheckpointed PTY.
fn select_tab(tab: &mut TabSession, remaining: &mut BTreeMap<u64, String>) -> bool {
    let Some(layout) = tab.layout.take() else {
        return tab.launch.as_ref().is_some_and(|launch| !is_local(launch));
    };
    let mut first = true;
    let mut kept = 0;
    let mut pruned = false;
    tab.layout = retain_leaves(layout, &mut |leaf| {
        let LayoutSession::Pane { pane_id, pty_identity, launch, .. } = leaf else {
            unreachable!()
        };
        let original_first = std::mem::take(&mut first);
        let fallback = if original_first { tab.launch.as_ref() } else { None };
        if launch.as_ref().or(fallback).is_none_or(is_local) {
            if let (Some(id), Some(token)) = (*pane_id, pty_identity.as_ref())
                && remaining.get(&id) == Some(token)
            {
                remaining.remove(&id);
            } else {
                pruned = true;
                if kept < tab.active_pane {
                    tab.active_pane -= 1;
                }
                return false;
            }
        } else {
            *pane_id = None;
            *pty_identity = None;
        }
        if kept == 0 && !original_first {
            tab.launch = launch.clone();
        }
        kept += 1;
        true
    });
    let Some(layout) = &tab.layout else { return false };
    tab.active_pane = tab.active_pane.min(kept - 1);
    if pruned && let LayoutSession::Pane { cwd, .. } = layout.leaves()[tab.active_pane] {
        tab.cwd.clone_from(cwd);
    }
    true
}

fn retain_leaves(
    layout: LayoutSession,
    keep: &mut impl FnMut(&mut LayoutSession) -> bool,
) -> Option<LayoutSession> {
    let LayoutSession::Split { axis, ratio_permille, first, second } = layout else {
        let mut leaf = layout;
        return keep(&mut leaf).then_some(leaf);
    };
    match (retain_leaves(*first, keep), retain_leaves(*second, keep)) {
        (Some(first), Some(second)) => Some(LayoutSession::Split {
            axis,
            ratio_permille,
            first: Box::new(first),
            second: Box::new(second),
        }),
        (first, second) => first.or(second),
    }
}

pub(super) fn is_local(launch: &LaunchSession) -> bool {
    !matches!(launch, LaunchSession::Ssh { .. } | LaunchSession::Serial { .. })
}

pub(super) fn recovering(cx: &App) -> bool {
    available(cx).is_some()
}

fn live_tab(id: u64, identity: String) -> TabSession {
    let mut tab = TabSession::single(String::new(), None, None);
    tab.layout = Some(LayoutSession::Pane {
        pane_id: Some(id),
        pty_identity: Some(identity),
        launch: Some(LaunchSession::Default),
        cwd: String::new(),
        agent: None,
        custom_name: None,
    });
    tab
}

fn available(cx: &App) -> Option<&LivePanes> {
    cx.try_global::<LivePanes>().filter(|_| !crate::platform::startup::instance::is_private())
}

pub(super) fn reconcile(windows: &mut [Session], cx: &App) {
    if let Some(live) = available(cx) {
        live.reconcile(windows, crate::session_host::identity);
    }
}

pub(super) fn startups(
    startup: WorkspaceStartup,
    restore: bool,
    cx: &App,
) -> Vec<WorkspaceStartup> {
    let Some(live) =
        available(cx).filter(|_| matches!(startup, WorkspaceStartup::RestoreOrDefault))
    else {
        return vec![startup];
    };
    let mut windows = match restore.then(session::load).flatten() {
        Some(mut saved) if session::should_restore(&saved) => {
            session::mark_boot_attempt(&mut saved);
            saved.clone().into_update_windows().unwrap_or_else(|_| vec![saved])
        },
        // Keep the existing quarantine and warning path for a broken snapshot.
        Some(saved) if !saved.tabs.is_empty() => return vec![startup],
        _ => vec![Session::new(0, Vec::new())],
    };
    live.reconcile(&mut windows, crate::session_host::identity);
    windows.retain(|window| !window.tabs.is_empty());
    if windows.is_empty() {
        windows.push(Session::new(0, Vec::new()));
    }
    windows.into_iter().map(WorkspaceStartup::RestoreLive).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(window: &Session) -> Vec<Option<u64>> {
        window
            .tabs
            .iter()
            .flat_map(|tab| tab.layout.iter().flat_map(LayoutSession::leaves))
            .map(|leaf| match leaf {
                LayoutSession::Pane { pane_id, .. } => *pane_id,
                _ => unreachable!(),
            })
            .collect()
    }

    fn identity(id: u64) -> Option<String> {
        Some(format!("host-pty-{id}"))
    }

    fn hosted(id: u64) -> TabSession {
        live_tab(id, identity(id).unwrap())
    }

    fn shell_tab() -> TabSession {
        let mut tab = TabSession::single(
            "/project".into(),
            Some("Project".into()),
            Some(crate::display::color::Rgb::new(12, 34, 56)),
        );
        tab.launch = Some(LaunchSession::Shell {
            name: "Shell".into(),
            program: "pebrel-test-missing-shell".into(),
            args: vec!["-l".into()],
        });
        tab.layout = Some(LayoutSession::Pane {
            pane_id: None,
            pty_identity: None,
            cwd: tab.cwd.clone(),
            launch: tab.launch.clone(),
            custom_name: Some("Editor".into()),
            agent: None,
        });
        tab
    }

    fn command_tab(id: u64, token: Option<String>) -> TabSession {
        let mut tab = TabSession::single("/old".into(), Some("old tab".into()), None);
        tab.launch = Some(LaunchSession::Command {
            name: "tool".into(),
            program: "tool".into(),
            args: vec!["run".into()],
        });
        tab.layout = Some(LayoutSession::Pane {
            pane_id: Some(id),
            pty_identity: token,
            launch: None,
            cwd: tab.cwd.clone(),
            custom_name: Some("old pane".into()),
            agent: Some(session::AgentSession {
                source: "codex".into(),
                session_id: Some("abc".into()),
                session_file: None,
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
            }),
        });
        tab
    }

    fn split(first: TabSession, second: TabSession) -> TabSession {
        let mut tab = first;
        tab.layout = Some(LayoutSession::Split {
            axis: session::SplitAxis::TopBottom,
            ratio_permille: 400,
            first: Box::new(tab.layout.take().unwrap()),
            second: Box::new(second.layout.unwrap()),
        });
        tab.active_pane = 1;
        tab
    }

    #[test]
    fn all_windows_claim_before_uncheckpointed_tabs_are_added() {
        let split = split(command_tab(7, identity(7)), hosted(88));
        let mut windows =
            [Session::new(0, vec![split.clone()]), Session::new(1, vec![hosted(9), hosted(3)])];
        LivePanes::new(vec![2, 3, 7, 9, 12, 88]).unwrap().reconcile(&mut windows, identity);
        assert_eq!(ids(&windows[0]), [Some(7), Some(88)]);
        assert_eq!(ids(&windows[1]), [Some(9), Some(3), Some(2), Some(12)]);
        assert_eq!(windows[0].tabs[0], split);
        assert_eq!(windows[0].tabs[0].active_pane, 1);
        assert_eq!(windows[1].active_tab, 1);
    }

    #[test]
    fn sleeping_tabs_follow_window_order_and_selection_after_pruning() {
        let mut active = Session::new(2, vec![hosted(7), shell_tab(), shell_tab()]);
        active.sleeping_tabs.insert(2, "project".into());
        let mut other = Session::new(1, vec![shell_tab(), hosted(9)]);
        other.sleeping_tabs.insert(0, "other".into());
        let combined = session::combine_sessions([(true, active), (false, other.clone())]).unwrap();
        let json = serde_json::to_string(&combined).unwrap();
        let saved: Session = serde_json::from_str(&json).unwrap();
        let mut windows = saved.into_update_windows().unwrap();
        LivePanes::new(vec![7, 9, 11]).unwrap().reconcile(&mut windows, identity);
        assert_eq!(windows[0], other);
        let mut expected = Session::new(1, vec![hosted(7), shell_tab(), hosted(11)]);
        expected.sleeping_tabs.insert(1, "project".into());
        assert_eq!(windows[1], expected);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn cold_start_opens_the_shell_but_live_recovery_keeps_the_active_tab_asleep(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::{NebulaWorkspace, WorkspaceTab, windowing};
        use gpui::AppContext as _;

        let mut saved = Session::new(0, vec![shell_tab()]);
        saved.sleeping_tabs.insert(0, "project".into());
        let live = LivePanes::new(vec![7]).unwrap();
        let mut windows = [saved.clone(), Session::new(0, vec![hosted(7)])];
        live.reconcile(&mut windows, identity);
        let [first, _] = windows;
        cx.update(|cx| {
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            cx.set_reduce_motion(true);
        });
        let mut workspace = None;
        let (_, window) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    WorkspaceStartup::RestoreUpdate(saved.clone()),
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            workspace = Some(view.clone());
            gpui_component::Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                assert!(matches!(
                    workspace.remove_tab_at(0),
                    Some((WorkspaceTab::Terminal { .. }, _))
                ));
                cx.set_global(live);
                assert!(workspace.restore_prepared_session(&first, true, window, cx));
                cx.notify();
            });
        });
        window.run_until_parked();
        window.update(|window, cx| {
            let workspace = workspace.read(cx);
            if crate::platform::startup::instance::is_private() {
                assert!(matches!(workspace.tabs[0], WorkspaceTab::Terminal { .. }));
                return;
            }
            let WorkspaceTab::Sleeping(tab) = &workspace.tabs[workspace.active] else {
                panic!("startup woke the active tab");
            };
            assert!(tab.focus.is_focused(window));
            assert_eq!(cx.global::<LivePanes>().next, 8);
            assert_eq!(workspace.snapshot_session(cx), saved);
            assert!(workspace.export_snapshot(cx).sleeping_tabs.is_empty());
        });
    }

    #[test]
    fn a_sleep_marker_cannot_recover_a_stale_pty_command_agent_or_split() {
        let mut stale = shell_tab();
        let Some(LayoutSession::Pane { pane_id, pty_identity, .. }) = &mut stale.layout else {
            unreachable!()
        };
        *pane_id = Some(7);
        *pty_identity = identity(8);
        let mut command = shell_tab();
        command.launch = command_tab(1, None).launch;
        let Some(LayoutSession::Pane { launch, .. }) = &mut command.layout else { unreachable!() };
        *launch = command.launch.clone();
        let mut agent = shell_tab();
        let Some(LayoutSession::Pane { agent: saved, .. }) = &mut agent.layout else {
            unreachable!()
        };
        let Some(LayoutSession::Pane { agent: target, .. }) = command_tab(1, None).layout else {
            unreachable!()
        };
        *saved = target;
        let mut window =
            Session::new(0, vec![stale, command, agent, split(shell_tab(), shell_tab())]);
        for index in 0..window.tabs.len() {
            window.sleeping_tabs.insert(index, "invalid".into());
        }
        LivePanes::new(vec![7]).unwrap().reconcile(std::slice::from_mut(&mut window), identity);
        assert_eq!(window, Session::new(0, vec![hosted(7)]));
    }

    #[test]
    fn crash_before_checkpoint_cannot_reuse_an_old_command_or_agent() {
        let mut flat = command_tab(8, None);
        flat.layout = None;
        let mut windows = [Session::new(
            0,
            vec![
                command_tab(1, Some("previous-host".into())),
                command_tab(2, None),
                command_tab(3, identity(1)),
                flat,
                TabSession::single("/legacy".into(), None, None),
            ],
        )];
        LivePanes::new(vec![1, 2]).unwrap().reconcile(&mut windows, identity);
        assert_eq!(windows[0], Session::new(0, vec![hosted(1), hosted(2)]));
    }

    #[test]
    fn stale_and_remote_references_cannot_steal_the_valid_match_or_replay_a_duplicate() {
        let mut remote = hosted(5);
        let Some(LayoutSession::Pane { launch, .. }) = &mut remote.layout else { unreachable!() };
        *launch = Some(LaunchSession::Ssh { host: "example".into() });
        let saved = command_tab(5, identity(5));
        let mut windows = [
            Session::new(1, vec![command_tab(5, identity(6)), remote]),
            Session::new(0, vec![saved.clone(), saved.clone()]),
        ];
        LivePanes::new(vec![5]).unwrap().reconcile(&mut windows, identity);
        assert_eq!(ids(&windows[0]), [None]);
        assert_eq!(windows[0].active_tab, 0);
        assert!(matches!(
            windows[0].tabs[0].layout,
            Some(LayoutSession::Pane {
                pty_identity: None,
                launch: Some(LaunchSession::Ssh { .. }),
                ..
            })
        ));
        assert_eq!(windows[1].tabs, [saved]);
    }

    #[test]
    fn stale_local_tabs_leave_remote_launches_intact_and_focus_an_orphan() {
        let mut ssh = TabSession::single("/remote".into(), Some("server".into()), None);
        ssh.launch = Some(LaunchSession::Ssh { host: "example".into() });
        let mut serial = hosted(4);
        serial.launch = Some(LaunchSession::Serial { destination: "serial:COM3".into() });
        let Some(LayoutSession::Pane { launch, .. }) = &mut serial.layout else { unreachable!() };
        *launch = None;
        let mut windows = [Session::new(1, vec![ssh.clone(), command_tab(4, None), serial])];
        LivePanes::new(vec![4]).unwrap().reconcile(&mut windows, identity);
        let window = &windows[0];
        assert_eq!(window.tabs[0], ssh);
        assert!(matches!(window.tabs[1].launch, Some(LaunchSession::Serial { .. })));
        assert_eq!(ids(window), [None, Some(4)]);
        assert_eq!(window.tabs[2], hosted(4));
        assert_eq!(window.active_tab, 2);
    }

    #[test]
    fn pruning_a_stale_first_leaf_updates_the_tab_launch_and_split_focus() {
        let mut ssh = hosted(2);
        let Some(LayoutSession::Pane { launch, cwd, .. }) = &mut ssh.layout else { unreachable!() };
        *launch = Some(LaunchSession::Ssh { host: "server".into() });
        *cwd = "/remote".into();
        let mut tab = split(command_tab(1, None), split(ssh, hosted(2)));
        tab.active_pane = 2;
        let mut windows = [Session::new(0, vec![tab])];
        LivePanes::new(vec![2]).unwrap().reconcile(&mut windows, identity);
        let tab = &windows[0].tabs[0];
        assert_eq!(ids(&windows[0]), [None, Some(2)]);
        assert_eq!(tab.active_pane, 1);
        assert_eq!(tab.cwd, "");
        assert!(matches!(tab.launch, Some(LaunchSession::Ssh { .. })));
        assert!(matches!(tab.layout, Some(LayoutSession::Split { ratio_permille: 400, .. })));
    }

    #[test]
    fn missing_host_identity_cannot_match_an_empty_or_legacy_identity() {
        let mut windows =
            [Session::new(0, vec![command_tab(1, None), command_tab(2, Some(String::new()))])];
        LivePanes::new(vec![1, 2, 3]).unwrap().reconcile(&mut windows, |id| match id {
            1 => None,
            2 => Some(String::new()),
            _ => identity(id),
        });
        assert_eq!(windows[0].tabs, [hosted(3)]);
    }

    #[test]
    fn no_snapshot_recovers_every_id_and_reserves_the_full_host_range() {
        assert!(LivePanes::new(vec![]).is_none());
        let high = (1 << 32) + 7;
        let mut live = LivePanes::new(vec![high, 1, high]).unwrap();
        let mut windows = [Session::new(0, vec![])];
        live.reconcile(&mut windows, identity);
        assert_eq!(ids(&windows[0]), [Some(1), Some(high)]);
        assert_eq!([live.allocate(), live.allocate()], [high + 1, high + 2]);
        assert_eq!(LivePanes::new(vec![1, u64::MAX]).unwrap().allocate(), 2);
    }
}
