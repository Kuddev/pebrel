//! Install/repair scheduling. Provider file edits remain in their installers.
use super::{ManagedSkillInstall, ensure_runtime_skills, settings};
use pebrel_settings::{AgentHook, RawSettings};
use std::collections::HashSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

pub struct ConfigGuard {
    stop: Arc<AtomicBool>,
    wake: mpsc::SyncSender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for ConfigGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn spawn_config_guard() -> Option<ConfigGuard> {
    let (wake, receive) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let events = wake.clone();
    match std::thread::Builder::new()
        .name("pebrel-ai-setup".into())
        .spawn(move || config_guard(events, receive, stopping))
    {
        Ok(worker) => Some(ConfigGuard { stop, wake, worker: Some(worker) }),
        Err(error) => {
            log::warn!("ai_hook: failed to spawn settings guard: {error}");
            None
        },
    }
}

fn heal_all() {
    let Ok(_lock) = settings::lock() else { return };
    // 锁内重读授权，不能把菜单/卸载刚移除的 Hook 按旧快照装回。
    let raw = match RawSettings::try_load() {
        Ok(raw) => raw,
        Err(error) => {
            log::warn!("ai_hook: cannot read hook preferences; installation skipped: {error}");
            return;
        },
    };
    settings::heal_enabled(&raw);
    if raw.bool_on("ai_hooks") == Some(false) {
        return;
    }
    for (agent, path, result) in ensure_runtime_skills() {
        match result {
            Ok(ManagedSkillInstall::Installed) => {
                log::info!("ai_hook: installed {agent} runtime skill at {}", path.display())
            },
            Ok(ManagedSkillInstall::Current) => {},
            Ok(ManagedSkillInstall::Conflict) => log::warn!(
                "ai_hook: preserving unmanaged or edited {agent} skill at {}",
                path.display()
            ),
            Err(error) => log::warn!(
                "ai_hook: failed to install {agent} runtime skill at {}: {error}",
                path.display()
            ),
        }
    }
}

fn needs_reconciliation(event: &notify::Event) -> bool {
    use notify::EventKind;
    use notify::event::{AccessKind, AccessMode};
    // Opening the preferences or a provider config is part of every check.
    // On inotify, counting these as changes schedules another check forever.
    // Retain close-after-write, unknown changes and backend rescan requests.
    if event.need_rescan() {
        return true;
    }
    if matches!(
        event.kind,
        EventKind::Access(
            AccessKind::Open(_) | AccessKind::Read | AccessKind::Close(AccessMode::Read)
        )
    ) {
        return false;
    }
    event.paths.is_empty()
        || event.paths.iter().any(|path| {
            path.file_name().is_some_and(|name| {
                name == "settings.json"
                    || name == "config.toml"
                    || name == "hooks.json"
                    || name == "pebrel.js"
                    || name == "pebrel.ts"
                    || name == "pebrel.json"
                    || name == "pebrel_settings.txt"
                    || name == "nebula_settings.txt"
            })
        })
}

fn config_guard(tx: mpsc::SyncSender<()>, rx: mpsc::Receiver<()>, stop: Arc<AtomicBool>) {
    use notify::{RecursiveMode, Watcher};
    use std::sync::mpsc::RecvTimeoutError;

    heal_all();
    // 配置事件只代表需要重读；合并成一个信号，避免繁忙目录堆积整批事件。
    let mut watcher =
        match notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if result.as_ref().map_or(true, needs_reconciliation) {
                let _ = tx.try_send(());
            }
        }) {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                log::warn!("ai_hook: settings watcher unavailable ({error}); polling instead");
                None
            },
        };
    let mut watched = HashSet::new();
    while !stop.load(Ordering::Acquire) {
        let dirs = std::iter::once(pebrel_settings::settings_dir()).chain(
            AgentHook::ALL.into_iter().filter_map(|agent| {
                settings::configuration(agent)?.0.parent().map(std::path::Path::to_path_buf)
            }),
        );
        for dir in dirs.filter(|dir| dir.is_dir()) {
            if let Some(watcher) = watcher.as_mut()
                && !watched.contains(&dir)
            {
                match watcher.watch(&dir, RecursiveMode::NonRecursive) {
                    Ok(()) => {
                        watched.insert(dir);
                    },
                    Err(error) => log::debug!("ai_hook: cannot watch {}: {error}", dir.display()),
                }
            }
        }
        match rx.recv_timeout(Duration::from_secs(300)) {
            Ok(()) => {
                while !stop.load(Ordering::Acquire)
                    && rx.recv_timeout(Duration::from_millis(400)).is_ok()
                {}
            },
            Err(RecvTimeoutError::Timeout) => {},
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // 定时一轮兼顾启动后新安装的 Agent，以及未能建立 watcher 的目录。
        if !stop.load(Ordering::Acquire) {
            heal_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{
        AccessKind, AccessMode, CreateKind, Flag, ModifyKind, RemoveKind, RenameMode,
    };
    use notify::{Event, EventKind, RecursiveMode, Watcher};

    #[test]
    fn provider_reads_are_quiet_but_writes_and_atomic_replacements_recheck() {
        for file in [
            "pebrel_settings.txt",
            "nebula_settings.txt",
            "config.toml",
            "hooks.json",
            "settings.json",
            "pebrel.js",
            "pebrel.ts",
            "pebrel.json",
        ] {
            let event = |kind| Event::new(kind).add_path(file.into());
            for access in [
                AccessKind::Open(AccessMode::Any),
                AccessKind::Read,
                AccessKind::Close(AccessMode::Read),
            ] {
                assert!(!needs_reconciliation(&event(EventKind::Access(access))));
            }
            for kind in [
                EventKind::Create(CreateKind::Any),
                EventKind::Remove(RemoveKind::Any),
                EventKind::Access(AccessKind::Close(AccessMode::Write)),
                EventKind::Modify(ModifyKind::Any),
            ] {
                assert!(needs_reconciliation(&event(kind)));
            }
            let rename = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
                .add_path("tmp".into())
                .add_path(file.into());
            assert!(needs_reconciliation(&rename));
        }
        let other = Event::new(EventKind::Any).add_path("other.json".into());
        assert!(!needs_reconciliation(&other));
        assert!(needs_reconciliation(&other.set_flag(Flag::Rescan)));
        assert!(needs_reconciliation(&Event::new(EventKind::Any)));
    }

    #[test]
    fn inotify_reconciliation_read_does_not_schedule_its_own_successor() {
        if crate::platform::Platform::current() != crate::platform::Platform::Linux {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("pebrel_settings.txt");
        std::fs::write(&config, "ai_hooks=1\n").unwrap();
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(tx).unwrap();
        watcher.watch(root.path(), RecursiveMode::NonRecursive).unwrap();
        // Queue the entire read before a separate write. IN_OPEN is a positive
        // control: a disabled or broken watcher must not pass this regression.
        std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, "ai_hooks=0\n").unwrap();
        let mut opened = false;
        loop {
            let event = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
            if matches!(event.kind, EventKind::Access(AccessKind::Open(_))) {
                assert!(!needs_reconciliation(&event));
                opened = true;
            }
            if matches!(event.kind, EventKind::Access(AccessKind::Close(AccessMode::Write))) {
                assert!(opened && needs_reconciliation(&event));
                break;
            }
        }
    }
}
