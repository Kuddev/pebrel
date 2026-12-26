//! SSH 认证计划、执行路径、服务端允许方法追踪与断开原因透传。

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use log::warn;
use russh::client::{AuthResult, KeyboardInteractiveAuthResponse};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg};
use russh::{MethodKind, MethodSet};

use super::config::{SshAuthConfig, SshConfigAuthKind};
use super::{
    ClientSession, SessionError, SshDestination, SshTestRequest, TEST_TIMEOUT, agent, lifecycle,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AuthMethod {
    PrivateKey(PathBuf),
    Agent,
    StoredPassword,
    KeyboardInteractive,
    PromptPassword,
}

#[derive(Default)]
pub(super) struct KeyboardInteractiveAttempt {
    // An opted-in answer can outlive this factor, but not this connection.
    // Do not derive Debug for a type holding a password.
    pending_login: Option<zeroize::Zeroizing<Vec<u8>>>,
    pub(super) success: bool,
    pub(super) partial_success: bool,
    pub(super) prompted: bool,
    pub(super) prompt_required: bool,
    pub(super) used_password: bool,
    pub(super) remaining_methods: Option<MethodSet>,
}

#[cfg(test)]
pub(super) fn authentication_plan(
    mode: crate::ssh_profiles::SshAuthMode,
    explicit_keys: &[PathBuf],
    resolved_keys: &[PathBuf],
) -> Vec<AuthMethod> {
    authentication_plan_for_config(mode, explicit_keys, resolved_keys, &SshAuthConfig::default())
}

pub(super) fn authentication_plan_for_config(
    mode: crate::ssh_profiles::SshAuthMode,
    explicit_keys: &[PathBuf],
    resolved_keys: &[PathBuf],
    auth_config: &SshAuthConfig,
) -> Vec<AuthMethod> {
    use crate::ssh_profiles::SshAuthMode;

    let key_methods = |with_agent| {
        let mut seen = Vec::<std::ffi::OsString>::new();
        let mut methods = Vec::new();
        for (index, paths) in [explicit_keys, resolved_keys].into_iter().enumerate() {
            if with_agent && index == 1 {
                methods.push(AuthMethod::Agent);
            }
            for path in paths {
                let normalized = crate::ssh_profiles::key_path_identity(path);
                if !seen.contains(&normalized) {
                    seen.push(normalized);
                    methods.push(AuthMethod::PrivateKey(path.clone()));
                }
            }
        }
        methods
    };

    match mode {
        SshAuthMode::Auto => {
            let Some(preferred) = auth_config.preferred_authentications.as_deref() else {
                let mut methods =
                    if auth_config.pubkey_authentication { key_methods(true) } else { Vec::new() };
                methods.extend([
                    AuthMethod::StoredPassword,
                    AuthMethod::KeyboardInteractive,
                    AuthMethod::PromptPassword,
                ]);
                return methods;
            };
            auto_plan_from_preferred(preferred, auth_config.pubkey_authentication, || {
                key_methods(true)
            })
        },
        SshAuthMode::Password => {
            // 一些 sshd/PAM 只公布 keyboard-interactive，即使提示本质上仍是
            // 登录密码。已输入的密码必须先复用到这个单提示流程，不能直接再
            // 弹一次系统凭据窗口。
            vec![
                AuthMethod::StoredPassword,
                AuthMethod::KeyboardInteractive,
                AuthMethod::PromptPassword,
            ]
        },
        SshAuthMode::PublicKey => key_methods(false),
        SshAuthMode::KeyboardInteractive => vec![AuthMethod::KeyboardInteractive],
    }
}

fn auto_plan_from_preferred(
    preferred: &[SshConfigAuthKind],
    pubkey_enabled: bool,
    key_methods: impl FnOnce() -> Vec<AuthMethod>,
) -> Vec<AuthMethod> {
    let mut methods = Vec::new();
    let mut keys = Some(key_methods);
    let mut password_emitted = false;
    let mut kbd_emitted = false;
    let has_password = preferred.contains(&SshConfigAuthKind::Password);

    for &kind in preferred {
        match kind {
            SshConfigAuthKind::PublicKey if pubkey_enabled => {
                if let Some(build) = keys.take() {
                    methods.extend(build());
                }
            },
            SshConfigAuthKind::PublicKey => {},
            SshConfigAuthKind::KeyboardInteractive if !kbd_emitted => {
                kbd_emitted = true;
                // 当配置同时允许 password 与 keyboard-interactive（含 OpenSSH 默认值
                // `publickey,keyboard-interactive,password`）时，先走 StoredPassword 以
                // 静默复用已存凭据，再由 remaining_methods 过滤掉服务端不支持的方法。
                if has_password && !password_emitted {
                    methods.push(AuthMethod::StoredPassword);
                    methods.push(AuthMethod::KeyboardInteractive);
                    methods.push(AuthMethod::PromptPassword);
                    password_emitted = true;
                } else {
                    methods.push(AuthMethod::KeyboardInteractive);
                }
            },
            SshConfigAuthKind::Password if !password_emitted => {
                password_emitted = true;
                methods.push(AuthMethod::StoredPassword);
                methods.push(AuthMethod::PromptPassword);
            },
            _ => {},
        }
    }
    methods
}

pub(super) fn method_allowed(remaining: &Option<MethodSet>, kind: MethodKind) -> bool {
    remaining.as_ref().is_none_or(|methods| methods.contains(&kind))
}

pub(super) fn attach_disconnect_reason(
    error: SessionError,
    disconnect_reason: &Arc<Mutex<Option<String>>>,
) -> SessionError {
    let reason = disconnect_reason.lock().ok().and_then(|guard| guard.clone());
    if let Some(reason) = reason
        && !reason.is_empty()
        && !error.to_string().contains(&reason)
    {
        return format!("服务器断开连接：{reason}").into();
    }
    error
}

/// Only the server's positive first-factor result can unlock a skipped
/// interactive step. A changed method list alone does not imply acceptance.
fn resume_interactive_after_password(result: &AuthResult, skipped: bool) -> bool {
    skipped
        && matches!(result, AuthResult::Failure {remaining_methods, partial_success: true}
        if remaining_methods.contains(&MethodKind::KeyboardInteractive))
}

#[test]
fn password_partial_success_can_resume_only_a_previously_skipped_interactive_step() {
    for (accepted, offered, skipped, resume) in [
        (true, true, true, true),
        (true, false, true, false),
        (true, true, false, false),
        (false, true, true, false),
    ] {
        let method = if offered { MethodKind::KeyboardInteractive } else { MethodKind::PublicKey };
        let result = AuthResult::Failure {
            remaining_methods: [method].as_slice().into(),
            partial_success: accepted,
        };
        assert_eq!(resume_interactive_after_password(&result, skipped), resume);
    }
    assert!(!resume_interactive_after_password(&AuthResult::Success, true));
}

pub(super) async fn authenticate(
    session: &mut ClientSession,
    destination: &SshDestination,
    profile: &crate::ssh_profiles::SshProfileAuth,
) -> Result<(), SessionError> {
    let mut remaining_methods = match lifecycle::authentication(
        "authentication response",
        session.authenticate_none(&destination.user),
    )
    .await?
    {
        AuthResult::Success => return Ok(()),
        AuthResult::Failure { remaining_methods, .. } => Some(remaining_methods),
    };

    let plan = authentication_plan_for_config(
        profile.auth,
        &profile.private_keys,
        &destination.identity_files,
        &destination.auth_config,
    );
    let key_count =
        plan.iter().filter(|method| matches!(method, AuthMethod::PrivateKey(_))).count();
    if profile.auth == crate::ssh_profiles::SshAuthMode::Auto && key_count >= 3 {
        warn!(
            "自动认证将尝试 {key_count} 把私钥；若服务器触发 MaxAuthTries，请在 SSH Profile 中明确指定密钥"
        );
    }

    let mut reusable_password = None;
    let mut loaded_stored_password = false;
    let mut stored_password_attempted = false;
    let mut password_accepted = false;
    let mut interactive_prompt_was_shown = false;
    let mut local_key_errors = Vec::new();
    let mut offered_keys = HashSet::new();
    let mut agent_attempt = None;
    let load_stored_password = |reusable: &mut Option<Vec<u8>>, loaded: &mut bool| {
        if !*loaded {
            *reusable = crate::ssh_credentials::load_stored_password(&destination.original)
                .unwrap_or_else(|error| {
                    warn!("Could not read saved SSH password; prompting instead: {error}");
                    None
                });
            *loaded = true;
        }
    };
    let mut pending_login = None;
    let mut deferred_interactive = false;
    let mut plan = std::collections::VecDeque::from(plan);
    let authenticated = loop {
        let Some(method) = plan.pop_front() else { break false };
        match method {
            AuthMethod::PrivateKey(path) => {
                if matches!(agent_attempt, Some(agent::Attempt::PartialSuccess { .. }))
                    || !method_allowed(&remaining_methods, MethodKind::PublicKey)
                {
                    continue;
                }
                if try_private_key(
                    session,
                    destination,
                    &path,
                    true,
                    &mut offered_keys,
                    &mut remaining_methods,
                    &mut local_key_errors,
                )
                .await?
                {
                    break true;
                }
            },
            AuthMethod::Agent => {
                if !method_allowed(&remaining_methods, MethodKind::PublicKey) {
                    continue;
                }
                let attempt = agent::authenticate(
                    session,
                    destination,
                    &profile.private_keys,
                    &mut offered_keys,
                    &mut remaining_methods,
                )
                .await?;
                if attempt == agent::Attempt::Authenticated {
                    break true;
                }
                agent_attempt = Some(attempt);
            },
            AuthMethod::StoredPassword => {
                if !method_allowed(&remaining_methods, MethodKind::Password) {
                    continue;
                }
                load_stored_password(&mut reusable_password, &mut loaded_stored_password);
                if let Some(password) = reusable_password.as_deref() {
                    stored_password_attempted = true;
                    let result =
                        authenticate_password(session, &destination.user, password).await?;
                    match result {
                        AuthResult::Success => break true,
                        AuthResult::Failure { remaining_methods: methods, partial_success } => {
                            remaining_methods = Some(methods);
                            password_accepted = partial_success;
                        },
                    }
                }
            },
            AuthMethod::KeyboardInteractive => {
                if !method_allowed(&remaining_methods, MethodKind::KeyboardInteractive) {
                    deferred_interactive = true;
                    continue;
                }
                if !password_accepted {
                    load_stored_password(&mut reusable_password, &mut loaded_stored_password);
                }
                let attempt = try_keyboard_interactive(
                    session,
                    destination,
                    reusable_password.as_deref(),
                    Some(profile.auth),
                    !password_accepted,
                )
                .await?;
                if let Some(methods) = attempt.remaining_methods {
                    remaining_methods = Some(methods);
                }
                stored_password_attempted |= attempt.used_password;
                password_accepted |= attempt.partial_success;
                interactive_prompt_was_shown |= attempt.prompted;
                if (attempt.success || attempt.partial_success) && attempt.pending_login.is_some() {
                    pending_login = attempt.pending_login;
                }
                if attempt.success {
                    break true;
                }
            },
            AuthMethod::PromptPassword => {
                // 同一轮里已经用过保存密码，或 keyboard-interactive 已经向用户
                // 问过一次，就直接报告失败。再次弹相同密码框只会制造重复认证
                // 尝试，严重时还会触发服务端 MaxAuthTries/限流。
                if !method_allowed(&remaining_methods, MethodKind::Password)
                    || stored_password_attempted
                    || interactive_prompt_was_shown
                {
                    continue;
                }
                if let Some((password, save)) =
                    prompt_secret(destination.original.clone(), None, true).await?
                {
                    let result =
                        authenticate_password(session, &destination.user, &password).await?;
                    if save
                        && matches!(
                            &result,
                            AuthResult::Success | AuthResult::Failure { partial_success: true, .. }
                        )
                    {
                        pending_login = Some(password);
                    }
                    if resume_interactive_after_password(&result, deferred_interactive) {
                        plan.push_front(AuthMethod::KeyboardInteractive);
                    }
                    match result {
                        AuthResult::Success => break true,
                        AuthResult::Failure { remaining_methods: methods, partial_success } => {
                            remaining_methods = Some(methods);
                            password_accepted = partial_success;
                        },
                    }
                }
            },
        }
    };
    clear_secret(&mut reusable_password);
    if authenticated {
        if let Some(password) = pending_login {
            crate::ssh_credentials::store_password(&destination.original, &password)?;
        }
        return Ok(());
    }

    // Merely loading a secret, or cancelling another factor, is not a password rejection.
    if stored_password_attempted && !password_accepted && !interactive_prompt_was_shown {
        if let Err(error) = crate::ssh_credentials::forget_password(&destination.original) {
            warn!("Could not remove rejected SSH password: {error}");
        }
    }
    Err(agent::with_diagnostic(
        auth_failure(profile.auth, key_count, &local_key_errors),
        agent_attempt.as_ref(),
    )
    .into())
}

/// 无人值守版认证沿用正式连接的计划；草稿密码只替代其中的保存密码。明确的
/// keyboard-interactive 密码问题可以复用已有密码；OTP 与「连接时询问」在这里
/// 跳过——测试不能弹框，也不能把真实的二次验证误报成配置错误。
pub(super) async fn test_authenticate(
    session: &mut ClientSession,
    destination: &SshDestination,
    request: &SshTestRequest,
) -> Result<(), SessionError> {
    let mut using_agent = false;
    match tokio::time::timeout(
        TEST_TIMEOUT,
        test_authentication_plan(session, destination, request, &mut using_agent),
    )
    .await
    {
        Ok(result) => result,
        Err(_) if using_agent => Err(agent::timed_out()),
        Err(_) => Err(format!("认证超时（{} 秒无响应）", TEST_TIMEOUT.as_secs()).into()),
    }
}

async fn test_authentication_plan(
    session: &mut ClientSession,
    destination: &SshDestination,
    request: &SshTestRequest,
    using_agent: &mut bool,
) -> Result<(), SessionError> {
    let mut remaining_methods = match session.authenticate_none(&destination.user).await? {
        AuthResult::Success => return Ok(()),
        AuthResult::Failure { remaining_methods, .. } => Some(remaining_methods),
    };
    let draft_password = request.password.as_deref().filter(|s| !s.is_empty()).map(str::as_bytes);
    let mut password_accepted = false;
    let plan = authentication_plan_for_config(
        request.auth,
        &request.private_keys,
        &destination.identity_files,
        &destination.auth_config,
    );
    let mut interactive_skipped = false;
    let mut stored_password = None;
    let mut loaded_stored_password = false;
    let mut local_key_errors = Vec::new();
    let mut offered_keys = HashSet::new();
    let mut credential_was_attempted = false;
    let mut agent_attempt = None;
    for method in plan {
        *using_agent = matches!(method, AuthMethod::Agent);
        match method {
            AuthMethod::PrivateKey(path) => {
                if matches!(agent_attempt, Some(agent::Attempt::PartialSuccess { .. }))
                    || !method_allowed(&remaining_methods, MethodKind::PublicKey)
                {
                    continue;
                }
                // allow_prompt=false：spawn_test 承诺绝不弹框，密钥口令也
                // 不例外——受口令保护且无已存口令的密钥记为本地问题。
                if try_private_key(
                    session,
                    destination,
                    &path,
                    false,
                    &mut offered_keys,
                    &mut remaining_methods,
                    &mut local_key_errors,
                )
                .await?
                {
                    clear_secret(&mut stored_password);
                    return Ok(());
                }
            },
            AuthMethod::Agent => {
                if !method_allowed(&remaining_methods, MethodKind::PublicKey) {
                    continue;
                }
                let attempt = agent::authenticate(
                    session,
                    destination,
                    &request.private_keys,
                    &mut offered_keys,
                    &mut remaining_methods,
                )
                .await?;
                if attempt == agent::Attempt::Authenticated {
                    return Ok(());
                }
                agent_attempt = Some(attempt);
            },
            AuthMethod::StoredPassword => {
                if !method_allowed(&remaining_methods, MethodKind::Password) {
                    continue;
                }
                if draft_password.is_none() && !loaded_stored_password {
                    stored_password =
                        crate::ssh_credentials::load_stored_password(&destination.original)?;
                    loaded_stored_password = true;
                }
                // Never fall back to a different saved credential after a bad draft.
                if let Some(password) = draft_password.or(stored_password.as_deref()) {
                    credential_was_attempted = true;
                    match authenticate_password(session, &destination.user, password).await? {
                        AuthResult::Success => {
                            clear_secret(&mut stored_password);
                            return Ok(());
                        },
                        AuthResult::Failure { remaining_methods: methods, partial_success } => {
                            remaining_methods = Some(methods);
                            password_accepted = partial_success;
                        },
                    }
                }
            },
            AuthMethod::KeyboardInteractive => {
                if !method_allowed(&remaining_methods, MethodKind::KeyboardInteractive) {
                    continue;
                }
                if draft_password.is_none() && !loaded_stored_password {
                    stored_password =
                        crate::ssh_credentials::load_stored_password(&destination.original)?;
                    loaded_stored_password = true;
                }
                let password = draft_password.or(stored_password.as_deref());
                let attempt = try_keyboard_interactive(
                    session,
                    destination,
                    password,
                    None,
                    !password_accepted,
                )
                .await?;
                if let Some(methods) = attempt.remaining_methods {
                    remaining_methods = Some(methods);
                }
                credential_was_attempted |= attempt.used_password;
                interactive_skipped |= attempt.prompt_required;
                if attempt.success {
                    clear_secret(&mut stored_password);
                    return Ok(());
                }
            },
            AuthMethod::PromptPassword => {
                // 已经拿草稿/存储密码试过时，继续弹框不会让这次“无人值守测试”
                // 更可信；直接报告认证失败。完全没有凭据时才说明正式连接需要询问。
                if method_allowed(&remaining_methods, MethodKind::Password) {
                    interactive_skipped |= !credential_was_attempted;
                }
            },
        }
    }
    clear_secret(&mut stored_password);
    let message = if !local_key_errors.is_empty() {
        format!("私钥无法使用：{}", local_key_errors.join("；"))
    } else if interactive_skipped {
        "服务器可达，但此配置需要连接时交互输入（密码/MFA），测试无法替你完成".into()
    } else {
        "认证未通过：请检查密码、私钥或服务器端授权".into()
    };
    Err(agent::with_diagnostic(message, agent_attempt.as_ref()).into())
}

pub(super) fn auth_failure(
    mode: crate::ssh_profiles::SshAuthMode,
    key_count: usize,
    local_key_errors: &[String],
) -> String {
    use crate::ssh_profiles::SshAuthMode;
    // 纯密钥模式下所有私钥都倒在本地时，服务器根本没见过密钥——报
    // 「服务器拒绝」是误导，直接报本地原因。
    if mode == SshAuthMode::PublicKey
        && !local_key_errors.is_empty()
        && local_key_errors.len() >= key_count
    {
        return format!("私钥无法使用：{}", local_key_errors.join("；"));
    }
    let message = match mode {
        SshAuthMode::Auto if key_count >= 3 => format!(
            "服务器拒绝了自动认证；已尝试 {key_count} 把私钥，可能触发 MaxAuthTries，请明确选择一把密钥"
        ),
        SshAuthMode::Auto => "服务器拒绝了所有可用的 SSH 认证方式".to_owned(),
        SshAuthMode::Password => "服务器拒绝了密码认证，未回退到其他认证方式".to_owned(),
        SshAuthMode::PublicKey if key_count == 0 => {
            "密钥认证没有可用的私钥，请选择私钥文件或配置 IdentityFile".to_owned()
        },
        SshAuthMode::PublicKey => "服务器拒绝了指定的私钥，未回退到密码认证".to_owned(),
        SshAuthMode::KeyboardInteractive => {
            "服务器拒绝了 keyboard-interactive 认证，未回退到密码认证".to_owned()
        },
    };
    if local_key_errors.is_empty() {
        message
    } else {
        format!("{message}（本地密钥问题：{}）", local_key_errors.join("；"))
    }
}

/// 判定私钥解析失败是否因为「密钥受口令保护」。russh 对 OpenSSH 加密容器和
/// PKCS#1 传统加密（DEK-Info）报 `KeyIsEncrypted`；PKCS#8 加密无口令时报的
/// 是 ASN.1 解码错误，只能靠 PEM 头识别。其余失败（格式不支持/文件损坏）
/// 绝不能当成「缺口令」——那会弹一个永远解不开的口令框。
pub(super) fn key_needs_passphrase(err: &russh::keys::Error, pem: &[u8]) -> bool {
    const PKCS8_ENCRYPTED_PREFIX: &[u8] = b"-----BEGIN ENCRYPTED ";
    const PKCS8_ENCRYPTED_SUFFIX: &[u8] = b"PRIVATE KEY-----";
    matches!(err, russh::keys::Error::KeyIsEncrypted)
        || pem.split(|byte| *byte == b'\n').any(|line| {
            line.strip_suffix(b"\r").unwrap_or(line).strip_prefix(PKCS8_ENCRYPTED_PREFIX)
                == Some(PKCS8_ENCRYPTED_SUFFIX)
        })
}

/// 用 `path` 的私钥认证一轮。密钥本地不可用（读取/解析/口令问题）返回
/// `Ok(false)` 让认证计划继续，同时把原因记入 `local_errors`——最终报错
/// 必须能区分「服务器拒绝了密钥」和「密钥根本没送出去」。
/// `allow_prompt=false`（测试连接）时绝不弹口令框。
async fn try_private_key(
    session: &mut ClientSession,
    destination: &SshDestination,
    path: &Path,
    allow_prompt: bool,
    offered_keys: &mut HashSet<Vec<u8>>,
    remaining_methods: &mut Option<MethodSet>,
    local_errors: &mut Vec<String>,
) -> Result<bool, SessionError> {
    let cert_path = PathBuf::from(format!("{}-cert.pub", path.display()));
    if !cert_path.is_file()
        && let Some(pub_blob) = agent::read_public_key_blob(path).await
        && offered_keys.contains(&pub_blob)
    {
        return Ok(false);
    }

    let private_key = match std::fs::read(path) {
        Ok(private_key) => private_key,
        Err(err) => {
            warn!("无法读取 SSH 私钥 {}: {err}", path.display());
            local_errors.push(format!("{}: 无法读取（{err}）", path.display()));
            return Ok(false);
        },
    };
    // 无口令解析优先：绝大多数密钥（含云厂商 .pem）在这里直接成功，全程
    // 零交互。只有确认密钥受口令保护才进入口令流程。
    let mut key = match russh::keys::load_secret_key(path, None) {
        Ok(key) => Some(key),
        Err(err) if key_needs_passphrase(&err, &private_key) => None,
        Err(err) => {
            warn!("SSH 私钥 {} 无法解析: {err}", path.display());
            local_errors.push(format!("{}: 无法解析（{err}）", path.display()));
            return Ok(false);
        },
    };

    if key.is_none() {
        let mut stored = crate::ssh_credentials::load_private_key_passphrase(&private_key)
            .unwrap_or_else(|error| {
                warn!("Could not read saved SSH key passphrase; prompting instead: {error}");
                None
            });
        key = stored
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|passphrase| russh::keys::load_secret_key(path, Some(passphrase)).ok());
        if key.is_none() && stored.is_some() {
            if let Err(error) = crate::ssh_credentials::forget_private_key_passphrase(&private_key)
            {
                warn!("Could not remove rejected SSH key passphrase: {error}");
            }
        }
        clear_secret(&mut stored);
    }

    if key.is_none() {
        if !allow_prompt {
            local_errors.push(format!("{}: 私钥受口令保护，测试无法替你输入口令", path.display()));
            return Ok(false);
        }
        let prompt = format!("密钥口令: {}", path.display());
        if let Some((mut passphrase, save)) = prompt_secret(prompt, None, true).await? {
            let text = zeroize::Zeroizing::new(String::from_utf8_lossy(&passphrase).into_owned());
            key = russh::keys::load_secret_key(path, Some(&text)).ok();
            if key.is_some() && save {
                crate::ssh_credentials::store_private_key_passphrase(&private_key, &passphrase)?;
            }
            passphrase.fill(0);
        }
        if key.is_none() {
            local_errors.push(format!("{}: 密钥口令不正确或已取消", path.display()));
        }
    }
    let Some(key) = key else { return Ok(false) };

    let key = Arc::new(key);
    if cert_path.is_file() {
        if let Ok(certificate) = russh::keys::load_openssh_certificate(&cert_path) {
            let cert_blob = certificate.to_bytes().ok();
            let already_offered =
                cert_blob.as_ref().is_some_and(|blob| !offered_keys.insert(blob.clone()));
            if !already_offered {
                match lifecycle::authentication(
                    "certificate authentication",
                    session.authenticate_openssh_cert(&destination.user, key.clone(), certificate),
                )
                .await?
                {
                    AuthResult::Success => return Ok(true),
                    AuthResult::Failure { remaining_methods: methods, .. } => {
                        *remaining_methods = Some(methods);
                        if !method_allowed(remaining_methods, MethodKind::PublicKey) {
                            return Ok(false);
                        }
                    },
                }
            }
        }
    }

    if let Ok(pub_blob) = key.public_key().to_bytes()
        && !offered_keys.insert(pub_blob)
    {
        return Ok(false);
    }

    let hash = rsa_hash_for(session, key.algorithm().is_rsa()).await;
    let key = PrivateKeyWithHashAlg::new(key, hash);
    match lifecycle::authentication(
        "public-key authentication",
        session.authenticate_publickey(&destination.user, key),
    )
    .await?
    {
        AuthResult::Success => Ok(true),
        AuthResult::Failure { remaining_methods: methods, .. } => {
            *remaining_methods = Some(methods);
            Ok(false)
        },
    }
}

pub(super) async fn rsa_hash_for(session: &ClientSession, rsa: bool) -> Option<HashAlg> {
    if !rsa {
        return None;
    }
    match lifecycle::network("server signature algorithms", session.best_supported_rsa_hash()).await
    {
        Ok(Some(hash)) => hash,
        _ => Some(HashAlg::Sha512),
    }
}

async fn authenticate_password(
    session: &mut ClientSession,
    user: &str,
    password: &[u8],
) -> Result<AuthResult, SessionError> {
    let password = String::from_utf8(password.to_vec())?;
    lifecycle::authentication(
        "password authentication",
        session.authenticate_password(user, password),
    )
    .await
}

async fn try_keyboard_interactive(
    session: &mut ClientSession,
    destination: &SshDestination,
    password: Option<&[u8]>,
    prompt_mode: Option<crate::ssh_profiles::SshAuthMode>,
    login_pending: bool,
) -> Result<KeyboardInteractiveAttempt, SessionError> {
    let mut attempt = KeyboardInteractiveAttempt::default();
    let mut state = lifecycle::authentication(
        "keyboard-interactive authentication",
        session.authenticate_keyboard_interactive_start(&destination.user, None::<String>),
    )
    .await?;
    for round in 0..=8 {
        match state {
            KeyboardInteractiveAuthResponse::Success => {
                attempt.success = true;
                return Ok(attempt);
            },
            KeyboardInteractiveAuthResponse::Failure { remaining_methods, partial_success } => {
                attempt.partial_success = partial_success;
                attempt.remaining_methods = Some(remaining_methods);
                return Ok(attempt);
            },
            KeyboardInteractiveAuthResponse::InfoRequest { name, instructions, prompts } => {
                // Consume the final result of round eight but never start a ninth.
                if round == 8 {
                    return Ok(attempt);
                }
                let mut responses = Vec::with_capacity(prompts.len());
                for prompt in prompts {
                    let login = login_pending
                        && !attempt.used_password
                        && !attempt.prompted
                        && !prompt.echo
                        && is_password_prompt(&prompt.prompt);
                    if login && let Some(password) = password {
                        attempt.used_password = true;
                        responses.push(std::str::from_utf8(password)?.to_owned());
                        continue;
                    }
                    let Some(mode) = prompt_mode else {
                        attempt.prompt_required = true;
                        return Ok(attempt);
                    };
                    let label = format!(
                        "{} - {} {} {}",
                        destination.original, name, instructions, prompt.prompt
                    );
                    attempt.prompted = true;
                    let allow_save =
                        login && mode != crate::ssh_profiles::SshAuthMode::KeyboardInteractive;
                    let Some((response, save)) = prompt_secret(label, None, allow_save).await?
                    else {
                        return Ok(attempt);
                    };
                    responses.push(std::str::from_utf8(&response)?.to_owned());
                    if allow_save && save {
                        attempt.pending_login = Some(response);
                    }
                }
                state = lifecycle::authentication(
                    "keyboard-interactive response",
                    session.authenticate_keyboard_interactive_respond(responses),
                )
                .await?;
            },
        }
    }
    Ok(attempt)
}

pub(super) fn is_password_prompt(prompt: &str) -> bool {
    crate::ssh_credentials::classify_prompt(prompt)
        == crate::ssh_credentials::AskpassPromptKind::Password
        || matches!(
            prompt.trim().trim_end_matches(':').to_ascii_lowercase().as_str(),
            "passphrase" | "enter passphrase"
        )
}

async fn prompt_secret(
    destination: String,
    initial: Option<Vec<u8>>,
    allow_save: bool,
) -> io::Result<Option<(zeroize::Zeroizing<Vec<u8>>, bool)>> {
    if crate::ssh_prompt::available() {
        let _initial = zeroize::Zeroizing::new(initial.unwrap_or_default());
        return crate::ssh_prompt::secret(
            destination,
            allow_save && crate::platform::credentials::can_store(),
        )
        .await;
    }
    tokio::task::spawn_blocking(move || {
        let initial = zeroize::Zeroizing::new(initial.unwrap_or_default());
        crate::ssh_credentials::prompt_password(&destination, Some(&initial), allow_save)
            .map(|response| response.map(|(value, save)| (zeroize::Zeroizing::new(value), save)))
    })
    .await
    .map_err(|err| io::Error::other(format!("凭据输入任务失败: {err}")))?
}

fn clear_secret(secret: &mut Option<Vec<u8>>) {
    if let Some(secret) = secret.as_mut() {
        secret.fill(0);
    }
    *secret = None;
}
