//! Real PTYs, no display server. The desktop test separately checks the GPUI
//! wiring. Each controller runs in a new process to exercise discovery from scratch.
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Instant;

use pebrel_terminal::event::{Notify, VoidListener, WindowSize};
use pebrel_terminal::event_loop::Msg;
use pebrel_terminal::grid::Dimensions;
use pebrel_terminal::index::{Column, Point};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::{Term, tty};

use super::*;

const ROLE: &str = "PEBREL_LIFETIME_TEST_ROLE";
const PARTICIPANT: &str = "session_host::process_tests::participant";
const PANE: u64 = (1 << 32) + 7;

// A foreground command with no dependencies on a login profile. It cannot
// finish the gated work before the test driver has actually killed the client.
const SHELL: &str = r#"
echo before-crash
while [ ! -f release ]; do sleep 0.05; done
i=0; while [ "$i" -lt 80 ]; do echo row-$i; i=$((i+1)); done
echo detached-output
echo finished > progress
read -r input
echo reply-$input
read -r input
"#;
const CMD: &str = r#"@echo off
echo before-crash
:waiting
if exist release goto released
ping -n 2 127.0.0.1 >nul
goto waiting
:released
for /L %%i in (0,1,79) do echo row-%%i
echo detached-output
echo finished>progress
set /p input=
echo reply-%input%
set /p input=
"#;

fn wait_for<T>(what: &str, mut poll: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(Instant::now() < deadline, "timeout: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Process(Child);

impl Process {
    fn start(root: &Path, role: &str) -> Self {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", PARTICIPANT, "--nocapture", "--test-threads=1"])
            .env(ROLE, role)
            .env("PEBREL_CONFIG_DIR", root)
            .env("NEBULA_CONFIG_DIR", root)
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        Self(crate::platform::process::hidden_command(&mut cmd).spawn().unwrap())
    }

    fn success(&mut self) {
        assert!(wait_for("client exit", || self.0.try_wait().unwrap()).success());
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
fn participant() {
    let Ok(role) = std::env::var(ROLE) else { return };
    let root = std::env::current_dir().unwrap();
    if role == "host" {
        server::run_at(root).unwrap();
        return;
    }
    let endpoint = transport::discover(&root).unwrap().pop().unwrap();
    initialize_at(&root, Some(endpoint)).unwrap();
    if let Some(stage) = role.strip_prefix("group-") {
        return group_client(&root, stage);
    }
    if role == "default-shell" {
        // This goes through the real unspecified-shell path, including login
        // on Darwin. No injected command, profile, or substitute PID.
        let (term, attachment, input) = connect_pane(root, PANE, tty::Options::default());
        let pid = wait_for("default shell PID", || {
            NonZeroU32::new(attachment.pid.load(Ordering::Acquire))
        })
        .get();
        let tree = crate::process_tree::descendants(pid).expect("initial default shell query");
        assert_eq!(tree.first().map(|row| row.pid), Some(pid));
        input.notify(b"printf 'host-%s\\n' ready\r".to_vec());
        wait_for("default shell reply", || {
            let term = term.lock();
            term.bounds_to_string(
                Point::new(term.topmost_line(), Column(0)),
                Point::new(term.bottommost_line(), term.last_column()),
            )
            .contains("host-ready")
            .then_some(())
        });
        let tree = crate::process_tree::descendants(pid).expect("default shell after prompt");
        assert_eq!(tree.first().map(|row| row.pid), Some(pid));
        input.0.send(Msg::Shutdown).unwrap();
        drain();
        return;
    }
    let fresh = role == "owner";
    assert_eq!(has_live(PANE), !fresh);
    let (term, attachment, input) = open_pane(root, PANE, fresh);
    let screen = || {
        let term = term.lock();
        term.bounds_to_string(
            Point::new(term.topmost_line(), Column(0)),
            Point::new(term.bottommost_line(), term.last_column()),
        )
    };
    let shell = wait_for("shell PID", || NonZeroU32::new(attachment.pid.load(Ordering::Acquire)));
    let marker = format!("{shell}:{}", identity(PANE).unwrap());
    if fresh {
        wait_for("initial output", || screen().contains("before-crash").then_some(()));
        fs::write("identity.tmp", &marker).unwrap();
        fs::rename("identity.tmp", "ready").unwrap();
        wait_for::<()>("driver to kill owner", || None);
    }
    assert_eq!(fs::read_to_string("ready").unwrap(), marker);
    wait_for("detached output", || screen().contains("detached-output").then_some(()));
    assert!(screen().contains("before-crash"));
    assert!(term.lock().history_size() > 0);
    if role == "update" {
        input.notify(b"still-running\r".to_vec());
        wait_for("same shell accepted input", || {
            screen().contains("reply-still-running").then_some(())
        });
        detach_for_update();
    } else {
        assert_eq!(role, "close");
        assert!(screen().contains("reply-still-running"));
    }
    input.0.send(Msg::Shutdown).unwrap();
    drain();
}

type Client =
    (Arc<FairMutex<Term<VoidListener>>>, Arc<Attachment>, pebrel_terminal::event_loop::Notifier);

fn open_pane(root: PathBuf, id: u64, fresh: bool) -> Client {
    let (program, args) = if !fresh {
        ("must-not-relaunch", vec![])
    } else if transport::CONPTY {
        ("cmd.exe", vec!["/d", "/q", "/c", "work.cmd"])
    } else {
        ("/bin/sh", vec!["work.sh"])
    };
    let mut options = tty::Options::default();
    options.shell =
        Some(tty::Shell::new(program.into(), args.into_iter().map(String::from).collect()));
    connect_pane(root, id, options)
}

fn connect_pane(root: PathBuf, id: u64, mut options: tty::Options) -> Client {
    options.working_directory = Some(root);
    options.env.insert(crate::ai_hook::PANE_ENV.into(), id.to_string());
    options.env.insert(crate::agent_env::PROCESS_ENV.into(), std::process::id().to_string());
    let size = WindowSize { num_lines: 12, num_cols: 80, cell_width: 8, cell_height: 16 };
    let config =
        pebrel_terminal::term::Config { conpty_resize: transport::CONPTY, ..Default::default() };
    let term = Arc::new(FairMutex::new(Term::new(config.clone(), &size, VoidListener)));
    let attachment = Arc::new(Attachment::default());
    let input =
        connect(size, options, &config, term.clone(), VoidListener, attachment.clone(), None)
            .unwrap();
    (term, attachment, input)
}

fn group_client(root: &Path, stage: &str) {
    let fresh = stage == "owner";
    let ids = (PANE + u64::from(stage == "finish"))..(PANE + 4);
    if !fresh {
        assert_eq!(recoverable_ids(), ids.clone().collect::<Vec<_>>());
    }
    // Start every connection before waiting on any one of them.
    let clients: Vec<_> = ids
        .map(|id| {
            let cwd = root.join(id.to_string());
            (id, open_pane(cwd, id, fresh))
        })
        .collect();
    for (id, (term, attachment, input)) in &clients {
        let cwd = root.join(id.to_string());
        let pid =
            wait_for("group shell PID", || NonZeroU32::new(attachment.pid.load(Ordering::Acquire)));
        let marker = format!("{pid}:{}", identity(*id).unwrap());
        let contains = |text: &str| {
            let term = term.lock();
            term.bounds_to_string(
                Point::new(term.topmost_line(), Column(0)),
                Point::new(term.bottommost_line(), term.last_column()),
            )
            .contains(text)
        };
        if fresh {
            wait_for("initial group output", || contains("before-crash").then_some(()));
            fs::write(cwd.join("identity"), marker).unwrap();
        } else {
            assert_eq!(fs::read_to_string(cwd.join("identity")).unwrap(), marker);
            wait_for("group detached output", || contains("detached-output").then_some(()));
            assert!(contains("before-crash"));
            assert!(term.lock().history_size() > 0);
            let reply = format!("reply-{id}");
            if stage == "restart" {
                input.notify(format!("{id}\r").into_bytes());
                wait_for("individual shell input", || contains(&reply).then_some(()));
            } else {
                assert!(contains(&reply));
            }
        }
    }
    if fresh {
        fs::write(root.join("ready"), "ok").unwrap();
        wait_for::<()>("group controller crash", || None);
    }
    let mut remaining = clients.into_iter();
    if stage == "restart" {
        // Close one tab, then install an update with its three siblings alive.
        let (_, (_, _, first)) = remaining.next().unwrap();
        first.0.send(Msg::Shutdown).unwrap();
        detach_for_update();
    }
    for (_, (_, _, input)) in remaining {
        input.0.send(Msg::Shutdown).unwrap();
    }
    drain();
}

#[test]
fn four_tasks_survive_controller_death_and_only_explicitly_closed_panes_retire() {
    let profile = transport::test_profile();
    let root = profile.path();
    let panes: Vec<_> = (PANE..PANE + 4).map(|id| root.join(id.to_string())).collect();
    for cwd in &panes {
        fs::create_dir(cwd).unwrap();
        fs::write(cwd.join("work.sh"), SHELL).unwrap();
        fs::write(cwd.join("work.cmd"), CMD.replace('\n', "\r\n")).unwrap();
    }
    let mut host = Process::start(root, "host");
    wait_for("group host", || transport::discover(root).unwrap().pop());
    let mut owner = Process::start(root, "group-owner");
    wait_for("all four panes ready", || {
        assert!(owner.0.try_wait().unwrap().is_none());
        root.join("ready").is_file().then_some(())
    });
    owner.0.kill().unwrap();
    assert!(!owner.0.wait().unwrap().success());
    for cwd in &panes {
        fs::write(cwd.join("release"), "ok").unwrap();
    }
    wait_for("all four workloads without UI", || {
        panes.iter().all(|cwd| cwd.join("progress").is_file()).then_some(())
    });
    Process::start(root, "group-restart").success();
    wait_for("one explicit close", || (inventory_at(root).unwrap().0.len() == 3).then_some(()));
    Process::start(root, "group-finish").success();
    wait_for("last three closes", || inventory_at(root).unwrap().0.is_empty().then_some(()));
    host.success();
    assert!(transport::discover(root).unwrap().is_empty());
}

fn start_owner(root: &Path) -> (Process, Process) {
    fs::write(root.join("work.sh"), SHELL).unwrap();
    fs::write(root.join("work.cmd"), CMD.replace('\n', "\r\n")).unwrap();
    let mut host = Process::start(root, "host");
    wait_for("host publication", || {
        assert!(host.0.try_wait().unwrap().is_none(), "host died during startup");
        transport::discover(root).unwrap().pop()
    });
    let mut owner = Process::start(root, "owner");
    wait_for("owner ready", || {
        assert!(owner.0.try_wait().unwrap().is_none(), "owner exited before test");
        root.join("ready").is_file().then_some(())
    });
    (host, owner)
}

#[test]
fn killed_controller_and_update_keep_one_interactive_pty_until_close() {
    let root = transport::test_profile();
    let root = root.path();
    let (mut host, mut owner) = start_owner(root);
    owner.0.kill().unwrap();
    assert!(!owner.0.wait().unwrap().success());
    fs::write(root.join("release"), "ok").unwrap();
    wait_for("detached work", || {
        (fs::read_to_string(root.join("progress")).ok()?.trim() == "finished").then_some(())
    });
    Process::start(root, "update").success();
    Process::start(root, "close").success();
    wait_for("explicit retirement", || inventory_at(root).unwrap().0.is_empty().then_some(()));
    // Let the real idle timer and hook shutdown run, rather than killing an
    // empty host and leaving a stale rendezvous or hook socket behind.
    host.success();
    assert!(transport::discover(root).unwrap().is_empty());
}

fn observe(root: &Path, mut frame: impl FnMut(&TcpStream, &str)) -> io::Result<()> {
    let (endpoint, identity) = inventory_at(root)?.0.remove(&PANE).unwrap();
    let marker = fs::read_to_string(root.join("ready"))?;
    let socket = endpoint.connect()?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    send(
        &socket,
        &Request::Attach { id: PANE, identity: identity.clone(), observe: true, hooks: false },
    )?;
    let size = WindowSize { num_lines: 12, num_cols: 80, cell_width: 8, cell_height: 16 };
    let term = FairMutex::new(Term::new(Default::default(), &size, VoidListener));
    let attachment = Attachment::default();
    client::mirror(
        &socket,
        &term,
        &VoidListener,
        &attachment,
        None,
        None,
        true,
        || socket.set_read_timeout(Some(Duration::from_secs(20))),
        || {
            let pid = attachment.pid.load(Ordering::Acquire);
            assert_eq!(marker, format!("{pid}:{identity}"));
            let term = term.lock();
            let screen = term.bounds_to_string(
                Point::new(term.topmost_line(), Column(0)),
                Point::new(term.bottommost_line(), term.last_column()),
            );
            drop(term);
            frame(&socket, &screen);
            Ok(true)
        },
    )
}

fn assert_observer_input_rejected(root: &Path) {
    use io::ErrorKind::{ConnectionAborted, ConnectionReset, UnexpectedEof};

    // The host disconnects a writing observer, so probe with a separate peer.
    let mut input = Vec::new();
    send(&mut input, &protocol::Input::Bytes(None)).unwrap();
    protocol::write_block(&mut input, b"observer\r", protocol::CHUNK).unwrap();
    let mut sent = false;
    let error = observe(root, |mut socket, _| {
        if !sent {
            socket.write_all(&input).unwrap();
            sent = true;
        }
    })
    .unwrap_err();
    assert!(sent);
    assert!(matches!(error.kind(), UnexpectedEof | ConnectionReset | ConnectionAborted), "{error}");
}

#[test]
fn read_only_observer_follows_same_pty_through_controller_death_reattach_and_close() {
    enum Awaiting {
        Snapshot,
        DetachedOutput,
        Reply,
        Exit,
    }
    let profile = transport::test_profile();
    let root = profile.path();
    let (mut host, mut owner) = start_owner(root);
    let mut awaiting = Awaiting::Snapshot;
    observe(root, |_, screen| {
        assert!(!screen.contains("reply-observer"));
        match awaiting {
            Awaiting::Snapshot => {
                assert!(screen.contains("before-crash"));
                owner.0.kill().unwrap();
                assert!(!owner.0.wait().unwrap().success());
                fs::write(root.join("release"), "ok").unwrap();
                awaiting = Awaiting::DetachedOutput;
            },
            Awaiting::DetachedOutput if screen.contains("detached-output") => {
                wait_for("work completed", || root.join("progress").is_file().then_some(()));
                assert_observer_input_rejected(root);
                Process::start(root, "update").success();
                awaiting = Awaiting::Reply;
            },
            Awaiting::Reply if screen.contains("reply-still-running") => {
                Process::start(root, "close").success();
                awaiting = Awaiting::Exit;
            },
            _ => (),
        }
    })
    .unwrap();
    assert!(matches!(awaiting, Awaiting::Exit), "observer exited before explicit close");
    wait_for("observed pane retirement", || inventory_at(root).unwrap().0.is_empty().then_some(()));
    host.success();
    assert!(transport::discover(root).unwrap().is_empty());
}
