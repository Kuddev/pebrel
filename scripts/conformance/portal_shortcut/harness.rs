#[path = "portal-source.rs"]
mod portal;
use portal::Portal;
use std::process::Command;
use std::time::{Duration, Instant};

fn registration(portal: &Portal) -> Result<Option<String>, String> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if let Some((_, result)) = portal.take_registration() {
            return result;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("registration timeout".into())
}

fn control(method: &str, args: &[String]) -> Result<String, String> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
        ])
        .arg(format!("org.pebrel.PortalProbe.{method}"))
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn burst(portal: &Portal, action: &str, count: usize) -> Result<(), String> {
    control("Burst", &[action.into(), count.to_string(), std::process::id().to_string()])?;
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut received = Vec::new();
    while Instant::now() < deadline {
        while let Some(token) = portal.take_pressed() {
            received.push(token);
        }
        if received.len() >= count {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(30));
    while let Some(token) = portal.take_pressed() {
        received.push(token);
    }
    let expected: Vec<_> = (0..count).map(|i| Some(format!("{action}-{i}"))).collect();
    if received != expected {
        return Err(format!(
            "ordered {action} presses: expected {expected:?}, received {received:?}"
        ));
    }
    Ok(())
}

fn exercise() -> Result<(), String> {
    let window =
        Portal::start("ctrl+alt+p".into(), "window-toggle", "Window").map_err(|e| e.to_string())?;
    let quick =
        Portal::start("ctrl+`".into(), "quick-terminal", "Quick").map_err(|e| e.to_string())?;
    assert_eq!(registration(&window)?, Some("Desktop CTRL+ALT+P".into()));
    assert_eq!(registration(&quick)?, Some("Desktop CTRL+grave".into()));
    for _ in 0..30 {
        burst(&window, "window-toggle", 8)?;
        if quick.take_pressed().is_some() {
            return Err("window events reached quick terminal".into());
        }
    }
    burst(&quick, "quick-terminal", 4)?;
    if window.take_pressed().is_some() {
        return Err("quick events reached window toggle".into());
    }

    let unassigned = Portal::start("ctrl+alt+q".into(), "window-toggle", "Window").unwrap();
    let error = registration(&unassigned).unwrap_err();
    if !error.contains("did not assign") {
        return Err(error);
    }
    drop(unassigned);
    burst(&window, "window-toggle", 2)?;

    let denied = Portal::start("ctrl+alt+x".into(), "window-toggle", "Window").unwrap();
    if registration(&denied).is_ok() {
        return Err("denied registration succeeded".into());
    }
    drop(denied);
    burst(&window, "window-toggle", 2)?;

    let pending = Portal::start("ctrl+alt+z".into(), "window-toggle", "Window").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if control("CountSessions", &[])?.contains("uint32 3") {
            break;
        }
        if Instant::now() >= deadline {
            return Err("pending session did not start".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    drop(pending);
    if started.elapsed() > Duration::from_secs(3) {
        return Err("cancellation did not finish".into());
    }
    if !control("CountSessions", &[])?.contains("uint32 2") {
        return Err("cancelled session remained registered".into());
    }
    burst(&window, "window-toggle", 2)?;

    let empty = Portal::start(String::new(), "window-toggle", "Window").unwrap();
    assert_eq!(registration(&empty)?, None);
    drop(empty);
    drop(quick);
    drop(window);
    if !control("CountSessions", &[])?.contains("uint32 0") {
        return Err("closed sessions remained registered".into());
    }
    Ok(())
}

fn main() {
    match exercise() {
        Ok(()) => println!(
            "PORTAL_PASS ordered_bursts=30 held_repeat=ignored action_session_isolation=pass missing_binding=error rejection=error cancellation=closed final_sessions=0"
        ),
        Err(error) => {
            eprintln!("PORTAL_FAIL {error}");
            std::process::exit(1);
        },
    }
}
