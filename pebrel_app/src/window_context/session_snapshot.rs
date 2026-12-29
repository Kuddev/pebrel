//! Legacy shell adapter for saving and reopening shared session snapshots.

use super::*;

/// Keep one slot per saved leaf, including failed spawns and panes without an agent.
/// A collapsed split must not renumber either saved focus or conversation ownership.
#[derive(Default)]
pub(super) struct RestoredPanes<'a> {
    slots: Vec<RestoredPane<'a>>,
}

struct RestoredPane<'a> {
    id: Option<PaneId>,
    agent: Option<&'a session::AgentSession>,
    launch: Option<&'a session::LaunchSession>,
}

impl<'a> RestoredPanes<'a> {
    pub(super) fn record(
        &mut self,
        id: Option<PaneId>,
        agent: Option<&'a session::AgentSession>,
        launch: Option<&'a session::LaunchSession>,
    ) {
        self.slots.push(RestoredPane { id, agent, launch });
    }

    fn focused(&self, index: usize, fallback: PaneId) -> PaneId {
        self.slots.get(index).and_then(|slot| slot.id).unwrap_or(fallback)
    }

    pub(super) fn into_agents(
        self,
        saved_tab: &session::LaunchSession,
        restored: &TabLaunch,
        seed: PaneId,
    ) -> impl Iterator<Item = (PaneId, &'a session::AgentSession)> {
        use session::LaunchSession;

        self.slots.into_iter().filter_map(move |slot| {
            let (id, agent) = slot.id.zip(slot.agent)?;
            let default_shell = matches!(slot.launch, None | Some(LaunchSession::Default));
            let compatible = match (id == seed, restored) {
                // spawn_pane_for_profile uses a default shell for these secondary panes.
                (false, TabLaunch::Default | TabLaunch::Shell { .. } | TabLaunch::Ssh(_)) => {
                    default_shell
                },
                // A failed profile or explicit shell leaves the seed in a different environment.
                (true, TabLaunch::Default) => {
                    matches!(saved_tab, LaunchSession::Default) && default_shell
                },
                (true, TabLaunch::Shell { shell, .. }) => matches!(
                    slot.launch.unwrap_or(saved_tab),
                    LaunchSession::Shell { program, args, .. }
                        if shell.program() == program.as_str() && shell.args() == args.as_slice()
                ),
                _ => false,
            };
            compatible.then_some((id, agent))
        })
    }
}

impl WindowContext {
    /// Append one saved tab: spawn its first pane per launch identity, rebuild
    /// its split tree, and re-apply name/color/focus. Returns `false` when the
    /// first pane could not spawn — the tab is skipped so the session's
    /// remaining tabs still restore.
    pub(super) fn append_session_tab(&mut self, tab: &session::TabSession) -> bool {
        let before = self.tabs.len();
        let launch = tab.launch.as_ref().unwrap_or(&session::LaunchSession::Default);
        match launch {
            session::LaunchSession::Serial { .. } => return false,
            session::LaunchSession::Command { .. } => {
                log::warn!("Explicit command restoration requires the GPUI runtime");
                return false;
            },
            session::LaunchSession::Default => {
                self.append_default_tab(tab);
            },
            session::LaunchSession::Shell { name, program, args } => {
                let shell = pebrel_terminal::tty::Shell::new(program.clone(), args.clone());
                self.spawn_tab_shell(name.clone(), shell, TabPlacement::AfterActive);
            },
            session::LaunchSession::Profile { .. } => {
                self.spawn_tab_profile_value(
                    crate::profile_launch::resolve(launch).expect("profile variant"),
                    TabPlacement::AfterActive,
                );
            },
            session::LaunchSession::Ssh { host } => {
                self.spawn_tab_ssh(host.clone(), TabPlacement::AfterActive)
            },
        }
        if self.tabs.len() == before {
            // Cross-platform degradation: a workspace made on another OS may
            // name a program this machine lacks (wsl.exe on Linux, a distro
            // shell on Windows). The tab must survive as a default shell in
            // its saved directory rather than silently vanish; the SSH path
            // reports its own failure and gets no fallback tab.
            let is_command = matches!(
                launch,
                session::LaunchSession::Shell { .. } | session::LaunchSession::Profile { .. }
            );
            if !(is_command && self.append_default_tab(tab)) {
                return false;
            }
        }

        // The new tab is active now. Grow the saved split tree around its
        // first pane, then re-apply the saved presentation.
        let first_pane = self.tabs[self.active_tab].active_pane;
        let mut targets = RestoredPanes::default();
        if let Some(saved) = &tab.layout {
            let mut seed = Some(first_pane);
            let mut spawn = |cwd: &str| {
                seed.take().or_else(|| {
                    let cwd = session::valid_dir(cwd).or_else(|| self.display.startup_directory());
                    self.spawn_pane_for_profile(cwd, self.display.size_info)
                })
            };
            if let Some(built) = Self::rebuild_layout(saved, &mut targets, &mut spawn)
                && matches!(saved, session::LayoutSession::Split { .. })
            {
                let entry = &mut self.tabs[self.active_tab];
                entry.layout = built;
                entry.active_pane = targets.focused(tab.active_pane, first_pane);
                self.resize_active_layout();
            }
        }
        let entry = &mut self.tabs[self.active_tab];
        if tab.custom_name.is_some() {
            // `None` must not clobber the launch-derived label (SSH host,
            // shell name) that spawn_tab_* already set.
            entry.custom_name = tab.custom_name.clone();
        }
        entry.custom_color = tab.color;
        self.resume_agent_sessions(launch, first_pane, targets);
        true
    }

    /// Current tab list + per-tab cwd as a persistable session.
    pub(super) fn session_snapshot(&self) -> session::Session {
        let active_tab = self
            .tabs
            .iter()
            .take(self.active_tab)
            .filter(|tab| tab.doc.is_none() && tab.image.is_none() && !tab.settings)
            .count();
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.doc.is_none() && tab.image.is_none() && !tab.settings)
            .map(|tab| self.tab_session(tab))
            .collect();
        let mut session = session::Session::new(active_tab.min(tabs.len().saturating_sub(1)), tabs);
        let maximized = self.display.window.is_maximized();
        session.window = Some(if maximized {
            // Maximized: the live inner size is the whole monitor — remember
            // the last known NORMAL size instead.
            session::WindowState {
                width: self.windowed_size.width,
                height: self.windowed_size.height,
                maximized,
                ..Default::default()
            }
        } else {
            // Normal state: take the current size straight from the window.
            // The cached bookkeeping once picked up a physical-domain value,
            // and a restored window then ballooned by the DPI factor on
            // every relaunch.
            let logical: LogicalSize<u32> =
                self.display.window.inner_size().to_logical(self.display.window.scale_factor);
            session::WindowState {
                width: logical.width,
                height: logical.height,
                maximized,
                ..Default::default()
            }
        });
        session
    }

    /// One tab as a persistable record: focused-pane cwd, launch identity and
    /// the full split tree. Shared by the session autosave and the workspace
    /// export so both always describe tabs identically.
    pub(super) fn tab_session(&self, tab: &TabEntry) -> session::TabSession {
        let pane_cwd = |id: PaneId| {
            self.pane(id).map(|p| p.nebula_state.cwd.trim().to_owned()).unwrap_or_default()
        };
        // 每个叶子除 cwd 外还记录「此刻前台的 AI 对话」：running_program 由
        // hook/OSC 设置、133;D 收尾清除，是「快照瞬间它还开着」的存活判据；
        // 会话 id 必须与它同源（id 记录后前台可能换了别的程序）。只有 hook
        // 能报 id 的 claude/codex 走精确 resume，OSC 认出的裸 claude 退化
        // `--continue`，其余来源不接续。
        let pane_agent = |id: PaneId| -> Option<session::AgentSession> {
            let state = &self.pane(id)?.nebula_state;
            let program = state.running_program.as_deref()?;
            match &state.ai_session {
                Some(identity) if identity.source == program => Some(session::AgentSession {
                    launch_options: None,
                    codex_profile: None,
                    permission_mode: None,
                    session_file: None,
                    source: identity.source.clone(),
                    session_id: Some(identity.session_id.clone()),
                }),
                _ if matches!(program, "claude" | "codex") => Some(session::AgentSession {
                    launch_options: None,
                    codex_profile: None,
                    permission_mode: None,
                    session_file: None,
                    source: program.to_owned(),
                    session_id: None,
                }),
                _ => None,
            }
        };
        let mut leaves = Vec::new();
        tab.layout.leaves(&mut leaves);
        session::TabSession {
            cwd: pane_cwd(tab.active_pane),
            custom_name: tab.custom_name.clone(),
            color: tab.custom_color,
            launch: Some(Self::launch_session(&tab.launch)),
            layout: Some(Self::layout_session(&tab.layout, &pane_cwd, &pane_agent)),
            active_pane: leaves.iter().position(|id| *id == tab.active_pane).unwrap_or(0),
        }
    }

    /// The persistable subset of a tab's launch identity. Document/settings
    /// tabs are filtered out before this is called; mapping them to `Default`
    /// keeps the function total without giving them a session meaning.
    pub(super) fn launch_session(launch: &TabLaunch) -> session::LaunchSession {
        match launch {
            TabLaunch::Default
            | TabLaunch::Document(_)
            | TabLaunch::Image(_)
            | TabLaunch::Settings => session::LaunchSession::Default,
            TabLaunch::Shell { name, shell } => session::LaunchSession::Shell {
                name: name.clone(),
                program: shell.program().to_owned(),
                args: shell.args().to_vec(),
            },
            TabLaunch::Profile(profile) => crate::profile_launch::snapshot(profile.clone()),
            TabLaunch::Ssh(host) => session::LaunchSession::Ssh { host: host.clone() },
        }
    }

    /// Serialize a layout tree, resolving each leaf to its pane's cwd plus the
    /// AI conversation running in it (if any).
    pub(super) fn layout_session(
        layout: &Layout,
        pane_cwd: &impl Fn(PaneId) -> String,
        pane_agent: &impl Fn(PaneId) -> Option<session::AgentSession>,
    ) -> session::LayoutSession {
        match layout {
            Layout::Leaf(id) => session::LayoutSession::Pane {
                pane_id: None,
                pty_identity: None,
                custom_name: None,
                launch: None,
                cwd: pane_cwd(*id),
                agent: pane_agent(*id),
            },
            Layout::Split { direction, ratio, first, second, .. } => {
                session::LayoutSession::Split {
                    axis: match direction {
                        crate::display::SplitDirection::LeftRight => session::SplitAxis::LeftRight,
                        crate::display::SplitDirection::TopBottom => session::SplitAxis::TopBottom,
                    },
                    ratio_permille: (ratio.clamp(0.0, 1.0) * 1000.0).round() as u16,
                    first: Box::new(Self::layout_session(first, pane_cwd, pane_agent)),
                    second: Box::new(Self::layout_session(second, pane_cwd, pane_agent)),
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use session::LaunchSession;

    fn codex(id: Option<&str>) -> session::AgentSession {
        session::AgentSession {
            source: "codex".into(),
            session_id: id.map(str::to_owned),
            session_file: None,
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
        }
    }

    fn split(
        first: session::LayoutSession,
        second: session::LayoutSession,
    ) -> session::LayoutSession {
        session::LayoutSession::Split {
            axis: session::SplitAxis::LeftRight,
            ratio_permille: 500,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    #[test]
    fn focus_slots_do_not_depend_on_agent_presence_or_successful_siblings() {
        let mut targets = RestoredPanes::default();
        targets.record(Some(10), None, None);
        targets.record(None, None, None);
        targets.record(Some(30), None, None);
        targets.record(Some(40), None, None);
        assert_eq!(targets.focused(1, 10), 10);
        assert_eq!(targets.focused(2, 10), 30);
        assert_eq!(targets.focused(3, 10), 40);
        assert_eq!(
            targets.into_agents(&LaunchSession::Default, &TabLaunch::Default, 10).count(),
            0
        );
    }

    #[test]
    fn only_default_secondary_shells_can_resume_after_profile_fallback() {
        let profile = LaunchSession::Profile {
            name: "fixture".into(),
            command: "not-a-shell".into(),
            args: Vec::new(),
            cwd: None,
            shell_id: None,
            profile_id: None,
            env_snapshot: None,
        };
        let agent = codex(Some("fixture"));
        let recipients = |launch: &LaunchSession, restored: &TabLaunch| {
            let mut targets = RestoredPanes::default();
            targets.record(Some(10), Some(&agent), None);
            targets.record(Some(20), Some(&agent), None);
            targets.record(Some(30), Some(&agent), Some(&LaunchSession::Default));
            targets.record(Some(40), Some(&agent), Some(&profile));
            targets.into_agents(launch, restored, 10).map(|(id, _)| id).collect::<Vec<_>>()
        };
        let inherited = TabLaunch::Profile(crate::profile_launch::resolve(&profile).unwrap());
        assert!(recipients(&profile, &inherited).is_empty());
        assert_eq!(recipients(&profile, &TabLaunch::Default), [20, 30]);
        assert_eq!(recipients(&LaunchSession::Default, &TabLaunch::Default), [10, 20, 30]);
        let host = "fixture.invalid".to_owned();
        assert_eq!(
            recipients(&LaunchSession::Ssh { host: host.clone() }, &TabLaunch::Ssh(host)),
            [20, 30]
        );
    }

    #[test]
    fn failed_split_cannot_route_an_incompatible_launch_to_a_local_shell() {
        let leaf = |agent, launch| session::LayoutSession::Pane {
            pane_id: None,
            pty_identity: None,
            cwd: "/shared".into(),
            custom_name: None,
            agent,
            launch,
        };
        for launch in [
            LaunchSession::Ssh { host: "fixture.invalid".into() },
            LaunchSession::Serial { destination: "serial:COM3".into() },
            LaunchSession::Command { name: "tool".into(), program: "tool".into(), args: vec![] },
        ] {
            let saved = split(
                leaf(Some(codex(Some("local"))), Some(LaunchSession::Default)),
                split(leaf(None, None), leaf(Some(codex(Some("other"))), Some(launch))),
            );
            let mut spawns = [Some(10), None, Some(30)].into_iter();
            let mut targets = RestoredPanes::default();
            WindowContext::rebuild_layout(&saved, &mut targets, &mut |_| spawns.next().unwrap())
                .unwrap();
            assert_eq!(targets.focused(2, 10), 30);
            let commands: Vec<_> = targets
                .into_agents(&LaunchSession::Default, &TabLaunch::Default, 10)
                .map(|(pane, agent)| (pane, agent.resume_command()))
                .collect();
            assert_eq!(commands, [(10, Some("codex resume local".into()))]);
        }
    }

    #[test]
    fn explicit_shell_requires_the_saved_program_and_arguments_on_the_seed() {
        let shell = |program: &str, distro: &str| LaunchSession::Shell {
            name: "WSL".into(),
            program: program.into(),
            args: vec!["-d".into(), distro.into()],
        };
        let saved = shell("wsl.exe", "Debian");
        let restored = TabLaunch::Shell {
            name: "WSL".into(),
            shell: tty::Shell::new("wsl.exe".into(), vec!["-d".into(), "Debian".into()]),
        };
        let agent = codex(Some("fixture"));
        let recipients = |leaf: &LaunchSession, actual: &TabLaunch| {
            let mut targets = RestoredPanes::default();
            targets.record(Some(10), Some(&agent), Some(leaf));
            targets.record(Some(20), Some(&agent), Some(leaf));
            targets.into_agents(&saved, actual, 10).map(|(id, _)| id).collect::<Vec<_>>()
        };
        assert_eq!(recipients(&saved, &restored), [10]);
        assert_eq!(recipients(&LaunchSession::Default, &restored), [20]);
        assert!(recipients(&shell("wsl.exe", "Ubuntu"), &restored).is_empty());
        assert!(recipients(&shell("other.exe", "Debian"), &restored).is_empty());
        assert!(recipients(&saved, &TabLaunch::Default).is_empty());
    }

    #[test]
    fn failed_split_cannot_lend_its_conversation_to_a_sibling_with_the_same_cwd() {
        let leaf = |id: Option<&str>| session::LayoutSession::Pane {
            pane_id: None,
            pty_identity: None,
            cwd: "/shared".into(),
            custom_name: None,
            launch: None,
            agent: Some(codex(id)),
        };
        for last in [None, Some("third")] {
            let saved = split(leaf(Some("first")), split(leaf(Some("failed")), leaf(last)));
            let mut spawns = [Some(10), None, Some(30)].into_iter();
            let mut targets = RestoredPanes::default();
            let layout = WindowContext::rebuild_layout(&saved, &mut targets, &mut |_| {
                spawns.next().unwrap()
            })
            .unwrap();
            let mut live = Vec::new();
            layout.leaves(&mut live);
            assert_eq!(live, [10, 30]);
            assert_eq!(targets.focused(2, 10), 30);
            assert_eq!(targets.focused(1, 10), 10);
            assert_eq!(targets.focused(3, 10), 10);
            let commands: Vec<_> = targets
                .into_agents(&LaunchSession::Default, &TabLaunch::Default, 10)
                .map(|(pane, agent)| (pane, agent.resume_command()))
                .collect();
            let third = last.map(|_| "codex resume third".to_owned());
            assert_eq!(commands, [(10, Some("codex resume first".into())), (30, third)]);
        }
    }
}
