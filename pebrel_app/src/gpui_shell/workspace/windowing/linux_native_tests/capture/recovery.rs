//! Opt-in QA evidence only. The PTY child reads one literal command, never evaluates it.
use super::*;
use crate::session::{self, AgentSession, LaunchSession, LayoutSession, Session, TabSession};

const READER: &str = r##"set -eu
printf '\033[2J\033[H\033]133;A\007demo@work:~$ \033]133;B\007'
IFS= read -r submitted
printf '%s\n' "$submitted" >received.tmp
mv received.tmp received.txt
set -f
set -- $submitted
[ "$#" = 6 ] && [ "$1" = codex ] && [ "$2" = --no-daemon ] && [ "$3" = -p ] && [ "$5" = resume ] || exit 2
printf '\033[2J\033[H\n  \033[1;36mPROJECT\033[0m   %s\n\n  CLIENT    %s\n  PROFILE   %s\n  \033[1;33mTHREAD\033[0m    %s\n\n  $ %s\n\n  PTY receipt only\n' "${PWD##*/}" "$2" "$4" "$6" "$submitted"
IFS= read -r _
"##;

pub(super) async fn record(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    let root = tempfile::tempdir().unwrap();
    let projects = [
        ("atlas", "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c"),
        ("orbit", "01a079fa-4a9b-7d93-8a4a-4a7a9edaf247"),
    ];
    let mut tabs = Vec::new();
    for (project, thread) in projects {
        let dir = root.path().join(project);
        std::fs::create_dir(&dir).unwrap();
        let script = dir.join("receiver.sh");
        std::fs::write(&script, READER).unwrap();
        let cwd = dir.to_str().unwrap().to_string();
        let mut tab = TabSession::single(cwd.clone(), Some(project.into()), None);
        tab.launch = Some(LaunchSession::Shell {
            name: "fixture".into(),
            program: "/bin/sh".into(),
            args: vec![script.to_str().unwrap().into()],
        });
        let source = format!("codex --no-daemon -p {project} resume --last");
        tab.layout = Some(LayoutSession::Pane {
            cwd,
            launch: None,
            custom_name: None,
            agent: Some(AgentSession {
                source: "codex".into(),
                session_id: Some(thread.into()),
                launch_options: session::submitted_launch_options(&source),
                codex_profile: None,
                permission_mode: None,
                session_file: None,
            }),
        });
        tabs.push(tab);
    }
    let file = root.path().join("session.json");
    session::save_to(&file, &Session::new(0, tabs)).unwrap();
    let saved = session::load_from(&file).unwrap();
    assert_eq!(saved.tabs.len(), 2);
    for (tab, (project, thread)) in saved.tabs.iter().zip(projects).rev() {
        let expected = format!("codex --no-daemon -p {project} resume {thread}");
        let view = handle
            .update(cx, |_, window, cx| {
                workspace.update(cx, |state, cx| {
                    assert!(state.restore_tab(tab, true, window, cx));
                    state.activate_tab(state.tabs.len() - 1, window, cx);
                    state.tabs[state.active].focused_view().unwrap().clone()
                })
            })
            .unwrap();
        let receipt = root.path().join(project).join("received.txt");
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let ready = handle
                .update(cx, |_, window, cx| {
                    let id = workspace.read(cx).runtime_window_id;
                    let read = view.read(cx).runtime_read(id, 32, None);
                    window.refresh();
                    window.draw(cx).clear(cx);
                    read.is_ok_and(|r| {
                        r.text.contains("PTY receipt only") && r.text.contains(thread)
                    })
                })
                .unwrap();
            if ready {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "missing receipt for {project}");
            cx.background_executor().timer(Duration::from_millis(50)).await;
        }
        assert_eq!(std::fs::read_to_string(receipt).unwrap(), format!("{expected}\n"));
        cx.background_executor().timer(Duration::from_millis(250)).await;
        shot(args(&output.join(format!("{project}.png"))), events, cx).await;
    }
    let mut pair = args(&output.join("two-projects.png"));
    pair.extend([
        "--before".into(),
        output.join("orbit.png").to_str().unwrap().into(),
        "--promo".into(),
    ]);
    shot(pair, events, cx).await;
}
