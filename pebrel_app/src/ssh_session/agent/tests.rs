use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use super::test_support::*;
use super::*;
use crate::ssh_profiles::SshAuthMode;
use crate::ssh_session::route::{ResolvedRoute, RouteTransport};

#[test]
fn automatic_authentication_always_contains_the_agent_step() {
    assert_eq!(
        crate::ssh_session::authentication_plan(SshAuthMode::Auto, &[], &[]),
        vec![
            crate::ssh_session::AuthMethod::Agent,
            crate::ssh_session::AuthMethod::StoredPassword,
            crate::ssh_session::AuthMethod::KeyboardInteractive,
            crate::ssh_session::AuthMethod::PromptPassword,
        ]
    );
}

#[test]
fn jumpserver_username_reaches_the_real_ssh_authentication_request_unchanged() {
    check(async {
        for username in ["jumpserverUser@root", "运维@root", "运维%40@root"] {
            let mut fixture = Fixture::new(ServerOptions {
                username: Some(username.into()),
                password: Some("synthetic draft password".into()),
                ..Default::default()
            })
            .await;
            let spec = format!("{username}@127.0.0.1:{}", fixture.route.destination.port);
            fixture.route.profile.connection.validate(&spec).unwrap();
            fixture.route.destination = crate::ssh_session::SshDestination::parse(&spec).unwrap();
            fixture.route.profile.destination = spec;
            fixture.route.profile.auth = SshAuthMode::Password;
            fixture.test(Some("synthetic draft password")).await.unwrap();
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);
            assert_eq!(*fixture.stats.password_users.lock().unwrap(), [username]);
        }
    });
}

#[test]
fn agent_only_keys_authenticate_formal_and_test_connections_including_legacy_mode() {
    check(async {
        let key = key();
        let agent = Agent::new(vec![Identity::plain(key.clone())]);
        let mut fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        fixture.route.profile.auth = serde_json::from_str("\"agent\"").unwrap();
        assert_eq!(fixture.route.profile.auth, SshAuthMode::Auto);
        with_factory(move |_, _| Ok(agent.connect()), async {
            fixture.formal().await.unwrap();
            fixture.test(Some("unused draft")).await.unwrap();
        })
        .await;
        assert_eq!(fixture.stats.accepted.load(Ordering::SeqCst), 2);
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
    });
}

#[test]
fn certificates_are_signed_by_the_agent_and_accepted_by_the_real_server() {
    check(async {
        let key = key();
        let agent = Agent::new(vec![Identity::certificate(key.clone())]);
        let fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        with_factory(move |_, _| Ok(agent.connect()), async {
            fixture.formal().await.unwrap();
            fixture.test(None).await.unwrap();
        })
        .await;
        assert_eq!(fixture.stats.certificates.load(Ordering::SeqCst), 2);
    });
}

#[test]
fn rsa_agent_signatures_follow_the_servers_sha256_or_sha512_advertisement() {
    use russh::keys::ssh_key::{Algorithm, HashAlg, PrivateKey};
    // 素数搜索耗时不固定且不会让出执行权；它是夹具准备，不占用 SSH 交互超时。
    let key =
        Arc::new(PrivateKey::random(&mut rand::rng(), Algorithm::Rsa { hash: None }).unwrap());
    check(async {
        for (hash, expected) in [(HashAlg::Sha256, 2), (HashAlg::Sha512, 4)] {
            let agent = Agent::new(vec![Identity::plain(key.clone())]);
            let stats = agent.stats.clone();
            let fixture = Fixture::new(ServerOptions {
                key: Some(key.public_key().clone()),
                rsa_hash: Some(hash),
                ..Default::default()
            })
            .await;
            with_factory(move |_, _| Ok(agent.connect()), fixture.test(None)).await.unwrap();
            assert_eq!(*stats.flags.lock().unwrap(), vec![expected]);
        }
    });
}

#[test]
fn unavailable_empty_and_rejected_agents_fall_back_to_password() {
    check(async {
        for identities in [None, Some(Vec::new()), Some(vec![Identity::plain(key())])] {
            let agent = identities.map(Agent::new);
            let fixture = Fixture::new(ServerOptions {
                password: Some("draft".into()),
                ..Default::default()
            })
            .await;
            with_factory(
                move |_, _| {
                    agent.as_ref().map(Agent::connect).ok_or_else(|| "fixture unavailable".into())
                },
                fixture.test(Some("draft")),
            )
            .await
            .unwrap();
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);
        }
    });
}

#[test]
fn formal_connection_falls_back_to_a_resolved_disk_key_after_agent_rejection() {
    check(async {
        let key = key();
        let mut fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        let path = fixture.directory.path().join("disk-key");
        std::fs::write(
            &path,
            key.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        fixture.route.destination.identity_files.push(path);
        let agent = Agent::new(vec![Identity::plain(self::key())]);
        with_factory(move |_, _| Ok(agent.connect()), fixture.formal()).await.unwrap();
        assert_eq!(fixture.stats.accepted.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.stats.offered.lock().unwrap().len(), 2);
    });
}

#[test]
fn explicit_disk_key_precedes_agent_discovery() {
    check(async {
        let key = key();
        let mut fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        let path = fixture.directory.path().join("explicit-key");
        std::fs::write(
            &path,
            key.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        fixture.route.profile.private_keys.push(path);
        with_factory(|_, _| panic!("explicit key should have completed authentication"), async {
            fixture.formal().await.unwrap();
            fixture.test(None).await.unwrap();
        })
        .await;
    });
}

#[test]
fn strict_modes_never_query_agents_or_send_an_unrelated_draft_password() {
    check(async {
        for mode in
            [SshAuthMode::Password, SshAuthMode::PublicKey, SshAuthMode::KeyboardInteractive]
        {
            let mut fixture = Fixture::new(ServerOptions {
                password: Some("draft".into()),
                ..Default::default()
            })
            .await;
            fixture.route.profile.auth = mode;
            let result = with_factory(
                |_, _| panic!("strict mode must not query an agent"),
                fixture.test(Some("draft")),
            )
            .await;
            assert_eq!(result.is_ok(), mode == SshAuthMode::Password);
            assert_eq!(
                fixture.stats.passwords.load(Ordering::SeqCst),
                usize::from(mode == SshAuthMode::Password)
            );
        }
    });
}

#[test]
fn windows_saved_login_survives_real_csv_reload_and_two_fresh_connections() {
    use crate::ssh_credentials::{forget_password, load_stored_password, store_password};
    use crate::ssh_profiles::{SshProfiles, exchange::parse_csv};
    if crate::platform::Platform::current() != crate::platform::Platform::Windows {
        return;
    }
    assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    assert_eq!(std::env::var("GITHUB_EVENT_NAME").as_deref(), Ok("workflow_dispatch"));
    struct TemporaryLogin(String);
    impl Drop for TemporaryLogin {
        fn drop(&mut self) {
            let _ = forget_password(&self.0);
        }
    }
    check(async {
        for pam in [false, true] {
            let method = if pam { MethodKind::KeyboardInteractive } else { MethodKind::Password };
            let mut fixture = Fixture::new(ServerOptions {
                password: (!pam).then(|| "fixture-login".into()),
                pam: pam.then_some(("Password: ", false)),
                methods: Some([method].as_slice().into()),
                ..Default::default()
            })
            .await;
            let port = fixture.route.destination.port;
            let name = format!("qa-{}-{port}", std::process::id());
            let original = format!("{name}@127.0.0.1:{port}");
            assert!(load_stored_password(&original).unwrap().is_none());
            store_password(&original, b"fixture-login").unwrap();
            let login = TemporaryLogin(original.clone());
            let path = fixture.directory.path().join("profiles.json");
            let records =
                parse_csv(&format!("host,user,port\nssh://127.0.0.1,{name},{port}\n")).unwrap();
            for iteration in 0..2 {
                let mut profiles = SshProfiles::load(&path).unwrap();
                let plan =
                    profiles.import_missing(&records, std::slice::from_ref(&original)).unwrap();
                assert_eq!(plan.added, usize::from(iteration == 0));
                assert_eq!(plan.destinations, [original.clone()]);
                profiles.save(&path).unwrap();
                let reloaded = SshProfiles::load(&path).unwrap();
                assert!(!reloaded.export_csv().contains("fixture-login"));
                fixture.route.profile = reloaded.for_destination(&plan.destinations[0]);
                fixture.route.destination =
                    crate::ssh_session::SshDestination::parse(&fixture.route.profile.destination)
                        .unwrap();
                assert_eq!(fixture.route.destination.original, original);
                fixture.formal().await.unwrap();
            }
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), if pam { 0 } else { 2 });
            assert_eq!(
                fixture.stats.kbd_interactive.load(Ordering::SeqCst),
                if pam { 4 } else { 0 }
            );
            drop(login);
            assert!(load_stored_password(&original).unwrap().is_none());
        }
    });
}

#[test]
fn windows_configured_alias_outlives_recent_list_and_reconnects_after_csv() {
    use crate::ssh_credentials::{forget_password, load_stored_password, store_password};
    use crate::ssh_profiles::{
        SshProfiles,
        exchange::{check_implicit_ports, parse_csv},
    };
    use crate::ssh_session::{parse_resolved_config, ssh_config_command};
    if crate::platform::Platform::current() != crate::platform::Platform::Windows {
        return;
    }
    assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    assert_eq!(std::env::var("GITHUB_EVENT_NAME").as_deref(), Ok("workflow_dispatch"));
    struct TemporaryAlias(String);
    impl Drop for TemporaryAlias {
        fn drop(&mut self) {
            let _ = forget_password(&self.0);
        }
    }
    check(async {
        let mut fixture = Fixture::new(ServerOptions {
            username: Some("deployer".into()),
            password: Some("fixture-login".into()),
            methods: Some([MethodKind::Password].as_slice().into()),
            ..Default::default()
        })
        .await;
        let port = fixture.route.destination.port;
        let home = fixture.directory.path();
        let alias = format!("Office-{}-{port}", std::process::id());
        let file = home.join("config");
        let text = format!(
            "Host {alias}\n HostName 127.0.0.1\n User deployer\n Port {port}\n BindAddress 127.0.0.1\n PreferredAuthentications password\n"
        );
        std::fs::write(&file, &text).unwrap();
        let path = home.join("profiles.json");
        let mut sources: Vec<_> = (0..20).map(|i| format!("recent-{i}")).collect();
        let mut records =
            parse_csv(&format!("host\nssh://{}\n", alias.to_ascii_lowercase())).unwrap();
        check_implicit_ports(&mut records, Some(&text));
        assert_ne!(
            SshProfiles::default().plan_import(&records, &sources).destinations,
            [alias.clone()]
        );
        let aliases = crate::ssh::hosts::discover(&file, home, home, &|| false);
        assert_eq!(aliases, [alias.clone()]);
        sources.extend(aliases);
        assert!(load_stored_password(&alias).unwrap().is_none());
        store_password(&alias, b"fixture-login").unwrap();
        let temporary = TemporaryAlias(alias.clone());
        for iteration in 0..2 {
            let mut profiles = SshProfiles::load(&path).unwrap();
            let plan = profiles.import_missing(&records, &sources).unwrap();
            assert_eq!(plan.added, usize::from(iteration == 0));
            assert_eq!(plan.destinations, [alias.clone()]);
            profiles.save(&path).unwrap();
            let reloaded = SshProfiles::load(&path).unwrap();
            let identity = &plan.destinations[0];
            fixture.route.profile = reloaded.for_destination(identity);
            let expanded = ssh_config_command(identity, Some(&file)).output().unwrap();
            assert!(expanded.status.success());
            let target =
                parse_resolved_config(identity, &String::from_utf8_lossy(&expanded.stdout))
                    .unwrap();
            assert_eq!(target.host, "127.0.0.1");
            assert_eq!(target.port, port);
            assert_eq!(target.user, "deployer");
            assert_eq!(target.original, alias);
            fixture.route.destination = target;
            fixture.formal().await.unwrap();
        }
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 2);
        drop(temporary);
        assert!(load_stored_password(&alias).unwrap().is_none());
    });
}

#[test]
fn pam_only_server_receives_a_login_password_but_not_an_otp_or_echo_response() {
    check(async {
        for (mode, prompt, echo, accepted) in [
            (SshAuthMode::Password, "Password: ", false, true),
            (SshAuthMode::Auto, "(dev@host) Passwort:", false, true),
            (SshAuthMode::Password, "Password:", true, false),
            (SshAuthMode::Password, "One-time password:", false, false),
            (SshAuthMode::Auto, "动态口令：", false, false),
        ] {
            let mut fixture = Fixture::new(ServerOptions {
                pam: Some((prompt, echo)),
                methods: Some([MethodKind::KeyboardInteractive].as_slice().into()),
                ..Default::default()
            })
            .await;
            fixture.route.profile.auth = mode;
            let result = with_factory(
                |_, _| panic!("a PAM-only server cannot accept an agent"),
                fixture.test(Some("fixture-login")),
            )
            .await;
            assert_eq!(result.is_ok(), accepted, "{mode:?} {prompt} {result:?}");
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
            assert_eq!(
                fixture.stats.kbd_interactive.load(Ordering::SeqCst),
                1 + usize::from(accepted)
            );
        }
    });
}

#[test]
fn windows_multifactor_login_saves_only_after_success_and_reuses_only_password() {
    use crate::ssh_credentials::{forget_password, load_stored_password};
    use crate::ssh_prompt::{self, PromptKind, PromptResponse};
    use std::collections::VecDeque;
    use zeroize::Zeroizing;
    if crate::platform::Platform::current() != crate::platform::Platform::Windows {
        return;
    }
    assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    assert_eq!(std::env::var("GITHUB_EVENT_NAME").as_deref(), Ok("workflow_dispatch"));
    // The prompt dispatcher is process-owned; install this fixture only in
    // a dedicated test process. No other test can receive its responses.
    const CASE: &str = "ssh_session::agent::tests::windows_multifactor_login_saves_only_after_success_and_reuses_only_password";
    if std::env::var_os("PEBREL_QA_MFA_CHILD").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CASE, "--nocapture"])
            .env("PEBREL_QA_MFA_CHILD", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated test failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }
    struct Temporary(String);
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = forget_password(&self.0);
        }
    }
    let prompts = Arc::new(Mutex::new(VecDeque::<(bool, Option<&'static str>, bool)>::new()));
    let script = prompts.clone();
    ssh_prompt::install(move |prompt| {
        let PromptKind::Secret { label, allow_save } = &prompt.kind else {
            panic!("unexpected prompt kind")
        };
        let (login, answer, opt_in) =
            script.lock().unwrap().pop_front().expect("unexpected extra prompt");
        assert_eq!(*allow_save, login);
        assert_eq!(label.ends_with("Verification code:"), !login);
        prompt.respond(match answer {
            None => PromptResponse::Cancel,
            Some(text) => PromptResponse::Secret {
                value: Zeroizing::new(text.as_bytes().to_owned()),
                save: opt_in,
            },
        })
    });
    check(async {
        let mut fixture = Fixture::new(ServerOptions {
            password_then_code: true,
            pam: Some(("Verification code:", false)),
            methods: Some([MethodKind::KeyboardInteractive].as_slice().into()),
            ..Default::default()
        })
        .await;
        fixture.route.profile.auth = SshAuthMode::Password;
        let id =
            format!("qa-mfa-{}@127.0.0.1:{}", std::process::id(), fixture.route.destination.port);
        fixture.route.destination = crate::ssh_session::SshDestination::parse(&id).unwrap();
        fixture.route.profile.destination = id.clone();
        assert!(load_stored_password(&id).unwrap().is_none());
        let cleanup = Temporary(id.clone());
        for (opt_in, code, success, saved) in [
            (true, None, false, false),
            (true, Some("incorrect"), false, false),
            (false, Some("fixture-code"), true, false),
            (true, Some("fixture-code"), true, true),
            (false, None, false, true),
            (false, Some("fixture-code"), true, true),
        ] {
            if load_stored_password(&id).unwrap().is_none() {
                prompts.lock().unwrap().push_back((true, Some("fixture-login"), opt_in));
            }
            prompts.lock().unwrap().push_back((false, code, false));
            let result = fixture.formal().await;
            assert_eq!(result.is_ok(), success, "unexpected exchange outcome: {result:?}");
            assert!(prompts.lock().unwrap().is_empty(), "an expected prompt was skipped");
            let value = load_stored_password(&id).unwrap();
            assert_eq!(value.is_some(), saved);
            if let Some(value) = value {
                assert!(value.as_slice() == b"fixture-login");
            }
        }
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
        // Six two-round starts and login responses, four non-cancelled code answers.
        assert_eq!(fixture.stats.kbd_interactive.load(Ordering::SeqCst), 16);
        drop(cleanup);
        assert!(load_stored_password(&id).unwrap().is_none());
    });
}

#[test]
fn accepted_login_is_not_reused_as_a_newly_advertised_second_factor() {
    check(async {
        for prompt in ["Verification code:", "Password:"] {
            let mut fixture = Fixture::new(ServerOptions {
                password: Some("fixture-login".into()),
                password_then_code: true,
                pam: Some((prompt, false)),
                methods: Some([MethodKind::Password].as_slice().into()),
                ..Default::default()
            })
            .await;
            fixture.route.profile.auth = SshAuthMode::Password;
            let error = fixture.test(Some("fixture-login")).await.unwrap_err();
            assert!(error.to_string().contains("MFA"));
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);
            // Only the initial request. The unattended test must never send
            // a second response, even if the next prompt also says Password.
            assert_eq!(fixture.stats.kbd_interactive.load(Ordering::SeqCst), 1);
        }
    });
}

#[test]
fn hanging_identity_enumeration_has_a_short_deadline_and_can_fall_back() {
    check(async {
        let agent = Agent { behavior: AgentBehavior::HangIdentities, ..Default::default() };
        let fixture =
            Fixture::new(ServerOptions { password: Some("draft".into()), ..Default::default() })
                .await;
        let started = tokio::time::Instant::now();
        with_factory(move |_, _| Ok(agent.connect()), fixture.test(Some("draft"))).await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn signature_refusal_or_disconnect_is_fatal_to_both_connection_paths() {
    check(async {
        for behavior in [AgentBehavior::RefuseSignature, AgentBehavior::DisconnectSignature] {
            let key = key();
            let agent = Agent { behavior, ..Agent::new(vec![Identity::plain(key.clone())]) };
            let stats = agent.stats.clone();
            let fixture = Fixture::new(ServerOptions {
                key: Some(key.public_key().clone()),
                password: Some("draft".into()),
                ..Default::default()
            })
            .await;
            with_factory(move |_, _| Ok(agent.connect()), async {
                let error = fixture.formal().await.unwrap_err();
                assert!(error.to_string().contains("agent") || error.to_string().contains("Agent"));
                fixture.closed(1).await;
                assert!(fixture.test(Some("draft")).await.is_err());
                fixture.closed(2).await;
            })
            .await;
            assert_eq!(stats.signs.load(Ordering::SeqCst), 2);
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
        }
    });
}

#[test]
fn signature_timeout_discards_test_connection_without_password_fallback() {
    check(async {
        let key = key();
        let agent = Agent {
            behavior: AgentBehavior::HangSignature,
            ..Agent::new(vec![Identity::plain(key.clone())])
        };
        let fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            password: Some("draft".into()),
            ..Default::default()
        })
        .await;
        let started = tokio::time::Instant::now();
        let error = with_factory(move |_, _| Ok(agent.connect()), fixture.test(Some("draft")))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("SSH agent authentication/signing timed out"));
        assert!(started.elapsed() < Duration::from_secs(15));
        fixture.closed(1).await;
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
    });
}

#[test]
fn public_selectors_prioritize_agent_identity_without_loading_a_private_key() {
    check(async {
        let key = key();
        let mut fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        let path = fixture.directory.path().join("only-public-selector");
        std::fs::write(public_selector(&path), key.public_key().to_openssh().unwrap()).unwrap();
        fixture.route.profile.private_keys.push(path.clone());
        assert!(!path.exists());
        let mut keys: Vec<_> = (0..7).map(|_| Identity::plain(self::key())).collect();
        keys.push(Identity::plain(key.clone()));
        let agent = Agent::new(keys);
        with_factory(move |_, _| Ok(agent.connect()), fixture.test(None)).await.unwrap();
        let offered = fixture.stats.offered.lock().unwrap();
        assert_eq!(offered.len(), 1, "unrelated keys must not exhaust server auth attempts first");
        assert_eq!(offered[0].key_data(), key.public_key().key_data());
    });
}

#[test]
fn identity_enumeration_does_not_silently_stop_after_five_keys() {
    check(async {
        let key = key();
        let fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            ..Default::default()
        })
        .await;
        let mut identities: Vec<_> = (0..5).map(|_| Identity::plain(self::key())).collect();
        identities.push(Identity::plain(key));
        let agent = Agent::new(identities);
        with_factory(move |_, _| Ok(agent.connect()), fixture.test(None)).await.unwrap();
        assert_eq!(fixture.stats.offered.lock().unwrap().len(), 6);
    });
}

#[test]
fn partial_agent_authentication_continues_to_the_second_factor() {
    check(async {
        let key = key();
        let mut fixture = Fixture::new(ServerOptions {
            key: Some(key.public_key().clone()),
            password: Some("factor-two".into()),
            second_factor: true,
            ..Default::default()
        })
        .await;
        fixture
            .route
            .destination
            .identity_files
            .push(fixture.directory.path().join("must-not-load-after-agent-factor"));
        let agent = Agent::new(vec![Identity::plain(key)]);
        let stats = agent.stats.clone();
        with_factory(move |_, _| Ok(agent.connect()), fixture.test(Some("factor-two")))
            .await
            .unwrap();
        assert_eq!(stats.signs.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn jump_and_target_rank_their_own_agent_identities() {
    check(async {
        let jump_key = key();
        let target_key = key();
        let mut target = Fixture::new(ServerOptions {
            key: Some(target_key.public_key().clone()),
            ..Default::default()
        })
        .await;
        let mut jump = Fixture::new(ServerOptions {
            key: Some(jump_key.public_key().clone()),
            forward: Some((target.route.destination.host.clone(), target.route.destination.port)),
            ..Default::default()
        })
        .await;
        for (fixture, key) in [(&mut jump, &jump_key), (&mut target, &target_key)] {
            let path = fixture.directory.path().join("selector");
            std::fs::write(public_selector(&path), key.public_key().to_openssh().unwrap()).unwrap();
            fixture.route.destination.identity_files.push(path);
        }
        target.route.transport = RouteTransport::Jump(Box::new(ResolvedRoute {
            destination: jump.route.destination.clone(),
            profile: jump.route.profile.clone(),
            transport: RouteTransport::Direct,
            known_hosts_path: jump.route.known_hosts_path.clone(),
        }));
        let agent = Agent::new(vec![
            Identity::plain(target_key.clone()),
            Identity::plain(jump_key.clone()),
        ]);
        let stats = agent.stats.clone();
        with_factory(move |_, _| Ok(agent.connect()), async {
            target.formal().await.unwrap();
            target.test(None).await.unwrap();
        })
        .await;
        assert_eq!(
            stats.queries.load(Ordering::SeqCst),
            4,
            "each host discovers identities afresh"
        );
        assert_eq!(
            jump.stats.offered.lock().unwrap()[0].key_data(),
            jump_key.public_key().key_data()
        );
        assert_eq!(
            target.stats.offered.lock().unwrap()[0].key_data(),
            target_key.public_key().key_data()
        );
        crate::ssh_session::connection_pool().lock().await.remove(&jump.route.pool_key());
    });
}

#[test]
fn discovery_results_distinguish_unavailable_empty_and_rejected() {
    check(async {
        for (identities, expected) in [
            (None, Attempt::Unavailable),
            (Some(Vec::new()), Attempt::Empty),
            (
                Some(vec![Identity::plain(key()), Identity::plain(key())]),
                Attempt::Rejected { available: 2, attempted: 2 },
            ),
        ] {
            let agent = identities.map(Agent::new);
            let fixture = Fixture::new(ServerOptions::default()).await;
            let result = with_factory(
                move |endpoint, _| {
                    if endpoint != ENDPOINTS[0] {
                        return Err("no second endpoint".into());
                    }
                    agent.as_ref().map(Agent::connect).ok_or_else(|| "unavailable".into())
                },
                fixture.attempt(ENDPOINTS),
            )
            .await
            .unwrap();
            assert_eq!(result, expected);
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
        }
    });
}

#[test]
fn cancelling_formal_authentication_while_signing_closes_the_transport() {
    check(async {
        let identity = key();
        let agent = Agent {
            behavior: AgentBehavior::HangSignature,
            ..Agent::new(vec![Identity::plain(identity.clone())])
        };
        let stats = agent.stats.clone();
        let fixture = Fixture::new(ServerOptions {
            key: Some(identity.public_key().clone()),
            ..Default::default()
        })
        .await;
        let mut connection =
            Box::pin(with_factory(move |_, _| Ok(agent.connect()), fixture.formal()));
        tokio::select! {
            _ = &mut connection => panic!("fixture must wait for the agent to sign"),
            _ = async {
                while stats.signs.load(Ordering::SeqCst) == 0 { tokio::time::sleep(Duration::from_millis(5)).await; }
            } => {},
        }
        drop(connection);
        fixture.closed(1).await;
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 0);
    });
}

#[test]
fn selector_reading_is_bounded_and_accepts_public_keys_or_certificates() {
    check(async {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("selector.pub");
        let identity = key();
        assert!(read_public_selector(&path).await.is_none());
        assert!(read_public_selector(directory.path()).await.is_none());
        for invalid in
            [b"not a public key".to_vec(), vec![b' '; PUBLIC_KEY_BYTES as usize + 1], vec![255]]
        {
            std::fs::write(&path, invalid).unwrap();
            assert!(read_public_selector(&path).await.is_none());
        }
        let mut public = identity.public_key().clone();
        public.set_comment("a comment does not change identity matching");
        std::fs::write(&path, public.to_openssh().unwrap()).unwrap();
        assert_eq!(
            read_public_selector(&path).await.unwrap().key_data(),
            identity.public_key().key_data()
        );
        let AgentIdentity::Certificate { certificate, .. } =
            Identity::certificate(identity.clone()).advertised
        else {
            unreachable!()
        };
        std::fs::write(&path, certificate.to_openssh().unwrap()).unwrap();
        assert_eq!(
            read_public_selector(&path).await.unwrap().key_data(),
            identity.public_key().key_data()
        );
        assert_eq!(public_selector(&path), path);
        assert_eq!(public_selector(Path::new("key.name")), PathBuf::from("key.name.pub"));
    });
}

#[test]
fn selector_order_is_explicit_then_resolved_and_other_identities_stay_stable() {
    check(async {
        let directory = tempfile::tempdir().unwrap();
        let explicit = key();
        let resolved = key();
        let other = key();
        let last = key();
        let paths = [directory.path().join("explicit"), directory.path().join("resolved")];
        for (path, identity) in paths.iter().zip([&explicit, &resolved]) {
            std::fs::write(public_selector(path), identity.public_key().to_openssh().unwrap())
                .unwrap();
        }
        let preferred = preferred_keys(paths.iter(), false).await;
        let mut identities = [
            Identity::plain(other.clone()),
            Identity::plain(resolved.clone()),
            Identity::plain(last.clone()),
            Identity::certificate(explicit.clone()),
        ]
        .map(|identity| identity.advertised);
        rank_identities(&mut identities, &preferred);
        for (identity, expected) in identities.iter().zip([explicit, resolved, other, last]) {
            assert_eq!(identity.public_key().key_data(), expected.public_key().key_data());
        }
    });
}

#[test]
fn endpoint_fallback_order_and_duplicate_identity_suppression() {
    check(async {
        for first in [None, Some(Agent::default()), Some(Agent::new(vec![Identity::plain(key())]))]
        {
            let accepted = key();
            let second = Agent::new(vec![Identity::plain(accepted.clone())]);
            let fixture = Fixture::new(ServerOptions {
                key: Some(accepted.public_key().clone()),
                ..Default::default()
            })
            .await;
            let calls = Arc::new(Mutex::new(Vec::new()));
            let captured = calls.clone();
            let result = with_factory(
                move |endpoint, _| {
                    captured.lock().unwrap().push(endpoint);
                    match endpoint {
                        Endpoint::OpenSsh => {
                            first.as_ref().map(Agent::connect).ok_or_else(|| "unavailable".into())
                        },
                        Endpoint::Pageant => Ok(second.connect()),
                        _ => unreachable!("fixture has only two candidates"),
                    }
                },
                fixture.attempt(&[Endpoint::OpenSsh, Endpoint::Pageant]),
            )
            .await
            .unwrap();
            assert_eq!(result, Attempt::Authenticated);
            assert_eq!(*calls.lock().unwrap(), vec![Endpoint::OpenSsh, Endpoint::Pageant]);
        }
        let rejected = Identity::plain(key());
        let first = Agent::new(vec![rejected.clone()]);
        let second = Agent::new(vec![rejected]);
        let fixture =
            Fixture::new(ServerOptions { password: Some("draft".into()), ..Default::default() })
                .await;
        let result = with_factory(
            move |endpoint, _| {
                Ok(match endpoint {
                    Endpoint::OpenSsh => first.connect(),
                    Endpoint::Pageant => second.connect(),
                    _ => unreachable!("fixture has only two candidates"),
                })
            },
            fixture.attempt(&[Endpoint::OpenSsh, Endpoint::Pageant]),
        )
        .await
        .unwrap();
        assert_eq!(result, Attempt::Rejected { available: 2, attempted: 1 });
        assert_eq!(fixture.stats.offered.lock().unwrap().len(), 1);
    });
}

#[test]
fn auto_auth_deduplicates_agent_and_disk_keys_and_skips_unsupported_kbd_interactive() {
    check(async {
        let shared = key();
        let mut fixture = Fixture::new(ServerOptions {
            password: Some("synology-secret".into()),
            methods: Some([MethodKind::PublicKey, MethodKind::Password].as_slice().into()),
            max_auth_attempts: Some(6),
            ..Default::default()
        })
        .await;
        let disk_path = fixture.directory.path().join("id_ed25519");
        std::fs::write(
            &disk_path,
            shared.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        std::fs::write(public_selector(&disk_path), shared.public_key().to_openssh().unwrap())
            .unwrap();
        fixture.route.destination.identity_files.push(disk_path);

        let agent = Agent::new(vec![
            Identity::plain(shared),
            Identity::plain(key()),
            Identity::plain(key()),
            Identity::plain(key()),
        ]);
        with_factory(move |_, _| Ok(agent.connect()), async {
            assert!(fixture.test(Some("wrong-password")).await.is_err());
            assert_eq!(
                fixture.stats.offered.lock().unwrap().len(),
                4,
                "duplicate local key already tried via agent must not be sent again"
            );
            assert_eq!(
                fixture.stats.kbd_interactive.load(Ordering::SeqCst),
                0,
                "keyboard-interactive must be skipped when absent from remaining_methods"
            );
            assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);

            fixture.test(Some("synology-secret")).await.unwrap();
        })
        .await;
        assert_eq!(fixture.stats.offered.lock().unwrap().len(), 8);
        assert_eq!(fixture.stats.kbd_interactive.load(Ordering::SeqCst), 0);
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 2);
    });
}

#[test]
fn identities_only_and_pubkey_no_limit_agent_attempts() {
    check(async {
        let allowed = key();
        let mut fixture = Fixture::new(ServerOptions {
            password: Some("secret".into()),
            methods: Some([MethodKind::PublicKey, MethodKind::Password].as_slice().into()),
            max_auth_attempts: Some(3),
            ..Default::default()
        })
        .await;
        let allowed_path = fixture.directory.path().join("allowed-key");
        std::fs::write(
            &allowed_path,
            allowed.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        fixture.route.destination.identity_files.push(allowed_path);
        fixture.route.destination.auth_config.identities_only = true;

        let agent = Agent::new(vec![
            Identity::plain(key()),
            Identity::plain(key()),
            Identity::plain(allowed),
            Identity::plain(key()),
        ]);
        with_factory(move |_, _| Ok(agent.connect()), fixture.test(Some("secret"))).await.unwrap();
        assert_eq!(
            fixture.stats.offered.lock().unwrap().len(),
            1,
            "IdentitiesOnly yes must only offer keys matching configured identity files"
        );
        assert_eq!(fixture.stats.passwords.load(Ordering::SeqCst), 1);

        // PubkeyAuthentication no skips agent and disk keys altogether.
        let mut no_pubkey = Fixture::new(ServerOptions {
            password: Some("secret".into()),
            methods: Some([MethodKind::PublicKey, MethodKind::Password].as_slice().into()),
            ..Default::default()
        })
        .await;
        no_pubkey.route.destination.auth_config.pubkey_authentication = false;
        with_factory(
            |_, _| panic!("PubkeyAuthentication no must not query the agent"),
            no_pubkey.test(Some("secret")),
        )
        .await
        .unwrap();
        assert_eq!(no_pubkey.stats.offered.lock().unwrap().len(), 0);
        assert_eq!(no_pubkey.stats.passwords.load(Ordering::SeqCst), 1);
    });
}
