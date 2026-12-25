use super::*;

#[gpui::test]
fn active_tmux_suppresses_outer_agent_snapshot_for_ssh_and_local(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, _| {
        view.running_program = Some("claude".into());
        view.ai_session = Some(crate::display::AiSessionIdentity {
            source: "claude".into(),
            session_id: "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c".into(),
        });
        assert!(view.session_agent().is_some());

        view.local_tmux_target = Some(crate::ssh_session::ResumeTarget::sample());
        assert_eq!(view.session_agent(), None);
        view.local_tmux_target = None;
        assert!(view.session_agent().is_some());

        view.ssh_destination = Some("dev@example.com".into());
        view.session
            .as_ref()
            .unwrap()
            .multiplexer_client
            .store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(view.session_agent(), None);
    });
}

#[gpui::test]
fn restored_tab_label_survives_until_shell_reports_new_title_or_cwd(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("dev@example.com".into());
        view.seed_restored_label("fix-auth".into(), cx);
        assert_eq!(view.tab_label(cx), "fix-auth");

        view.process_event(Event::Title("new-title".into()), cx);
        assert_eq!(view.tab_label(cx), "dev@example.com");

        view.seed_restored_label("fix-auth".into(), cx);
        assert_eq!(view.tab_label(cx), "fix-auth");
        view.process_event(Event::CwdReport("/srv/app".into()), cx);
        assert_eq!(view.tab_label(cx), "dev@example.com");
    });
}
