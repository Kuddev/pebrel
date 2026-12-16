//! One process owns both global shortcuts and drains their native events once.
mod bindings;

use super::NebulaWorkspace;
use crate::platform::global_shortcut::parse;
use futures::channel::oneshot;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui::{App, Context, Global, Window};
use std::time::Duration;

#[cfg(windows)]
pub(super) use crate::platform::quick_window::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    QuickTerminal,
    WindowToggle,
}
impl Shortcut {
    fn index(self) -> usize {
        match self {
            Self::QuickTerminal => 0,
            Self::WindowToggle => 1,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::QuickTerminal => "quick_terminal_hotkey",
            Self::WindowToggle => "window_toggle_hotkey",
        }
    }
}
const ACTIONS: [Shortcut; 2] = [Shortcut::QuickTerminal, Shortcut::WindowToggle];
const POLL_INTERVAL: Duration = Duration::from_millis(16);

struct Pending {
    action: Shortcut,
    combo: String,
    reply: oneshot::Sender<Result<(), String>>,
    portal: crate::platform::global_shortcut::Portal,
}
type Capture = Box<dyn FnOnce(String, &mut App) -> bool>;
struct GlobalShortcuts {
    native: Option<GlobalHotKeyManager>,
    keys: [Option<HotKey>; 2],
    combos: [String; 2],
    requested: [String; 2],
    held: [bool; 2],
    ready: [bool; 2],
    desktop_triggers: [Option<String>; 2],
    pending: Option<Pending>,
    failure: Option<String>,
    capture: Option<Capture>,
    portals: Option<[crate::platform::global_shortcut::Portal; 2]>,
}
impl Global for GlobalShortcuts {}

fn configured() -> [String; 2] {
    let settings = pebrel_settings::RuntimeSettings::load();
    [settings.quick_terminal_hotkey, settings.window_toggle_hotkey]
}
fn save(action: Shortcut, combo: &str) -> Result<(), String> {
    pebrel_settings::persist_keys(&[(action.key(), combo.to_owned())])
        .map_err(|error| error.to_string())
}

impl NebulaWorkspace {
    pub(super) fn start_quick_terminal_hotkey(window: &Window, cx: &mut Context<Self>) {
        if cx.has_global::<GlobalShortcuts>() || crate::platform::startup::instance::is_private() {
            return;
        }
        let combos = configured();
        let mut state = GlobalShortcuts {
            native: None,
            keys: [None; 2],
            requested: combos.clone(),
            combos,
            held: [false; 2],
            ready: [false; 2],
            desktop_triggers: [None, None],
            pending: None,
            failure: None,
            capture: None,
            portals: None,
        };
        if crate::platform::global_shortcut::uses_portal(window) {
            let portals = (|| {
                Ok::<_, std::io::Error>([
                    crate::platform::global_shortcut::Portal::start(
                        state.combos[0].clone(),
                        "quick-terminal",
                        "Pebrel quick terminal",
                    )?,
                    crate::platform::global_shortcut::Portal::start(
                        state.combos[1].clone(),
                        "window-toggle",
                        "Show or hide Pebrel",
                    )?,
                ])
            })();
            match portals {
                Ok(portals) => state.portals = Some(portals),
                Err(error) => state.failure = Some(error.to_string()),
            }
        } else {
            initialize_native(&mut state);
        }
        cx.set_global(state);
        cx.spawn(async move |_, cx| {
            let mut ticks = 0u32;
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                ticks = ticks.wrapping_add(1);
                cx.update(|cx| {
                    if ticks % 125 == 0 {
                        resync(cx);
                    }
                    let events = drain(cx);
                    for (action, token) in events {
                        match action {
                            Shortcut::QuickTerminal => {
                                super::windowing::toggle_quick_terminal_window_with_token(
                                    cx,
                                    token.as_deref(),
                                )
                            },
                            Shortcut::WindowToggle => {
                                super::windowing::toggle_regular_window(cx, token.as_deref())
                            },
                        }
                    }
                    let failure = cx.global_mut::<GlobalShortcuts>().failure.take();
                    if let Some(error) = failure
                        && !super::windowing::report_global_shortcut_failure(&error, cx)
                    {
                        cx.global_mut::<GlobalShortcuts>().failure = Some(error);
                    }
                });
            }
        })
        .detach();
    }
}

fn initialize_native(state: &mut GlobalShortcuts) {
    match GlobalHotKeyManager::new() {
        Ok(manager) => {
            for action in ACTIONS {
                let index = action.index();
                match parse(&state.combos[index]).and_then(|key| {
                    if let Some(key) = key {
                        manager.register(key).map_err(|e| e.to_string())?;
                    }
                    Ok(key)
                }) {
                    Ok(key) => state.keys[index] = key,
                    Err(error) => state.failure = Some(error),
                }
            }
            state.native = Some(manager);
        },
        Err(error) => state.failure = Some(error.to_string()),
    }
}

/// UI changes commit only after native registration and settings persistence succeed.
pub(crate) fn change(
    action: Shortcut,
    combo: String,
    cx: &mut App,
) -> Result<oneshot::Receiver<Result<(), String>>, String> {
    if !cx.has_global::<GlobalShortcuts>() {
        return Err("Global shortcuts are unavailable in this instance".into());
    }
    let next = parse(&combo)?;
    let state = cx.global::<GlobalShortcuts>();
    if state.pending.is_some() {
        return Err("A desktop shortcut approval is already pending".into());
    }
    let index = action.index();
    if next.is_some() && parse(&state.combos[1 - index])? == next {
        return Err("This shortcut is already assigned to the other global action".into());
    }
    super::windowing::reveal_shortcut_hidden_windows(cx);
    let (reply, receive) = oneshot::channel();
    let state = cx.global_mut::<GlobalShortcuts>();
    if let Some(manager) = &state.native {
        let result = bindings::replace(manager, state.keys[index], next, |replacement| {
            save(action, if replacement { &combo } else { &state.combos[index] })
        });
        if result.is_ok() {
            state.keys[index] = next;
            state.combos[index] = combo.clone();
            state.requested[index] = combo;
            state.held[index] = false;
        }
        let _ = reply.send(result);
        return Ok(receive);
    }
    if state.portals.is_some() {
        if state.combos[index] == combo && state.ready[index] {
            let _ = reply.send(save(action, &combo));
        } else {
            let (id, description) = match action {
                Shortcut::QuickTerminal => ("quick-terminal", "Pebrel quick terminal"),
                Shortcut::WindowToggle => ("window-toggle", "Show or hide Pebrel"),
            };
            // Keep the accepted session alive until replacement approval and persistence.
            let portal =
                crate::platform::global_shortcut::Portal::start(combo.clone(), id, description)
                    .map_err(|error| error.to_string())?;
            state.pending = Some(Pending { action, combo, reply, portal });
        }
        return Ok(receive);
    }
    Err("The operating system did not provide a global shortcut backend".into())
}

fn resync(cx: &mut App) {
    let latest = configured();
    let state = cx.global::<GlobalShortcuts>();
    if state.pending.is_some() || state.requested == latest {
        return;
    }
    for action in ACTIONS {
        let index = action.index();
        if cx.global::<GlobalShortcuts>().requested[index] == latest[index] {
            continue;
        }
        // External edits use the same validated registration transaction.
        match change(action, latest[index].clone(), cx) {
            Ok(receive) => {
                cx.spawn(async move |cx| {
                    if let Ok(Err(error)) = receive.await {
                        cx.update(|cx| cx.global_mut::<GlobalShortcuts>().failure = Some(error));
                    }
                })
                .detach();
            },
            Err(error) => cx.global_mut::<GlobalShortcuts>().failure = Some(error),
        }
        cx.global_mut::<GlobalShortcuts>().requested[index] = latest[index].clone();
        if cx.global::<GlobalShortcuts>().pending.is_some() {
            // Leave the other edited key unacknowledged until this portal approval finishes.
            break;
        }
    }
}

pub(crate) fn desktop_trigger(action: Shortcut, cx: &App) -> Option<String> {
    cx.try_global::<GlobalShortcuts>()?.desktop_triggers[action.index()].clone()
}

/// The view owns capture validity; the service holds only its weak callback.
pub(crate) fn capture(callback: impl FnOnce(String, &mut App) -> bool + 'static, cx: &mut App) {
    if cx.has_global::<GlobalShortcuts>() {
        cx.global_mut::<GlobalShortcuts>().capture = Some(Box::new(callback));
    }
}

/// A registered native key is captured through its global event, once.
pub(crate) fn captures(combo: &str, cx: &App) -> bool {
    cx.try_global::<GlobalShortcuts>().is_some_and(|state| {
        state.capture.is_some()
            && parse(combo).ok().flatten().is_some_and(|key| state.keys.contains(&Some(key)))
    })
}

fn drain(cx: &mut App) -> Vec<(Shortcut, Option<String>)> {
    let state = cx.global_mut::<GlobalShortcuts>();
    let mut events = Vec::new();
    if state.native.is_some() {
        events.extend(
            dispatch_events(
                &state.keys,
                &mut state.held,
                GlobalHotKeyEvent::receiver().try_iter(),
                crate::platform::global_shortcut::NATIVE_PRESSES_ARE_DISTINCT,
            )
            .into_iter()
            .map(|action| (action, None)),
        );
    }
    let mut retired = Vec::new();
    {
        let result = state.pending.as_ref().and_then(|pending| {
            if pending.reply.is_canceled() {
                Some(Err("Shortcut editing was cancelled".into()))
            } else {
                pending.portal.take_registration().map(|(_, result)| result)
            }
        });
        if let Some(result) = result {
            let pending = state.pending.take().unwrap();
            let index = pending.action.index();
            let result = result.and_then(|trigger| {
                save(pending.action, &pending.combo)?;
                Ok(trigger)
            });
            if let Ok(trigger) = &result {
                state.desktop_triggers[index] = trigger.clone();
                state.combos[index] = pending.combo.clone();
                state.requested[index] = pending.combo;
                state.ready[index] = true;
                retired.push(std::mem::replace(
                    &mut state.portals.as_mut().unwrap()[index],
                    pending.portal,
                ));
            } else {
                retired.push(pending.portal);
            }
            let _ = pending.reply.send(result.map(|_| ()));
        }
        if let Some(portals) = &state.portals {
            for action in ACTIONS {
                let index = action.index();
                if let Some((_, result)) = portals[index].take_registration() {
                    state.ready[index] = result.is_ok();
                    match result {
                        Ok(trigger) => state.desktop_triggers[index] = trigger,
                        Err(error) => state.failure = Some(error),
                    }
                }
                while let Some(token) = portals[index].take_pressed() {
                    events.push((action, token));
                }
            }
        }
    }
    let captured = events.first().and_then(|(action, _)| {
        state.capture.take().map(|capture| (capture, state.combos[action.index()].clone()))
    });
    if !retired.is_empty() {
        // Session close/join may wait for D-Bus; never block a settings frame.
        cx.background_executor()
            .spawn(async move {
                drop(retired);
            })
            .detach();
    }
    if let Some((capture, combo)) = captured
        && capture(combo, cx)
    {
        events.clear();
    }
    events
}

fn dispatch_events(
    keys: &[Option<HotKey>; 2],
    held: &mut [bool; 2],
    events: impl Iterator<Item = GlobalHotKeyEvent>,
    native_presses_are_distinct: bool,
) -> Vec<Shortcut> {
    let mut actions = Vec::new();
    for event in events {
        for action in ACTIONS {
            let index = action.index();
            if keys[index].is_none_or(|key| key.id() != event.id) {
                continue;
            }
            match event.state {
                HotKeyState::Pressed if !held[index] || native_presses_are_distinct => {
                    held[index] = true;
                    actions.push(action);
                },
                HotKeyState::Released => held[index] = false,
                _ => {},
            }
        }
    }
    actions
}

#[cfg(test)]
mod event_tests {
    use super::*;
    #[test]
    fn one_receiver_routes_both_actions_and_preserves_distinct_presses() {
        let quick: HotKey = "ctrl+`".parse().unwrap();
        let toggle: HotKey = "ctrl+alt+p".parse().unwrap();
        let event = |key: HotKey, state| GlobalHotKeyEvent { id: key.id(), state };
        let mut held = [false; 2];
        let events = [
            event(toggle, HotKeyState::Pressed),
            event(toggle, HotKeyState::Pressed),
            event(quick, HotKeyState::Pressed),
            event(toggle, HotKeyState::Released),
            event(toggle, HotKeyState::Pressed),
        ];
        assert_eq!(
            dispatch_events(&[Some(quick), Some(toggle)], &mut held, events.into_iter(), false),
            [Shortcut::WindowToggle, Shortcut::QuickTerminal, Shortcut::WindowToggle]
        );
        assert_eq!(
            dispatch_events(
                &[None, Some(toggle)],
                &mut [false; 2],
                [event(toggle, HotKeyState::Pressed)].into_iter(),
                false,
            ),
            [Shortcut::WindowToggle]
        );
    }

    #[test]
    fn native_nonrepeating_presses_do_not_wait_for_delayed_key_up() {
        let toggle: HotKey = "ctrl+alt+p".parse().unwrap();
        let event = |state| GlobalHotKeyEvent { id: toggle.id(), state };
        let mut held = [false; 2];
        assert_eq!(
            dispatch_events(
                &[None, Some(toggle)],
                &mut held,
                [event(HotKeyState::Pressed), event(HotKeyState::Pressed)].into_iter(),
                true,
            ),
            [Shortcut::WindowToggle, Shortcut::WindowToggle]
        );
        assert_eq!(
            dispatch_events(
                &[None, Some(toggle)],
                &mut held,
                [event(HotKeyState::Released), event(HotKeyState::Pressed)].into_iter(),
                true,
            ),
            [Shortcut::WindowToggle]
        );
    }
}
