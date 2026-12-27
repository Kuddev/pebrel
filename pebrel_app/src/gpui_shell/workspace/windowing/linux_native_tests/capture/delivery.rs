//! QA only: a disposable PTY advertises Pi's input contract. It never executes input.
use super::*;
use crate::session::LaunchSession;

const PROBE: &str = r#"import sys,os,select,termios,tty,time
from pathlib import Path
s='Review PR #96。'
expected=b'\x1b[200~'+s.encode()+b'\x1b[201~'
tty.setraw(0)
def send(text): os.write(1,text.encode())
def read(n):
    text=b''
    while len(text)<n:
        if not select.select([0],[],[],8)[0]:raise TimeoutError('expected input')
        text+=os.read(0,n-len(text))
    return text

def show(label,outcome,lines):
    send('\x1b[2J\x1b[H\r\n  \x1b[1;36mPI\x1b[0m    /    input check\r\n\r\n  '+label+'\r\n\r\n  '+outcome+'\r\n\r\n  '+lines+'\r\n\r\n  PTY fixture\r\n')

send('\x1b[?2004h\x1b]7501;state=working:app=pi\x07')
show('PTY ready','Waiting','0 submissions')
for index in range(2):
    data=read(len(expected)); assert data==expected
    if index==0:
        assert not select.select([0],[],[],.14)[0]
        show('\x1b[33mDRAFT\x1b[0m   --no-submit',s,'0 submissions')
    else:
        show('Reading',s,'0 submissions')
        assert read(1)==b'\r'
        assert not select.select([0],[],[],.16)[0]
        show('\x1b[32mSENT\x1b[0m    Enter',s,'1 submission')
    Path(str(index)+'.data').write_bytes(data)
    Path(str(index)+'.ok').touch()
while os.read(0,1): raise AssertionError('unexpected repeated bytes')
"#;

pub(super) async fn record(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    let tmp = tempfile::tempdir().unwrap();
    let script = tmp.path().join("receipt.py");
    std::fs::write(&script, PROBE).unwrap();
    let (view, window_id, pane_id) = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let launch = LaunchSession::Command {
                    name: "Receipt".into(),
                    program: "/usr/bin/python3".into(),
                    args: vec!["-I".into(), "-u".into(), script.to_string_lossy().into_owned()],
                };
                let id =
                    state.add_terminal_with(launch, Some(tmp.path().to_owned()), None, window, cx);
                state.tab_meta[state.active].custom_name = Some("Pi delivery".into());
                (
                    state.tabs[state.active].focused_view().unwrap().clone(),
                    state.runtime_window_id,
                    id,
                )
            })
        })
        .unwrap();
    let prompt = "Review PR #96。";
    for (step, marker) in ["PTY ready", "DRAFT", "SENT"].into_iter().enumerate() {
        let deadline = std::time::Instant::now() + Duration::from_secs(14);
        loop {
            let ready = handle
                .update(cx, |_, window, cx| {
                    let v = view.read(cx);
                    let seen = v
                        .runtime_read(window_id, 32, None)
                        .is_ok_and(|text| text.text.contains(marker));
                    let ready =
                        seen && (step != 0 || v.runtime_agent().is_some_and(|a| a.kind == "pi"));
                    window.refresh();
                    window.draw(cx).clear(cx);
                    ready
                })
                .unwrap();
            if ready && (step == 0 || tmp.path().join(format!("{}.ok", step - 1)).is_file()) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no terminal receipt for {marker}");
            cx.background_executor().timer(Duration::from_millis(50)).await;
        }
        if step != 0 {
            assert_eq!(
                std::fs::read(tmp.path().join(format!("{}.data", step - 1))).unwrap(),
                format!("\x1b[200~{prompt}\x1b[201~").as_bytes()
            );
            cx.background_executor().timer(Duration::from_millis(240)).await;
            shot(args(&output.join(format!("pi-{step}.png"))), events, cx).await;
        }
        if step < 2 {
            let mut command = vec![
                "pebrel".into(),
                "ctl".into(),
                "prompt".into(),
                "--window".into(),
                window_id.to_string(),
                "--pane".into(),
                pane_id.to_string(),
                "--text".into(),
                prompt.into(),
            ];
            if step == 0 {
                command.push("--no-submit".into());
            }
            shot(command, events, cx).await;
        }
    }
    let mut pair = args(&output.join("pi-pair.png"));
    pair.extend([
        "--before".into(),
        output.join("pi-1.png").to_string_lossy().into_owned(),
        "--promo".into(),
    ]);
    shot(pair, events, cx).await;
}
