//! 进程级 LAN 恢复：网卡枚举和监听重建留在后台，不依赖设置页是否打开。

use super::*;
use std::time::Duration;

pub(crate) fn available_address(saved: Option<IpAddr>, available: &[LanAddress]) -> Option<IpAddr> {
    match saved {
        // 已选接口短暂消失时等待原地址，不能把其他网卡当成同一条连接的恢复。
        Some(address) => available.iter().any(|entry| entry.address == address).then_some(address),
        None => available.first().map(|entry| entry.address),
    }
}

pub(super) fn prepare_lan_address(preferences: &mut Preferences, available: &[LanAddress]) -> bool {
    if let Some(address) = available_address(preferences.address, available) {
        preferences.address = Some(address);
        true
    } else {
        false
    }
}

fn repair_lan() -> Result<(), Failure> {
    // 用户设置事务优先；监测不递增代际，也不拿旧偏好覆盖已经提交的新设置。
    let Ok(_operation) = OPERATIONS.try_lock() else { return Ok(()) };
    let generation = GENERATION.load(Ordering::Acquire);
    initialize()?;
    let (mut preferences, healthy) = {
        let manager = manager().lock().map_err(|_| Failure::Connection)?;
        let healthy = manager.lan.as_ref().is_some_and(|active| {
            !matches!(
                *active.handle.status.lock().unwrap_or_else(|error| error.into_inner()),
                Status::Failed | Status::Stopped
            )
        });
        (manager.configuration.preferences.clone(), healthy)
    };
    if !route_enabled(&preferences, Mode::Lan) {
        return Ok(());
    }
    let available = addresses().map_err(|_| Failure::Address)?;
    let Some(address) = available_address(preferences.address, &available) else {
        // 丢弃绑定到已消失接口的监听，避免网卡回来后复用状态尚未报错的旧 socket。
        manager().lock().map_err(|_| Failure::Connection)?.lan.take();
        return Err(Failure::Address);
    };
    if healthy && preferences.address == Some(address) {
        return Ok(());
    }
    preferences.address = Some(address);
    apply_locked(generation, preferences, None, Some(Mode::Lan)).map(|_| ())
}

pub(super) fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let generation = begin();
    let started =
        std::thread::Builder::new().name("pebrel-mobile-recovery".into()).spawn(move || {
            let initial = initialize().and_then(|_| {
                let preferences = manager()
                    .lock()
                    .map_err(|_| Failure::Connection)?
                    .configuration
                    .preferences
                    .clone();
                if preferences.enabled {
                    // 两条连接各自恢复，后启动的一条失败不回滚前一条已经提交的监听。
                    let mut failure = None;
                    for mode in [Mode::Lan, Mode::Relay] {
                        if route_enabled(&preferences, mode) {
                            if let Err(error) =
                                apply(generation, preferences.clone(), None, Some(mode))
                            {
                                failure.get_or_insert(error);
                            }
                        }
                    }
                    failure.map_or(Ok(()), Err)
                } else {
                    Ok(())
                }
            });
            if let Err(error) = initial {
                log::warn!("mobile startup: {error:?}");
            }
            let mut previous_failure = initial.err();
            loop {
                // 只枚举本机网卡，不做探测连接；禁用 LAN 时跳过枚举，不占用 UI 帧预算。
                std::thread::sleep(Duration::from_secs(5));
                let failure = repair_lan().err();
                if failure != previous_failure {
                    if let Some(error) = failure.filter(|error| *error != Failure::Cancelled) {
                        log::warn!("mobile LAN recovery: {error:?}");
                    }
                    previous_failure = failure;
                }
            }
        });
    if let Err(error) = started {
        STARTED.store(false, Ordering::Release);
        log::warn!("mobile recovery thread: {}", error.kind());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, net::TcpListener};

    fn address(value: &str) -> LanAddress {
        LanAddress { address: value.parse().unwrap(), name: "fixture".into(), preferred: true }
    }

    fn loopback_lan(
        configuration: &mut Configuration,
        host: &Arc<Mutex<HostState>>,
    ) -> Result<Candidate, Failure> {
        let address = configuration.preferences.address.unwrap();
        assert!(address.is_loopback());
        prepare_lan(configuration, address, host.clone(), Arc::new(|_| Ok(())))
    }

    fn active_lan() -> (Mutex<Manager>, Arc<Mutex<HostState>>) {
        let host = Arc::new(Mutex::new(HostState::generate().unwrap()));
        let mut configuration = Configuration::default();
        configuration.preferences.enabled = true;
        configuration.preferences.address = Some("127.0.0.1".parse().unwrap());
        let candidate = loopback_lan(&mut configuration, &host).unwrap();
        let mut state = Manager::default();
        state.publish(configuration, vec![(Mode::Lan, candidate)], true);
        (Mutex::new(state), host)
    }

    fn credentials(configuration: &Configuration) -> LanCredentials {
        LanCredentials::parse(configuration.lan.as_ref().unwrap().as_bytes()).unwrap()
    }

    fn occupy_after_shutdown(status: &Mutex<Status>, original: &LanCredentials) -> TcpListener {
        runtime().unwrap().block_on(async {
            tokio::time::timeout(Duration::from_secs(3), async {
                while *status.lock().unwrap() != Status::Stopped {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        });
        TcpListener::bind((original.address, original.port)).unwrap()
    }

    #[test]
    fn failed_fixed_port_edit_saves_the_actual_automatic_rollback_endpoint() {
        let (manager, host) = active_lan();
        let previous = manager.lock().unwrap().configuration.clone();
        let original = credentials(&previous);
        let status = manager.lock().unwrap().lan.as_ref().unwrap().handle.status.clone();
        let mut edit = previous.clone();
        edit.preferences.port = original.port;
        let mut occupied = None;
        let mut saved = Vec::new();
        let result = transact(
            &manager,
            edit,
            Some(Mode::Lan),
            true,
            || Ok(()),
            |mode, configuration| {
                assert_eq!(mode, Mode::Lan);
                if occupied.is_none() {
                    // Take the port between displacement and the attempted fixed bind.
                    occupied = Some(occupy_after_shutdown(&status, &original));
                }
                loopback_lan(configuration, &host)
            },
            |configuration| {
                assert!(manager.lock().unwrap().lan.is_none());
                saved.push(serde_json::to_vec(configuration).unwrap());
                Ok(())
            },
        );
        assert_eq!(result, Err(Failure::Port));
        assert_eq!(saved.len(), 1);
        let persisted: Configuration = serde_json::from_slice(&saved[0]).unwrap();
        let mut restored = credentials(&persisted);
        assert_eq!(persisted.preferences, previous.preferences);
        assert_eq!(persisted.preferences.port, 0);
        assert_ne!(restored.port, original.port);
        assert_ne!(restored.port, 0);
        let state = manager.lock().unwrap();
        assert!(serde_json::to_vec(&state.configuration).unwrap() == saved[0]);
        let active = state.lan.as_ref().unwrap();
        assert!(active.enabled.load(Ordering::Acquire));
        assert_eq!(
            active.handle.address(),
            format!("wss://{}:{}", original.address, restored.port)
        );
        restored.port = original.port;
        assert!(restored.encode().unwrap() == original.encode().unwrap());
    }

    #[test]
    fn failed_writes_drop_unsaved_lan_candidates_and_keep_the_saved_configuration() {
        let (manager, host) = active_lan();
        let previous = manager.lock().unwrap().configuration.clone();
        let original = credentials(&previous);
        let handle = manager.lock().unwrap().lan.as_ref().unwrap().handle.clone();
        handle.shutdown.cancel();
        let _occupied = occupy_after_shutdown(&handle.status, &original);
        let mut edit = previous.clone();
        edit.preferences.default_input = true;
        let mut writes = 0;
        let result = transact(
            &manager,
            edit,
            Some(Mode::Lan),
            true,
            || Ok(()),
            |_, configuration| loopback_lan(configuration, &host),
            |configuration| {
                assert_eq!(configuration.preferences.default_input, writes == 0);
                assert_ne!(credentials(configuration).port, original.port);
                writes += 1;
                assert!(manager.lock().unwrap().lan.is_none());
                Err(Failure::Credentials)
            },
        );
        assert_eq!(result, Err(Failure::Credentials));
        assert_eq!(writes, 2);
        let state = manager.lock().unwrap();
        assert!(state.lan.is_none());
        assert!(state.configuration.lan == previous.lan);
        assert_eq!(state.configuration.preferences, previous.preferences);
    }

    #[test]
    fn cancelled_pause_with_failed_rollback_write_respects_the_persisted_pause() {
        let (manager, _host) = active_lan();
        let mut paused = manager.lock().unwrap().configuration.clone();
        paused.preferences.enabled = false;
        let saved = Cell::new(false);
        let result = transact(
            &manager,
            paused.clone(),
            None,
            false,
            || if saved.get() { Err(Failure::Cancelled) } else { Ok(()) },
            |_, _| panic!("pausing should not start a route"),
            |configuration| {
                if saved.replace(true) {
                    assert!(configuration.preferences.enabled);
                    return Err(Failure::Credentials);
                }
                assert!(!configuration.preferences.enabled);
                Ok(())
            },
        );
        assert_eq!(result, Err(Failure::Credentials));
        let state = manager.lock().unwrap();
        assert!(state.lan.is_none());
        assert_eq!(state.configuration.preferences, paused.preferences);
    }

    #[test]
    fn denied_lan_port_is_distinct_from_credential_and_address_failures() {
        use io::ErrorKind::{AddrInUse, AddrNotAvailable, PermissionDenied};
        assert_eq!(classify_lan_start(PermissionDenied.into()), Failure::Port);
        assert_eq!(classify_lan_start(AddrInUse.into()), Failure::Port);
        assert_eq!(classify_lan_start(AddrNotAvailable.into()), Failure::Address);
        assert_eq!(classify(PermissionDenied.into()), Failure::Credentials);
    }

    #[test]
    fn preserves_the_selected_interface_while_it_exists() {
        let available = [address("192.168.1.7"), address("100.64.0.8")];
        assert_eq!(
            available_address(Some(available[1].address), &available),
            Some(available[1].address)
        );
    }

    #[test]
    fn an_absent_selected_interface_waits_without_switching_to_another_interface() {
        let saved = Some("192.168.0.7".parse().unwrap());
        let available = [address("192.168.1.7")];
        assert_eq!(available_address(saved, &available), None);
        assert_eq!(available_address(saved, &[]), None);
        assert_eq!(available_address(None, &available), Some(available[0].address));
    }

    #[test]
    fn tailscale_disconnect_and_restart_keep_the_same_selected_address() {
        for selected in ["100.64.0.8", "fd7a:115c:a1e0::8"] {
            let selected = address(selected);
            let other = address("192.168.1.7");
            let mut configuration = preferences::Configuration::default();
            configuration.preferences.address = Some(selected.address);
            assert!(prepare_lan_address(
                &mut configuration.preferences,
                &[other.clone(), selected.clone()],
            ));
            assert!(!prepare_lan_address(&mut configuration.preferences, &[other.clone()]));
            assert_eq!(configuration.preferences.address, Some(selected.address));
            // 断网期间重启也必须记住原接口，不能因重新加载配置而切到 Wi-Fi。
            let saved = serde_json::to_vec(&configuration).unwrap();
            let mut restored: preferences::Configuration = serde_json::from_slice(&saved).unwrap();
            assert!(!prepare_lan_address(&mut restored.preferences, &[other.clone()]));
            assert_eq!(restored.preferences.address, Some(selected.address));
            assert!(prepare_lan_address(&mut restored.preferences, &[other, selected.clone()],));
            assert_eq!(restored.preferences.address, Some(selected.address));
        }
    }

    #[test]
    fn only_an_unconfigured_connection_automatically_selects_an_interface() {
        let mut preferences = Preferences::default();
        assert!(!prepare_lan_address(&mut preferences, &[]));
        assert_eq!(preferences.address, None);
        let available = [address("192.168.1.7")];
        assert!(prepare_lan_address(&mut preferences, &available));
        assert_eq!(preferences.address, Some(available[0].address));
        assert!(!prepare_lan_address(&mut preferences, &[]));
        assert_eq!(preferences.address, Some(available[0].address));
        // 用户明确改选另一个接口仍生效。
        preferences.address = Some("100.64.0.8".parse().unwrap());
        assert!(prepare_lan_address(&mut preferences, &[address("100.64.0.8")]));
        assert_eq!(preferences.address, Some("100.64.0.8".parse().unwrap()));
    }
}
