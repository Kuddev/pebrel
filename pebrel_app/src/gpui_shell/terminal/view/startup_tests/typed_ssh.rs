use super::*;

#[gpui::test]
fn ssh_tab_name_and_hover_preserve_host_identity_across_remote_titles(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("root@192.0.2.10:2222".into());
        view.ssh_label = Some("SG-1 新加坡".into());
        view.process_event(Event::CwdReport("/srv/project".into()), cx);
        view.process_event(Event::Title("NEBULA|/srv/project|main|htop".into()), cx);
        assert_eq!(view.tab_label(cx), "SG-1 新加坡");
        assert_eq!(
            view.tab_tooltip("SG-1 新加坡"),
            "SG-1 新加坡\nroot@192.0.2.10:2222\n/srv/project\nhtop"
        );
        assert!(
            view.tab_tooltip("手动命名").starts_with("手动命名\nSG-1 新加坡\nroot@192.0.2.10:2222")
        );
        view.ssh_label = None;
        assert_eq!(view.tab_label(cx), "root@192.0.2.10:2222");
    });
}

#[gpui::test]
fn copied_host_tooltip_and_fallback_use_the_connection_target(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("pebrel-host-copy".into());
        view.ssh_target = Some("sre@192.168.56.20".into());
        view.ssh_label = Some("Rocky-56.20".into());
        assert_eq!(view.tab_label(cx), "Rocky-56.20");
        let tooltip = view.tab_tooltip("Rocky-56.20");
        assert!(tooltip.contains("sre@192.168.56.20"), "{tooltip}");
        assert!(!tooltip.contains("pebrel-host-copy"), "{tooltip}");
        view.ssh_label = None;
        assert_eq!(view.tab_label(cx), "sre@192.168.56.20");
    });
}

#[gpui::test]
fn typed_ssh_names_a_local_tab_only_while_ssh_runs(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.process_event(Event::CwdReport("/home/test/project".into()), cx);
        view.process_event(
            Event::UserVar { name: "pebrel_shell".into(), value: "local:parent".into() },
            cx,
        );
        view.suggest.line_buf = "ssh -p 2201 deploy@192.0.2.44".into();
        super::super::super::suggest::commit_line(&mut view.suggest);
        view.on_command_start(cx);
        assert_eq!(view.tab_label(cx), "deploy@192.0.2.44:2201");
        // The remote shell returns to its prompt while the local SSH client
        // remains connected. Neither its directory nor OSC 133;D ends the host.
        view.process_event(
            Event::UserVar { name: "pebrel_shell".into(), value: "remote:child".into() },
            cx,
        );
        view.process_event(Event::CwdReport("/srv/remote".into()), cx);
        assert_eq!(view.tab_label(cx), "deploy@192.0.2.44:2201");
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert_eq!(view.tab_label(cx), "deploy@192.0.2.44:2201");
        view.suggest.line_buf = "uptime".into();
        super::super::super::suggest::commit_line(&mut view.suggest);
        view.on_command_start(cx);
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert_eq!(view.tab_label(cx), "deploy@192.0.2.44:2201");

        // The enclosing shell reports its own identity after SSH actually exits.
        view.process_event(
            Event::UserVar { name: "pebrel_shell".into(), value: "local:parent".into() },
            cx,
        );
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        view.process_event(Event::CwdReport("/home/test/project".into()), cx);
        assert_eq!(view.tab_label(cx), "project");

        view.suggest.last_committed = "ssh -N -L 8080:localhost:80 deploy@192.0.2.44".into();
        view.on_command_start(cx);
        assert_eq!(view.tab_label(cx), "project · ssh");
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);

        // A built-in SSH pane keeps its own host name.
        view.ssh_destination = Some("root@192.0.2.10".into());
        view.suggest.last_committed = "ssh deploy@192.0.2.44".into();
        view.on_command_start(cx);
        assert_eq!(view.tab_label(cx), "root@192.0.2.10");
    });
}

#[gpui::test]
fn typed_ssh_replays_openssh_output_through_the_terminal_parser(cx: &mut TestAppContext) {
    let recording: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/typed_ssh_pty.json")).unwrap();
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let (session, _input, mut events, proxy) = session::test_session_with_events();
        view.session = Some(session);
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        let mut stream = pebrel_terminal::event_loop::StreamProcessor::default();
        // Captured from an actual loopback OpenSSH PTY. The local ssh.exe was
        // still alive after the connected phase's remote OSC 133;D. Only after
        // the server disconnected did connection.ps1 emit the parent identity.
        for (phase, expected) in
            [("connected", recording["destination"].as_str().unwrap()), ("disconnected", "project")]
        {
            for chunk in recording[phase].as_str().unwrap().as_bytes().chunks(7) {
                stream.feed(&mut view.session.as_ref().unwrap().term.lock(), &proxy, chunk);
            }
            let mut command_ends = 0;
            while let Ok(event) = events.try_recv() {
                command_ends += usize::from(matches!(event, Event::CommandDone { .. }));
                view.process_event(event, cx);
            }
            assert_eq!(command_ends, 1, "{phase}");
            assert_eq!(view.tab_label(cx), expected, "{phase}");
        }
    });
}
