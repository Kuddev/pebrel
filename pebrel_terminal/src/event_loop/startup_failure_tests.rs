use super::*;
use crate::term::{Config, test::TermSize};
use std::sync::Mutex;

#[derive(Clone, Default)]
struct Listener(Arc<Mutex<Vec<Event>>>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

struct RefusingPty {
    fail_initial: bool,
    deregistered: bool,
}

impl tty::EventedReadWrite for RefusingPty {
    type Reader = Self;
    type Writer = Self;

    unsafe fn register(&mut self, _: &Arc<Poller>, _: PollingEvent, _: PollMode) -> io::Result<()> {
        if self.fail_initial { Err(ErrorKind::OutOfMemory.into()) } else { Ok(()) }
    }

    fn reregister(&mut self, _: &Arc<Poller>, _: PollingEvent, _: PollMode) -> io::Result<()> {
        Err(ErrorKind::OutOfMemory.into())
    }

    fn deregister(&mut self, _: &Arc<Poller>) -> io::Result<()> {
        self.deregistered = true;
        Ok(())
    }

    fn reader(&mut self) -> &mut Self {
        self
    }
    fn writer(&mut self) -> &mut Self {
        self
    }
}

impl Read for RefusingPty {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }
}

impl Write for RefusingPty {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::WouldBlock.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl tty::EventedPty for RefusingPty {
    fn next_child_event(&mut self) -> Option<tty::ChildEvent> {
        None
    }
}

impl event::OnResize for RefusingPty {
    fn on_resize(&mut self, _: WindowSize) {}
}

fn setup(fail_initial: bool) -> (EventLoop<RefusingPty, Listener>, Listener) {
    let listener = Listener::default();
    let term = Term::new(Config::default(), &TermSize::new(20, 8), listener.clone());
    let pty = RefusingPty { fail_initial, deregistered: false };
    let controller =
        EventLoop::new(Arc::new(FairMutex::new(term)), listener.clone(), pty, false, false)
            .unwrap();
    (controller, listener)
}

#[test]
fn worker_refusal_returns_error_and_disconnects_the_sender() {
    let (controller, listener) = setup(false);
    let sender = controller.channel();
    thread::REFUSE_NEXT.set(Some("PTY reader"));
    let error = controller.try_spawn().expect_err("reader creation should fail");
    assert_eq!(error.kind(), ErrorKind::OutOfMemory);
    assert!(sender.send(Msg::Shutdown).is_err());
    assert!(listener.0.lock().unwrap().is_empty());
}

#[test]
fn poll_failures_notify_the_pane_once_and_release_registration() {
    for initial in [true, false] {
        let (controller, listener) = setup(initial);
        let sender = controller.channel();
        sender.send(Msg::Input(Cow::Borrowed(b"x"))).unwrap();
        let worker = controller.try_spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !worker.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if !worker.is_finished() {
            let _ = sender.send(Msg::Shutdown);
            panic!("reader stayed alive after registration failure");
        }
        let (controller, _) = worker.join().unwrap();
        assert!(controller.pty.deregistered);
        let events = listener.0.lock().unwrap();
        assert!(matches!(events.as_slice(), [Event::PtyFailure(_), Event::Exit, Event::Wakeup]));
    }
}
