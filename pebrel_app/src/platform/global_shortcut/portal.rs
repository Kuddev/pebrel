//! Wayland 全局键由桌面 portal 授权；X11 继续使用现有注册器。
use ashpd::desktop::global_shortcuts::{Activated, Deactivated, GlobalShortcuts, NewShortcut};
use futures::StreamExt as _;
use std::sync::mpsc;
use std::time::Duration;
use tokio::sync::watch;

pub(crate) struct Portal {
    change: Option<watch::Sender<String>>,
    pressed: mpsc::Receiver<Option<String>>,
    registrations: mpsc::Receiver<(String, Result<Option<String>, String>)>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Portal {
    pub(crate) fn start(
        combo: String,
        id: &'static str,
        description: &'static str,
    ) -> std::io::Result<Self> {
        let (change, mut changes) = watch::channel(combo);
        let (pressed, receive) = mpsc::sync_channel(16);
        let (registered, registrations) = mpsc::channel();
        let worker =
            std::thread::Builder::new().name("pebrel-shortcut-portal".into()).spawn(move || {
                let runtime =
                    match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                        Ok(runtime) => runtime,
                        Err(error) => {
                            let _ =
                                registered.send((changes.borrow().clone(), Err(error.to_string())));
                            return;
                        },
                    };
                runtime.block_on(async move {
                    loop {
                        let combo = changes.borrow_and_update().clone();
                        if !combo.trim().is_empty() {
                            match register(
                                &combo,
                                id,
                                description,
                                &pressed,
                                &registered,
                                &mut changes,
                            )
                            .await
                            {
                                Ok(true) => continue,
                                Ok(false) => return,
                                Err(error) => {
                                    log::warn!("Global shortcut portal unavailable: {error}");
                                    let _ =
                                        registered.send((combo.clone(), Err(error.to_string())));
                                },
                            }
                        } else {
                            let _ = registered.send((combo, Ok(None)));
                        }
                        // 失败后只在设置变化时重试，不能反复弹出系统授权窗口。
                        if changes.changed().await.is_err() {
                            break;
                        }
                    }
                });
            })?;
        Ok(Self { change: Some(change), pressed: receive, registrations, worker: Some(worker) })
    }

    pub(crate) fn take_pressed(&self) -> Option<Option<String>> {
        self.pressed.try_recv().ok()
    }

    pub(crate) fn take_registration(&self) -> Option<(String, Result<Option<String>, String>)> {
        self.registrations.try_iter().last()
    }
}

impl Drop for Portal {
    fn drop(&mut self) {
        self.change.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

async fn register(
    combo: &str,
    id: &str,
    description: &str,
    pressed: &mpsc::SyncSender<Option<String>>,
    registered: &mpsc::Sender<(String, Result<Option<String>, String>)>,
    changes: &mut watch::Receiver<String>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let setup = async {
        let portal = GlobalShortcuts::new().await?;
        let session = portal.create_session(Default::default()).await?;
        Ok::<_, ashpd::Error>((portal, session))
    };
    let (portal, session) = tokio::time::timeout(Duration::from_secs(5), setup).await??;
    // Session 的公共序列化合同就是对象路径；不依赖库内私有 path()。
    let session_handle = serde_json::to_value(&session)?;
    let result: Result<bool, Box<dyn std::error::Error>> = async {
        // One stream preserves press/release order even when both signals are queued.
        let mut events = portal.receive_all_signals().await?;
        let mut held = false;
        let trigger = preferred_trigger(combo);
        let shortcut = NewShortcut::new(id, description).preferred_trigger(trigger.as_deref());
        let shortcuts = [shortcut];
        let bound = tokio::select! {
            result = portal.bind_shortcuts(&session, &shortcuts, None, Default::default()) => result?.response()?,
            changed = changes.changed() => return Ok(changed.is_ok()),
            _ = tokio::time::sleep(Duration::from_secs(120)) => return Err("Desktop shortcut approval timed out".into()),
        };
        let binding = bound.shortcuts().iter().find(|shortcut| shortcut.id() == id)
            .ok_or("The desktop did not assign the requested shortcut")?;
        let _ = registered.send((combo.to_owned(), Ok(Some(binding.trigger_description().to_owned()))));
        loop {
            tokio::select! {
                message = events.next() => {
                    let Some(message) = message else { return Ok(false) };
                    match message.header().member().map(|member| member.as_str()) {
                        Some("Activated") => {
                            let event: Activated = message.body().deserialize()?;
                            if event.shortcut_id() == id && Some(event.session_handle().as_str()) == session_handle.as_str() && !held {
                                held = true;
                                // 授权令牌属于本次按键；只传布尔值会让 Wayland 拒绝后续窗口激活。
                                let token = event.options().get("activation_token")
                                    .and_then(|value| <&str>::try_from(value).ok())
                                    .map(str::to_owned);
                                let _ = pressed.try_send(token);
                            }
                        },
                        Some("Deactivated") => {
                            let event: Deactivated = message.body().deserialize()?;
                            if event.shortcut_id() == id && Some(event.session_handle().as_str()) == session_handle.as_str() {
                                held = false;
                            }
                        },
                        _ => {},
                    }
                },
                changed = changes.changed() => return Ok(changed.is_ok()),
            }
        }
    }.await;
    // 改键、取消和退出都显式关闭旧 session，不能遗留全局热键注册。
    let _ = tokio::time::timeout(Duration::from_secs(2), session.close()).await;
    result
}

fn preferred_trigger(combo: &str) -> Option<String> {
    use global_hotkey::hotkey::{HotKey, Modifiers};
    let key = combo.parse::<HotKey>().ok()?;
    let mut parts = Vec::new();
    for (modifier, name) in [
        (Modifiers::CONTROL, "CTRL"),
        (Modifiers::ALT, "ALT"),
        (Modifiers::SHIFT, "SHIFT"),
        (Modifiers::SUPER, "LOGO"),
    ] {
        if key.mods.contains(modifier) {
            parts.push(name.to_owned());
        }
    }
    let name = key.key.to_string();
    let key = match name.as_str() {
        "Space" => "space",
        "Enter" => "Return",
        "Backquote" => "grave",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        value => value.strip_prefix("Key").or_else(|| value.strip_prefix("Digit")).unwrap_or(value),
    };
    parts.push(key.to_owned());
    Some(parts.join("+"))
}
