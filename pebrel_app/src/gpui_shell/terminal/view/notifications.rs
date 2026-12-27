use crate::ai_agents::{AgentKind, AgentStatus};
use gpui::{Context, EventEmitter as _};

impl super::TerminalView {
    pub(crate) fn is_reading_answer(&self) -> bool {
        self.answer_reader.is_some()
    }

    pub(super) fn notify_command_done(&self, exit_code: Option<i32>, cx: &mut Context<Self>) {
        if let Some(started) = self.command_started
            && let Some(notification) = crate::notify::Notification::command_finished(
                self.running_program.clone(),
                started.elapsed(),
                exit_code,
                self.agent_activity.hook_seen(),
            )
        {
            cx.emit(super::TerminalViewEvent::Notification(notification));
        }
    }
}

pub(super) use crate::ai_hook::lifecycle::screen_notification;

/// `passthrough` marks a foreground program that only relays a multiplexed
/// pane, so the screen may name the Agent running inside it.
pub(super) fn screen_program(
    current: Option<&str>,
    identified: Option<AgentKind>,
    passthrough: bool,
) -> Option<String> {
    match current {
        Some(program) if AgentKind::parse(program).is_some() => Some(program.to_owned()),
        Some(program) if !passthrough && !screen_identity_allowed(Some(program)) => None,
        _ => identified.map(|agent| agent.slug().to_owned()),
    }
}

/// A known non-agent command (for example a quiet `yarn serve`) cannot
/// consume screen evidence. Shell wrappers still need guest identification.
pub(super) fn needs_agent_screen(current: Option<&str>, passthrough: bool) -> bool {
    passthrough || current.and_then(AgentKind::parse).is_some() || screen_identity_allowed(current)
}

pub(super) fn screen_identity_allowed(current: Option<&str>) -> bool {
    current.is_none_or(|program| {
        crate::process_tree::is_interactive_shell_command(program)
            || crate::process_tree::display_name(program).eq_ignore_ascii_case("ssh")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_completion_and_attention_are_edges_not_idle_polling() {
        // 无 hook 时屏幕是唯一证据，「完成」照旧提示。
        assert_eq!(
            screen_notification(AgentStatus::Working, AgentStatus::Done, false),
            Some(false)
        );
        assert_eq!(
            screen_notification(AgentStatus::Blocked, AgentStatus::Done, false),
            Some(false)
        );
        assert_eq!(
            screen_notification(AgentStatus::Working, AgentStatus::Blocked, false),
            Some(true)
        );
        assert_eq!(
            screen_notification(AgentStatus::Unknown, AgentStatus::Blocked, false),
            Some(true)
        );
        assert_eq!(screen_notification(AgentStatus::Done, AgentStatus::Done, false), None);
        assert_eq!(screen_notification(AgentStatus::Blocked, AgentStatus::Blocked, false), None);
        assert_eq!(screen_notification(AgentStatus::Unknown, AgentStatus::Idle, false), None);
        assert_eq!(screen_notification(AgentStatus::Idle, AgentStatus::Idle, false), None);
    }

    /// hook 在场时，屏幕推断的 Done 不能触发完成通知。
    #[test]
    fn screen_inferred_completion_stays_silent_while_hooks_are_live() {
        assert_eq!(screen_notification(AgentStatus::Working, AgentStatus::Done, true), None);
        assert_eq!(screen_notification(AgentStatus::Blocked, AgentStatus::Done, true), None);
        // 等输入是真事件，与完成无关，不受 hook 影响。
        assert_eq!(
            screen_notification(AgentStatus::Working, AgentStatus::Blocked, true),
            Some(true)
        );
    }

    #[test]
    fn screen_capture_is_skipped_only_when_no_detected_agent_can_be_used() {
        for current in [
            None,
            Some("yarn"),
            Some("node.exe"),
            Some("vim"),
            Some("ssh"),
            Some("pwsh.exe"),
            Some("codex"),
            Some("claude"),
            Some("mydev"),
        ] {
            for passthrough in [false, true] {
                let can_consume =
                    screen_program(current, Some(AgentKind::Claude), passthrough).is_some();
                assert_eq!(
                    needs_agent_screen(current, passthrough),
                    can_consume,
                    "{current:?} {passthrough}"
                );
            }
        }
    }

    #[test]
    fn wsl_and_ssh_wrappers_allow_identifying_the_guest_agent() {
        for wrapper in [None, Some("wsl"), Some("ssh"), Some("bash")] {
            assert_eq!(
                screen_program(wrapper, Some(AgentKind::Claude), false),
                Some("claude".into())
            );
        }
        assert_eq!(
            screen_program(Some("codex"), Some(AgentKind::Claude), false),
            Some("codex".into())
        );
        assert_eq!(screen_program(Some("vim"), Some(AgentKind::Claude), false), None);
        assert_eq!(screen_program(Some("wsl"), None, false), None);
    }

    #[test]
    fn an_unobserved_multiplexer_wrapper_relays_the_guest_agent_identity() {
        // The wrapper name is arbitrary (a launcher script); only remote process
        // evidence of a multiplexer client marks it as a relay.
        assert_eq!(screen_program(Some("mydev"), Some(AgentKind::Codex), false), None);
        assert_eq!(
            screen_program(Some("mydev"), Some(AgentKind::Codex), true),
            Some("codex".into())
        );
        assert_eq!(screen_program(Some("mydev"), None, true), None);
        assert_eq!(
            screen_program(Some("claude"), Some(AgentKind::Codex), true),
            Some("claude".into())
        );
    }
}
