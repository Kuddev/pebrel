//! Real GPUI workspace/event routing with an owned in-memory SFTP peer. No SSH
//! authentication, user configuration writes or host filesystem cwd lookups.

use super::*;
use crate::gpui_shell::terminal::view::{TerminalLaunch, TerminalView};
use gpui::{Entity, TestAppContext, VisualTestContext};
use gpui_component::Root;
use pebrel_terminal::event::Event;
use russh_sftp::protocol::{Attrs, File, FileAttributes, Handle, Name, Status, StatusCode};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::sync::Mutex;
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::{Duration, Instant};

thread_local! {
    static PUMP_ENABLED: Cell<bool> = const { Cell::new(false) };
    static NETWORK_WAITERS: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
}

// A real Tokio peer must not wake GPUI's deterministic test scheduler from its
// worker thread. Poll the result on the test thread; the I/O and cancellation
// future are still the same production remote_call path.
pub(super) struct NetworkPump;

impl NetworkPump {
    fn new() -> Self {
        PUMP_ENABLED.set(true);
        Self
    }

    pub(super) fn enabled() -> bool {
        PUMP_ENABLED.get()
    }

    pub(super) async fn receive<T>(mut receiver: tokio::sync::oneshot::Receiver<T>) -> Option<T> {
        std::future::poll_fn(|cx| {
            let mut io_context = TaskContext::from_waker(Waker::noop());
            match std::pin::Pin::new(&mut receiver).poll(&mut io_context) {
                Poll::Ready(value) => Poll::Ready(value.ok()),
                Poll::Pending => {
                    NETWORK_WAITERS.with_borrow_mut(|waiters| {
                        if !waiters.iter().any(|waker| waker.will_wake(cx.waker())) {
                            waiters.push(cx.waker().clone());
                        }
                    });
                    Poll::Pending
                },
            }
        })
        .await
    }

    fn tick() {
        NETWORK_WAITERS
            .with_borrow_mut(|waiters| std::mem::take(waiters))
            .into_iter()
            .for_each(Waker::wake);
    }
}

impl Drop for NetworkPump {
    fn drop(&mut self) {
        PUMP_ENABLED.set(false);
        NETWORK_WAITERS.with_borrow_mut(Vec::clear);
    }
}

#[derive(Default)]
struct Store {
    requested: Vec<String>,
    gates: HashMap<String, Arc<tokio::sync::Semaphore>>,
    denied_once: HashSet<String>,
    missing: HashSet<String>,
    extra_files: Vec<String>,
    kinds: HashMap<String, SftpEntryKind>,
    remove_requests: Vec<String>,
    rmdir_requests: Vec<String>,
    removed: HashSet<String>,
    remove_denied: HashSet<String>,
}

impl Store {
    fn attrs(&self, path: &str) -> FileAttributes {
        let mut attrs = FileAttributes::empty();
        match self.kinds.get(path).copied().unwrap_or(SftpEntryKind::File) {
            SftpEntryKind::File => attrs.set_regular(true),
            SftpEntryKind::Directory => attrs.set_dir(true),
            SftpEntryKind::Symlink => attrs.set_symlink(true),
        }
        attrs
    }
}

struct Peer {
    store: Arc<Mutex<Store>>,
    listed: HashSet<String>,
}

impl russh_sftp::server::Handler for Peer {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, StatusCode> {
        let gate = {
            let mut store = self.store.lock().unwrap();
            store.requested.push(path.clone());
            if store.denied_once.remove(&path) {
                return Err(StatusCode::PermissionDenied);
            }
            if store.missing.contains(&path) {
                return Err(StatusCode::NoSuchFile);
            }
            store.gates.get(&path).cloned()
        };
        if let Some(gate) = gate {
            gate.acquire().await.map_err(|_| StatusCode::Failure)?.forget();
        }
        Ok(Handle { id, handle: format!("{id}:{path}") })
    }

    async fn readdir(&mut self, id: u32, handle: String) -> Result<Name, StatusCode> {
        if !self.listed.insert(handle.clone()) {
            return Err(StatusCode::Eof);
        }
        let (_, directory) = handle.split_once(':').expect("owned directory handle");
        let store = self.store.lock().unwrap();
        let files = std::iter::once("listing.txt")
            .chain(store.extra_files.iter().map(String::as_str))
            .filter_map(|name| {
                let path = format!("{}/{name}", directory.trim_end_matches('/'));
                (!store.removed.contains(&path)).then(|| File::new(name, store.attrs(&path)))
            })
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(StatusCode::Eof);
        }
        Ok(Name { id, files })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        let store = self.store.lock().unwrap();
        if store.removed.contains(&path) {
            return Err(StatusCode::NoSuchFile);
        }
        Ok(Attrs { id, attrs: store.attrs(&path) })
    }

    async fn remove(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        let mut store = self.store.lock().unwrap();
        store.remove_requests.push(path.clone());
        if store.remove_denied.contains(&path) || store.attrs(&path).is_dir() {
            return Err(StatusCode::PermissionDenied);
        }
        store.removed.insert(path);
        Ok(Status {
            id,
            status_code: StatusCode::Ok,
            error_message: String::new(),
            language_tag: String::new(),
        })
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        let mut store = self.store.lock().unwrap();
        store.rmdir_requests.push(path.clone());
        if store.remove_denied.contains(&path) || !store.attrs(&path).is_dir() {
            return Err(StatusCode::PermissionDenied);
        }
        store.removed.insert(path);
        Ok(Status {
            id,
            status_code: StatusCode::Ok,
            error_message: String::new(),
            language_tag: String::new(),
        })
    }

    async fn close(&mut self, id: u32, handle: String) -> Result<Status, StatusCode> {
        self.listed.remove(&handle);
        Ok(Status {
            id,
            status_code: StatusCode::Ok,
            error_message: String::new(),
            language_tag: String::new(),
        })
    }
}

fn browser_session(destination: &str) -> (SftpBrowseSession, Arc<Mutex<Store>>) {
    let store = Arc::new(Mutex::new(Store::default()));
    (browser_session_with_store(destination, store.clone()), store)
}

fn browser_session_with_store(destination: &str, store: Arc<Mutex<Store>>) -> SftpBrowseSession {
    let sessions = crate::ssh_session::runtime().unwrap().block_on(async move {
        let mut sessions = Vec::new();
        // Only owned peers may be used after a listing retires its subsystem.
        for _ in 0..4 {
            let (client, server) = tokio::io::duplex(16 * 1024);
            tokio::spawn(russh_sftp::server::run(
                server,
                Peer { store: store.clone(), listed: HashSet::new() },
            ));
            sessions.push(
                russh_sftp::client::SftpSession::new_with_config(
                    client,
                    crate::ssh_sftp::limits::session_config(),
                )
                .await
                .unwrap(),
            );
        }
        sessions
    });
    SftpBrowseSession::from_test_sessions(destination.into(), sessions)
}

struct Fixture {
    _network_pump: NetworkPump,
    workspace: Entity<NebulaWorkspace>,
    window: VisualTestContext,
    terminals: Vec<Entity<TerminalView>>,
    stores: Vec<Arc<Mutex<Store>>>,
    _inputs: Vec<std::sync::mpsc::Receiver<pebrel_terminal::event_loop::Msg>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for store in &self.stores {
            for gate in store.lock().unwrap().gates.values() {
                gate.close();
            }
        }
    }
}

fn reconnect(fixture: &mut Fixture, index: usize) {
    // 取消会回收真实子通道；重连也必须使用隔离协议端点，不触及用户 SSH 凭据。
    let session =
        browser_session_with_store("fixture@same-host.invalid", fixture.stores[index].clone());
    let pane = fixture.terminals[index].read_with(&fixture.window, |view, _| view.pane_id);
    fixture.workspace.update(&mut fixture.window, |workspace, _| {
        workspace.remote_browser.browse_sessions.insert(pane, session);
    });
}

fn open(cx: &mut TestAppContext) -> Fixture {
    let network_pump = NetworkPump::new();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::init(cx, Default::default());
        super::super::windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
        cx.set_reduce_motion(true);
    });
    let mut result = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                crate::runtime_api::RuntimeHub::new(),
                super::super::windowing::WorkspaceStartup::Empty,
                super::super::windowing::WindowRole::Regular,
                cx,
            )
        });
        let mut terminals = Vec::new();
        let mut stores = Vec::new();
        let mut inputs = Vec::new();
        workspace.update(cx, |workspace, cx| {
            for cwd in ["/srv/Alpha 中", "/srv/Beta"] {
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
                let destination = "fixture@same-host.invalid";
                inputs.push(pane.view.update(cx, |view, cx| {
                    let input = view.install_remote_files_test_session(destination, cx);
                    view.remote_files_test_event(Event::CwdReport(cwd.into()), cx);
                    input
                }));
                let (session, store) = browser_session(destination);
                workspace.remote_browser.browse_sessions.insert(pane.id, session);
                stores.push(store);
                terminals.push(pane.view.clone());
                let focused = pane.id;
                workspace.tabs.push(super::super::WorkspaceTab::Terminal {
                    panes: vec![pane],
                    tree: pebrel_split::SplitTree::Leaf(focused),
                    focused,
                    zoomed: false,
                    broadcast: false,
                });
            }
            workspace.details_panel.section = None;
            workspace.side_panel.open = true;
            workspace.side_panel.view = crate::display::side_panel::PanelView::Files;
            workspace.sync_side_panel_to_active(false, cx);
            cx.notify();
        });
        result = Some((workspace.clone(), terminals, stores, inputs));
        Root::new(workspace, window, cx)
    });
    let (workspace, terminals, stores, inputs) = result.unwrap();
    Fixture {
        _network_pump: network_pump,
        workspace,
        window: window.clone(),
        terminals,
        stores,
        _inputs: inputs,
    }
}

fn wait(fixture: &mut Fixture, condition: impl Fn(&Fixture) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        NetworkPump::tick();
        fixture.window.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        fixture.window.run_until_parked();
        if condition(fixture) {
            return;
        }
        assert!(Instant::now() < deadline, "remote browser regression timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn listed(fixture: &mut Fixture, path: &str) {
    wait(fixture, |fixture| {
        fixture.workspace.read_with(&fixture.window, |workspace, _| {
            !workspace.remote_browser.loading && workspace.remote_browser.path == path
        })
    });
    fixture.workspace.read_with(&fixture.window, |workspace, _| {
        let expected = format!("{path}/listing.txt");
        assert!(workspace.remote_browser.entries.iter().any(|entry| entry.path == expected));
        assert!(workspace.remote_browser.error.is_none());
    });
}

fn report(fixture: &mut Fixture, terminal: usize, event: Event) {
    fixture.terminals[terminal].update(&mut fixture.window, |view, cx| {
        view.remote_files_test_event(event, cx);
    });
    fixture.window.run_until_parked();
}

fn focus(fixture: &mut Fixture, tab: usize) {
    fixture.workspace.update(&mut fixture.window, |workspace, cx| {
        workspace.active = tab;
        workspace.sync_side_panel_to_active(true, cx);
        cx.notify();
    });
    fixture.window.run_until_parked();
}

fn click(fixture: &mut Fixture, id: &'static str) {
    let bounds = fixture.window.debug_bounds(id).expect("remote toolbar button bounds");
    fixture.window.simulate_click(bounds.center(), gpui::Modifiers::default());
}

fn select_remote_rows(fixture: &mut Fixture) {
    fixture.window.update(|window, cx| {
        let focus = fixture.workspace.read(cx).remote_browser.focus_handle.clone().unwrap();
        focus.focus(window, cx);
    });
    fixture.window.simulate_keystrokes("ctrl-a");
}

#[gpui::test]
fn remote_copy_path_uses_the_clicked_row_and_preserves_the_transfer_clipboard(
    cx: &mut TestAppContext,
) {
    let mut fixture = open(cx);
    let directory = "/srv/Alpha 中";
    listed(&mut fixture, directory);
    select_remote_rows(&mut fixture);
    fixture.window.simulate_keystrokes("ctrl-c");
    fixture.window.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("unchanged".into()));
    });

    let folder = "/srv/Alpha 中/data set";
    {
        let mut store = fixture.stores[0].lock().unwrap();
        store.extra_files.push("data set".into());
        store.kinds.insert(folder.into(), SftpEntryKind::Directory);
    }
    click(&mut fixture, "remote-files-refresh");
    listed(&mut fixture, directory);
    let window = &mut fixture.window;
    let file = "/srv/Alpha 中/listing.txt";
    for (selector, keys, expected) in [
        ("remote-row-/srv/Alpha 中/data set", "escape", "unchanged"),
        ("remote-row-/srv/Alpha 中/data set", "down enter", folder),
        ("remote-row-/srv/Alpha 中/listing.txt", "down enter", file),
    ] {
        let row = window.debug_bounds(selector).unwrap().center();
        window.simulate_mouse_down(row, MouseButton::Right, gpui::Modifiers::default());
        window.simulate_mouse_up(row, MouseButton::Right, gpui::Modifiers::default());
        window.simulate_keystrokes(keys);
        assert_eq!(window.read_from_clipboard().unwrap().text().as_deref(), Some(expected));
    }
    fixture.workspace.read_with(window, |workspace, _| {
        let browser = &workspace.remote_browser;
        assert!(browser.context_menu.is_none());
        assert!(browser.rename.is_none());
        assert_eq!(browser.clipboard.as_ref().unwrap().entries[0].path, file);
    });
}

#[gpui::test]
fn remote_delete_cancel_and_confirm_use_the_selection(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    let path = "/srv/Alpha 中";
    listed(&mut fixture, path);
    select_remote_rows(&mut fixture);
    wait(&mut fixture, |f| {
        f.window.clone().debug_bounds("remote-files-delete-selection").is_some()
    });
    click(&mut fixture, "remote-files-delete-selection");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-cancel").is_some());
    assert!(fixture.stores[0].lock().unwrap().remove_requests.is_empty());
    click(&mut fixture, "confirm-dialog-cancel");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-cancel").is_none());
    assert!(fixture.stores[0].lock().unwrap().remove_requests.is_empty());

    select_remote_rows(&mut fixture);
    fixture.window.simulate_keystrokes("delete");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-ok").is_some());
    click(&mut fixture, "confirm-dialog-ok");
    wait(&mut fixture, |f| {
        f.workspace.read_with(&f.window, |workspace, _| {
            workspace.remote_browser.path == path
                && workspace.remote_browser.entries.is_empty()
                && !workspace.remote_browser.loading
        })
    });
    assert_eq!(fixture.stores[0].lock().unwrap().remove_requests, [format!("{path}/listing.txt")]);
}

#[gpui::test]
fn remote_delete_relists_after_partial_failure(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    let path = "/srv/partial";
    let refused = format!("{path}/refused.txt");
    {
        let mut store = fixture.stores[0].lock().unwrap();
        store.extra_files.push("refused.txt".into());
        store.remove_denied.insert(refused.clone());
    }
    report(&mut fixture, 0, Event::CwdReport(path.into()));
    listed(&mut fixture, path);
    select_remote_rows(&mut fixture);
    fixture.window.simulate_keystrokes("delete");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-ok").is_some());
    click(&mut fixture, "confirm-dialog-ok");
    wait(&mut fixture, |f| {
        f.workspace.read_with(&f.window, |workspace, _| {
            workspace.remote_browser.entries.len() == 1
                && workspace.remote_browser.entries[0].path == refused
                && !workspace.remote_browser.loading
        })
    });
    assert_eq!(
        fixture.stores[0].lock().unwrap().remove_requests,
        [format!("{path}/listing.txt"), refused]
    );
}

#[gpui::test]
fn remote_delete_uses_remove_for_links_and_rmdir_for_folders(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    let path = "/srv/entry-types";
    let folder = format!("{path}/empty");
    let link = format!("{path}/link-to-directory");
    {
        let mut store = fixture.stores[0].lock().unwrap();
        store.extra_files.extend(["empty".into(), "link-to-directory".into()]);
        store.kinds.insert(folder.clone(), SftpEntryKind::Directory);
        store.kinds.insert(link.clone(), SftpEntryKind::Symlink);
    }
    report(&mut fixture, 0, Event::CwdReport(path.into()));
    listed(&mut fixture, path);
    select_remote_rows(&mut fixture);
    fixture.window.simulate_keystrokes("delete");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-ok").is_some());
    click(&mut fixture, "confirm-dialog-ok");
    wait(&mut fixture, |f| {
        f.workspace.read_with(&f.window, |workspace, _| {
            workspace.remote_browser.entries.is_empty() && !workspace.remote_browser.loading
        })
    });
    let store = fixture.stores[0].lock().unwrap();
    assert_eq!(store.rmdir_requests, [folder]);
    assert_eq!(
        store.remove_requests.iter().collect::<HashSet<_>>(),
        [&link, &format!("{path}/listing.txt")].into_iter().collect(),
    );
    assert_eq!(store.remove_requests.len(), 2);
}

#[gpui::test]
fn remote_delete_confirmation_expires_when_the_directory_changes(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    select_remote_rows(&mut fixture);
    fixture.window.simulate_keystrokes("delete");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-ok").is_some());
    report(&mut fixture, 0, Event::CwdReport("/srv/new-directory".into()));
    listed(&mut fixture, "/srv/new-directory");
    click(&mut fixture, "confirm-dialog-ok");
    wait(&mut fixture, |f| f.window.clone().debug_bounds("confirm-dialog-ok").is_none());
    assert!(fixture.stores[0].lock().unwrap().remove_requests.is_empty());
}

#[gpui::test]
fn opening_remote_files_and_shell_cwd_events_use_the_focused_pane(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    assert_eq!(fixture.stores[0].lock().unwrap().requested, ["/srv/Alpha 中"]);
    report(&mut fixture, 0, Event::CwdReport("/srv/next folder".into()));
    listed(&mut fixture, "/srv/next folder");
    report(&mut fixture, 0, Event::Title("NEBULA|/srv/title path|main|".into()));
    listed(&mut fixture, "/srv/title path");
    fixture.workspace.read_with(&fixture.window, |workspace, _| {
        assert!(workspace.side_panel.root().is_none(), "remote cwd must not become a host root");
    });
}

#[gpui::test]
fn same_host_panes_keep_snapshots_and_background_cwd_until_focused(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    focus(&mut fixture, 1);
    listed(&mut fixture, "/srv/Beta");
    report(&mut fixture, 0, Event::CwdReport("/srv/background".into()));
    listed(&mut fixture, "/srv/Beta");
    assert_eq!(fixture.stores[0].lock().unwrap().requested, ["/srv/Alpha 中"]);
    focus(&mut fixture, 0);
    listed(&mut fixture, "/srv/background");
    focus(&mut fixture, 1);
    listed(&mut fixture, "/srv/Beta");
    assert_eq!(fixture.stores[1].lock().unwrap().requested, ["/srv/Beta"]);
}

#[gpui::test]
fn manual_browsing_survives_same_cwd_polls_but_follows_a_real_shell_change(
    cx: &mut TestAppContext,
) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    fixture.workspace.update(&mut fixture.window, |workspace, cx| {
        workspace.navigate_remote("/manual".into(), cx);
    });
    listed(&mut fixture, "/manual");
    for _ in 0..3 {
        report(&mut fixture, 0, Event::Title("NEBULA|/srv/Alpha 中|different branch|".into()));
        fixture.workspace.update(&mut fixture.window, |workspace, cx| {
            assert!(!workspace.sync_side_panel_to_active(false, cx));
        });
    }
    listed(&mut fixture, "/manual");
    assert_eq!(fixture.stores[0].lock().unwrap().requested.len(), 2);
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    fixture.stores[0].lock().unwrap().gates.insert("/manual/child".into(), gate.clone());
    fixture.workspace.update(&mut fixture.window, |workspace, cx| {
        workspace.navigate_remote("/manual/child".into(), cx);
    });
    wait(&mut fixture, |fixture| {
        fixture.stores[0].lock().unwrap().requested.contains(&"/manual/child".into())
    });
    focus(&mut fixture, 1);
    listed(&mut fixture, "/srv/Beta");
    gate.add_permits(1);
    focus(&mut fixture, 0);
    listed(&mut fixture, "/manual");
    assert_eq!(fixture.stores[0].lock().unwrap().requested.len(), 3);
    reconnect(&mut fixture, 0);
    report(&mut fixture, 0, Event::CwdReport("/srv/moved".into()));
    listed(&mut fixture, "/srv/moved");
}

#[gpui::test]
fn pending_listings_cannot_overwrite_newer_cwd_or_another_pane(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    fixture.stores[0].lock().unwrap().gates.insert("/slow".into(), gate.clone());
    report(&mut fixture, 0, Event::CwdReport("/slow".into()));
    wait(&mut fixture, |fixture| {
        fixture.stores[0].lock().unwrap().requested.contains(&"/slow".into())
    });
    reconnect(&mut fixture, 0);
    report(&mut fixture, 0, Event::CwdReport("/newest".into()));
    fixture.workspace.update(&mut fixture.window, |workspace, cx| {
        let generation = workspace.remote_browser.generation;
        for _ in 0..3 {
            workspace.sync_side_panel_to_active(false, cx);
        }
        assert_eq!(
            workspace.remote_browser.generation, generation,
            "polls must not restart a pending listing"
        );
    });
    gate.add_permits(1);
    listed(&mut fixture, "/newest");

    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    fixture.stores[0].lock().unwrap().gates.insert("/old-pane".into(), gate.clone());
    report(&mut fixture, 0, Event::CwdReport("/old-pane".into()));
    wait(&mut fixture, |fixture| {
        fixture.stores[0].lock().unwrap().requested.contains(&"/old-pane".into())
    });
    focus(&mut fixture, 1);
    listed(&mut fixture, "/srv/Beta");
    gate.add_permits(1);
    fixture.window.run_until_parked();
    listed(&mut fixture, "/srv/Beta");
    fixture.stores[0].lock().unwrap().gates.remove("/old-pane");
    reconnect(&mut fixture, 0);
    focus(&mut fixture, 0);
    listed(&mut fixture, "/old-pane");
}

#[gpui::test]
fn failed_follow_keeps_the_old_listing_and_refresh_retries_the_failed_target(
    cx: &mut TestAppContext,
) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    fixture.stores[0].lock().unwrap().denied_once.insert("/denied".into());
    report(&mut fixture, 0, Event::CwdReport("/denied".into()));
    wait(&mut fixture, |fixture| {
        fixture.workspace.read_with(&fixture.window, |workspace, _| {
            !workspace.remote_browser.loading && workspace.remote_browser.error.is_some()
        })
    });
    fixture.workspace.read_with(&fixture.window, |workspace, _| {
        assert_eq!(workspace.remote_browser.path, "/srv/Alpha 中");
        assert_eq!(workspace.remote_browser.retry_path.as_deref(), Some("/denied"));
    });
    report(&mut fixture, 0, Event::Title("NEBULA|/denied|main|".into()));
    assert_eq!(
        fixture.stores[0].lock().unwrap().requested.len(),
        2,
        "failed follow must not retry on every prompt"
    );

    click(&mut fixture, "remote-files-refresh");
    listed(&mut fixture, "/denied");
    assert_eq!(
        fixture.stores[0].lock().unwrap().requested,
        ["/srv/Alpha 中", "/denied", "/denied"]
    );
}

#[gpui::test]
fn refresh_of_deleted_directory_recovers_to_the_nearest_existing_ancestor(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    let child = "/srv/Alpha 中/child";
    listed(&mut fixture, "/srv/Alpha 中");
    report(&mut fixture, 0, Event::CwdReport(child.into()));
    listed(&mut fixture, child);
    fixture.stores[0].lock().unwrap().missing.extend([child.into(), "/srv/Alpha 中".into()]);
    click(&mut fixture, "remote-files-refresh");
    listed(&mut fixture, "/srv");
    assert_eq!(
        fixture.stores[0].lock().unwrap().requested,
        ["/srv/Alpha 中", child, child, "/srv/Alpha 中", "/srv"]
    );
    report(&mut fixture, 0, Event::CwdReport(child.into()));
    listed(&mut fixture, "/srv");
    assert_eq!(fixture.stores[0].lock().unwrap().requested.len(), 5);
}

#[gpui::test]
fn parent_button_works_after_the_first_listing_reports_a_deleted_directory(
    cx: &mut TestAppContext,
) {
    let mut fixture = open(cx);
    listed(&mut fixture, "/srv/Alpha 中");
    fixture.stores[1].lock().unwrap().missing.insert("/srv/Beta".into());
    focus(&mut fixture, 1);
    wait(&mut fixture, |fixture| {
        fixture.workspace.read_with(&fixture.window, |workspace, _| {
            !workspace.remote_browser.loading && workspace.remote_browser.error.is_some()
        })
    });
    fixture.workspace.read_with(&fixture.window, |workspace, _| {
        assert!(workspace.remote_browser.path.is_empty());
        assert_eq!(workspace.remote_browser.retry_path.as_deref(), Some("/srv/Beta"));
    });
    click(&mut fixture, "remote-files-up");
    listed(&mut fixture, "/srv");
    assert_eq!(fixture.stores[1].lock().unwrap().requested, ["/srv/Beta", "/srv"]);
}

#[gpui::test]
fn refresh_keeps_the_visible_directory_when_sftp_denies_access(cx: &mut TestAppContext) {
    let mut fixture = open(cx);
    let path = "/srv/Alpha 中";
    listed(&mut fixture, path);
    fixture.stores[0].lock().unwrap().denied_once.insert(path.into());
    click(&mut fixture, "remote-files-refresh");
    wait(&mut fixture, |fixture| {
        fixture.workspace.read_with(&fixture.window, |workspace, _| {
            !workspace.remote_browser.loading && workspace.remote_browser.error.is_some()
        })
    });
    fixture.workspace.read_with(&fixture.window, |workspace, _| {
        assert_eq!(workspace.remote_browser.path, path);
        assert_eq!(workspace.remote_browser.retry_path.as_deref(), Some(path));
    });
    assert_eq!(fixture.stores[0].lock().unwrap().requested, [path, path]);
}
