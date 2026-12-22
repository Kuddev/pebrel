//! Cached host identity and live task details for terminal tab chrome.

use super::{TerminalView, last_path_component};

/// Resolve once at launch so later changes to the default shell cannot relabel a live pane.
pub(super) fn shell_artwork(
    context: &crate::runtime_exec::PaneExecContext,
    shell_name: Option<&str>,
) -> Option<crate::shell_detect::ShellArtwork> {
    use crate::shell_detect::shell_artwork;

    if let Some(distro) = context.wsl_distribution() {
        return match distro {
            Some(distro) => shell_artwork(&format!("wsl:{distro}")),
            None => shell_artwork("wsl"),
        };
    }
    let id = match context.shell_program() {
        Some(program) => {
            let filename = program.rsplit(['/', '\\']).next().unwrap_or(program);
            std::borrow::Cow::Borrowed(std::path::Path::new(filename).file_stem()?.to_str()?)
        },
        None => std::borrow::Cow::Owned(crate::platform::shell::default_shell_id()),
    };
    shell_artwork(&id).or_else(|| shell_name.and_then(shell_artwork))
}

pub(super) struct ManualSshLabel {
    destination: String,
    label: String,
}

struct SavedSshIdentity {
    label: Option<String>,
    target: String,
}

/// 已保存主机的展示信息：名字和真实连接地址。副本的 destination 是内部
/// 身份，不能直接显示给用户。
fn saved_ssh_identity(destination: &str, directory: &std::path::Path) -> Option<SavedSshIdentity> {
    let profiles = crate::ssh_profiles::SshProfiles::load(&directory.join("ssh_profiles.json"))
        .map_err(|error| log::warn!("Could not load SSH tab names: {error}"))
        .ok()?;
    let label = profiles
        .for_destination(destination)
        .label
        .map(|label| label.trim().to_owned())
        .filter(|label| !label.is_empty());
    let target = profiles.connection_destination(destination).to_owned();
    Some(SavedSshIdentity { label, target })
}

fn ssh_label(destination: Option<&str>, directory: &std::path::Path) -> Option<String> {
    saved_ssh_identity(destination?, directory)?.label
}

/// Resolve a tab title without looking up the directory if a title is already known.
fn resolve_label<'a>(
    static_titles: bool,
    ai_task: impl FnOnce() -> Option<&'a str>,
    ssh: Option<(&str, Option<&str>)>,
    directory: impl FnOnce() -> Option<String>,
) -> String {
    if !static_titles && let Some(task) = ai_task() {
        return task.to_owned();
    }
    if let Some((destination, saved)) = ssh {
        return saved.unwrap_or(destination).to_owned();
    }
    directory().unwrap_or_else(|| ".".to_owned())
}

/// Name for a typed connection already parsed by the shared SSH authority:
/// the saved host label, else `user@host[:port]`.
fn manual_ssh_label(destination: &str, directory: &std::path::Path) -> Option<String> {
    // The parser returns `ssh://` only for ports; profiles store `host:port`.
    let (address, port) = crate::display::split_destination_port(
        destination.strip_prefix("ssh://").unwrap_or(destination),
    );
    let destination = crate::display::join_destination_port(&address, &port);
    if destination.is_empty() || destination.chars().any(char::is_control) {
        return None;
    }
    ssh_label(Some(&destination), directory).or(Some(destination))
}

impl TerminalView {
    pub(crate) fn inherits_windows_host_token(&self) -> bool {
        self.ssh_destination.is_none()
            && self
                .exec_context
                .as_ref()
                .is_some_and(|context| context.wsl_distribution().is_none())
            && matches!(
                self.suggest.suggest_env.history_scope(),
                crate::nebula_history::HistoryScope::Local
            )
    }

    /// 目录来自 shell 上报；不要从带 Powerline 图标的提示符或选区反推路径。
    pub fn working_directory(&self) -> Option<&str> {
        let path = self.cwd.as_str();
        ((path.starts_with('/') || std::path::Path::new(path).is_absolute())
            && !path.chars().any(char::is_control))
        .then_some(path)
    }

    pub fn copy_working_directory(
        &self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        use crate::i18n::Message;

        let Some(path) = self.working_directory() else { return false };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.to_owned()));
        crate::gpui_shell::toast::toast(
            window,
            cx,
            crate::display::ToastKind::Info,
            super::ui_language().text(Message::CommonCwdCopied),
        );
        true
    }

    pub(super) fn refresh_ssh_label(&mut self) {
        let identity = self.ssh_destination.as_deref().and_then(|destination| {
            saved_ssh_identity(destination, &crate::display::nebula_data_dir())
        });
        match identity {
            Some(identity) => {
                self.ssh_label = identity.label;
                self.ssh_target = Some(identity.target);
            },
            None => {
                self.ssh_label = None;
                self.ssh_target = None;
            },
        }
    }

    /// 展示用的连接目标：副本的 `ssh_destination` 是内部身份，界面显示真实地址。
    pub(crate) fn ssh_display_target(&self) -> Option<&str> {
        self.ssh_target.as_deref().or(self.ssh_destination.as_deref())
    }

    /// The existing connection stack owns the lifetime; OSC 133;D only ends a
    /// foreground command. Load saved labels only when the destination changes.
    pub(super) fn refresh_manual_ssh_label(&mut self) -> bool {
        let destination = self
            .ssh_destination
            .is_none()
            .then(|| self.suggest.completion_context.ssh_destination())
            .flatten();
        if self.manual_ssh_label.as_ref().map(|host| host.destination.as_str()) == destination {
            return false;
        }
        self.manual_ssh_label = destination.and_then(|destination| {
            Some(ManualSshLabel {
                destination: destination.to_owned(),
                label: manual_ssh_label(destination, &crate::display::nebula_data_dir())?,
            })
        });
        true
    }

    /// Follow the current AI task unless the user keeps the directory or SSH
    /// name (including a typed SSH connection). Workspace manual names take
    /// precedence over either mode.
    pub fn tab_label(&self, cx: &gpui::App) -> String {
        let static_titles = crate::gpui_shell::config::static_tab_titles(cx);
        let manual_ssh = self
            .exited
            .is_none()
            .then_some(self.manual_ssh_label.as_ref())
            .flatten()
            .map(|host| (host.label.as_str(), None));
        let ssh = self
            .ssh_destination
            .as_deref()
            .map(|destination| {
                (self.ssh_target.as_deref().unwrap_or(destination), self.ssh_label.as_deref())
            })
            .or(manual_ssh);
        resolve_label(
            static_titles,
            || self.reported_ai_task(),
            ssh,
            || {
                let local = self.local_tab_label();
                if self.running_program.as_deref() == Some("ssh") {
                    // An unparsed ssh line still must not look like a plain local tab.
                    Some(format!("{local} · ssh"))
                } else {
                    Some(local)
                }
            },
        )
    }

    fn local_tab_label(&self) -> String {
        last_path_component(&self.cwd)
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .and_then(|path| last_path_component(&path.to_string_lossy()))
            })
            .unwrap_or_else(|| ".".to_owned())
    }

    fn reported_ai_task(&self) -> Option<&str> {
        if self.exited.is_some()
            || matches!(self.ssh_stage, Some(crate::ssh_session::SshStage::Failed(_)))
        {
            return None;
        }
        let program = self
            .running_program
            .as_deref()
            .or_else(|| self.ai_session.as_ref().map(|session| session.source.as_str()))?;
        let agent = crate::ai_agents::AgentKind::parse(program)?;
        let title = crate::ai_agents::native_title::task_name(agent, &self.title);
        (!title.is_empty()
            && !(agent == crate::ai_agents::AgentKind::Antigravity
                && crate::platform::Platform::current() == crate::platform::Platform::Windows
                && crate::ai_agents::native_title::windows_process_title(title))
            && title != "shell"
            && title != program
            && title != agent.label()
            && title != agent.display_name()
            && title != self.cwd
            && Some(title) != self.ssh_destination.as_deref()
            && pebrel_terminal::event::shell_title_payload(title).is_none())
        .then_some(title)
        .or_else(|| self.agent_activity.task_title())
    }

    /// Hover uses only already observed state: no filesystem scans, SSH calls,
    /// or process enumeration on the render path.
    pub(crate) fn tab_tooltip(&self, tab_name: &str) -> String {
        let mut lines = vec![tab_name.to_owned()];
        if let Some(destination) = &self.ssh_destination {
            let target = self.ssh_target.as_deref().unwrap_or(destination);
            if let Some(label) = &self.ssh_label
                && label != tab_name
            {
                lines.push(label.clone());
            }
            if target != tab_name && Some(target) != self.ssh_label.as_deref() {
                lines.push(target.to_owned());
            }
        }
        if !self.cwd.trim().is_empty() && !lines.contains(&self.cwd) {
            lines.push(self.cwd.clone());
        }
        if self.exited.is_none()
            && !matches!(self.ssh_stage, Some(crate::ssh_session::SshStage::Failed(_)))
        {
            let program = self
                .running_program
                .as_deref()
                .or_else(|| self.ai_session.as_ref().map(|session| session.source.as_str()));
            if let Some(program) = program {
                let name = crate::ai_agents::AgentKind::parse(program)
                    .map_or(program, |agent| agent.label());
                let detail = match self.reported_ai_task() {
                    Some(task) => format!("{name} · {task}"),
                    None => name.to_owned(),
                };
                if !lines.contains(&detail) {
                    lines.push(detail);
                }
            }
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_ssh_names_are_loaded_from_the_selected_configuration() {
        let directory = tempfile::tempdir().unwrap();
        let mut profiles = crate::ssh_profiles::SshProfiles::default();
        let mut host = profiles.for_destination("root@192.0.2.10:2222");
        host.label = Some("  SG-1 新加坡  ".into());
        profiles.upsert(host);
        profiles.save(&directory.path().join("ssh_profiles.json")).unwrap();
        assert_eq!(
            ssh_label(Some("root@192.0.2.10:2222"), directory.path()).as_deref(),
            Some("SG-1 新加坡")
        );
        assert_eq!(ssh_label(Some("root@192.0.2.11"), directory.path()), None);
        assert_eq!(ssh_label(None, directory.path()), None);
        assert_eq!(
            ssh_label(Some("root@192.0.2.10:2222"), &directory.path().join("isolated")),
            None
        );
    }

    #[test]
    fn saved_copy_identity_resolves_label_and_connection_target() {
        let directory = tempfile::tempdir().unwrap();
        let mut profiles = crate::ssh_profiles::SshProfiles::default();
        let mut copy = profiles.for_destination("pebrel-host-copy");
        copy.label = Some("Rocky-56.20".into());
        profiles.upsert(copy);
        profiles.set_connection_destination("pebrel-host-copy", "sre@192.168.56.20").unwrap();
        profiles.save(&directory.path().join("ssh_profiles.json")).unwrap();

        let identity = saved_ssh_identity("pebrel-host-copy", directory.path()).unwrap();
        assert_eq!(identity.label.as_deref(), Some("Rocky-56.20"));
        assert_eq!(identity.target, "sre@192.168.56.20");
        assert_eq!(
            saved_ssh_identity("sre@192.168.56.20", directory.path())
                .map(|identity| identity.target),
            Some("sre@192.168.56.20".into())
        );
    }

    #[test]
    fn static_titles_keep_the_directory_and_following_mode_prefers_the_ai_task() {
        let local = || Some("pebrel".into());
        assert_eq!(
            resolve_label(true, || panic!("fixed titles do not read the task"), None, local),
            "pebrel"
        );
        for static_titles in [false, true] {
            assert_eq!(resolve_label(static_titles, || None, None, local), "pebrel");
            assert_eq!(resolve_label(static_titles, || None, None, || None), ".");
        }
    }

    #[test]
    fn task_and_ssh_labels_do_not_resolve_the_directory() {
        let unused = || panic!("the directory is only needed for a local fallback");
        let host = Some(("deploy@host", Some("prod")));
        assert_eq!(resolve_label(false, || Some("Build fix"), host, unused), "Build fix");
        assert_eq!(resolve_label(true, || Some("Build fix"), host, unused), "prod");
        assert_eq!(
            resolve_label(false, || None, Some(("deploy@host", None)), unused),
            "deploy@host"
        );
    }

    #[test]
    fn typed_ssh_names_follow_saved_labels_and_destinations() {
        let directory = tempfile::tempdir().unwrap();
        let mut profiles = crate::ssh_profiles::SshProfiles::default();
        let mut host = profiles.for_destination("root@192.0.2.10:2222");
        host.label = Some("SG-1 新加坡".into());
        profiles.upsert(host);
        profiles.save(&directory.path().join("ssh_profiles.json")).unwrap();
        let label = |line| {
            crate::ssh::ssh_destination(line)
                .and_then(|destination| manual_ssh_label(&destination, directory.path()))
        };

        for line in [
            "ssh -p 2222 root@192.0.2.10",
            "ssh -l root -p2222 192.0.2.10",
            "/usr/bin/ssh ssh://root@192.0.2.10:2222",
        ] {
            assert_eq!(label(line).as_deref(), Some("SG-1 新加坡"), "{line}");
        }
        for (port, name) in [(2222, "IPv6 production"), (2223, "IPv6 staging")] {
            let mut host = profiles.for_destination(&format!("root@[2001:db8::10]:{port}"));
            host.label = Some(name.into());
            profiles.upsert(host);
        }
        profiles.save(&directory.path().join("ssh_profiles.json")).unwrap();
        assert_eq!(label("ssh -p 2222 root@2001:db8::10").as_deref(), Some("IPv6 production"));
        assert_eq!(label("ssh -p 2223 root@2001:db8::10").as_deref(), Some("IPv6 staging"));
        assert_eq!(label("ssh -p 22 deploy@example.com").as_deref(), Some("deploy@example.com"));
        assert_eq!(label("ssh.exe -t build-box").as_deref(), Some("build-box"));
        for line in ["ssh host uptime", "ssh -N -L 8080:localhost:80 host", "ssh host | tee log"] {
            assert_eq!(label(line), None, "{line}");
        }
    }
}
