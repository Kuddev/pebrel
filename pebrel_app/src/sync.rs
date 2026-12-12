//! WebDAV 配置同步（docs/specs/003-webdav-sync.md）。
//!
//! 单文件 GET/PUT + ETag 乐观锁；内容先经端到端加密（Argon2id 派生 +
//! AES-256-GCM）再出境，服务器只见密文。同步集是白名单制：外观/交互
//! 标量 + `keybind=` 行 + SSH 地址簿 + 命令历史尾部；任何凭据永不入集
//! （SSH 密码在凭据管理器里，从不进设置文件）。网络与 KDF 都在 event
//! 层的后台 OS 线程阻塞完成（与 ai_assistant 同款模型）——不配置同步
//! 的用户一次也不会执行这里的任何加密代码，终端热路径零涉及。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use log::warn;

/// 同步配置文件（位于 `nebula_data_dir()`）。独立于被同步的
/// `nebula_settings.txt`——同步管道自身的配置不应被同步覆盖。
const CONFIG_FILE: &str = "pebrel_sync.txt";

/// 封包魔数 + 版本。改格式必须换魔数，旧客户端读到新包要能干脆报错。
const MAGIC: &[u8; 8] = b"NEBSYNC1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;

/// 同步的历史行数上限：约 200 KB 明文，符合「不大的东西才同步」。
const HISTORY_SYNC_CAP: usize = 2000;

/// 入集的 `nebula_settings.txt` 键（spec 003「同步集」）。SSH 三张表
/// 应用户要求入集（2026-07-28）——那是地址簿，不是凭据。用户裁定的
/// 排除项：自定义字体（本地文件，目标机器多半没有）、shell 与
/// startup_directory（机器相关）、background_image（本地路径）。
const SYNC_KEYS: &[&str] = &[
    "language",
    "theme",
    "app_icon",
    "follow_system_theme",
    "ghost",
    "accept",
    "font_size",
    "cursor_shape",
    "cursor_blink",
    "copy_on_select",
    "cjk_bold_regular",
    "fetch",
    "powerline",
    "keep_session",
    "restore_session",
    "resume_ai",
    "tray",
    "panel_resize",
    "sidebar_w",
    "drawer_w",
    "hosts_band",
    "opacity",
    "background",
    "background_image_opacity",
    "background_image_fit",
    "background_image_alignment",
    "background_image_cover_chrome",
    "pinned_hosts",
    "saved_hosts",
    "hidden_hosts",
];

/// 逗号列表语义的键：合并时求并集而不是整包覆盖——两台机器各自保存
/// 的 SSH 主机都要活下来（与键位的 combo 并集同一条设计裁定）。
const LIST_KEYS: &[&str] = &["pinned_hosts", "saved_hosts", "hidden_hosts"];

/// 客户端弱口令黑名单（硬拒绝，用户裁定 2026-07-28）。E2E 的强度短板
/// 在口令；123456 这类口令让加密形同虚设，宁可拒绝同步也不给虚假安全感。
const WEAK_PASSPHRASES: &[&str] = &[
    "123456",
    "1234567",
    "12345678",
    "123456789",
    "1234567890",
    "password",
    "password1",
    "qwerty",
    "qwertyuiop",
    "abc123",
    "111111",
    "000000",
    "654321",
    "666666",
    "888888",
    "letmein",
    "iloveyou",
    "admin",
    "admin123",
    "root",
    "passw0rd",
    "p@ssw0rd",
    "dragon",
    "monkey",
    "sunshine",
    "princess",
    "welcome",
    "shadow",
    "master",
    "qazwsx",
    "asdfgh",
    "zxcvbn",
    "asdfghjkl",
    "1q2w3e4r",
    "1qaz2wsx",
    "qwe123",
    "a123456",
    "123123",
    "121212",
    "112233",
    "159357",
    "147258",
    "789456",
    "woaini",
    "5201314",
    "nebula",
    "pebrel",
];

#[cfg(windows)]
mod credentials {
    /// Windows 凭据管理器里的条目名（`ssh_credentials` 的通用 DPAPI 存取）。
    pub(super) const PASSWORD_TARGET: &str = "Pebrel Sync WebDAV Password";
    pub(super) const PASSPHRASE_TARGET: &str = "Pebrel Sync Passphrase";
    /// 改名前保存的条目只读取，下次保存写到新名字下。
    pub(super) const LEGACY_PASSWORD_TARGET: &str = "Nebula Sync WebDAV Password";
    pub(super) const LEGACY_PASSPHRASE_TARGET: &str = "Nebula Sync Passphrase";

    pub(super) fn stored_secret(target: &str, legacy: &str) -> Option<Vec<u8>> {
        use crate::ssh_credentials::windows_store::load_secret;
        load_secret(target).ok().flatten().or_else(|| load_secret(legacy).ok().flatten())
    }
}

pub fn config_path() -> PathBuf {
    crate::display::nebula_data_dir().join(CONFIG_FILE)
}

/// `nebula_sync.txt` 的解析结果；文件缺失 = 未配置 = 两个动作都提示引导。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncConfig {
    pub url: String,
    pub username: String,
    pub allow_http: bool,
    pub auto_pull: bool,
}

impl SyncConfig {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(config_path()).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "url" => cfg.url = value.to_owned(),
                "username" => cfg.username = value.to_owned(),
                "allow_http" => cfg.allow_http = matches!(value, "1" | "true" | "on"),
                "auto_pull" => cfg.auto_pull = matches!(value, "1" | "true" | "on"),
                _ => {},
            }
        }
        cfg
    }

    pub fn configured(&self) -> bool {
        !self.url.is_empty()
    }

    /// 写回 `nebula_sync.txt`（设置页保存路径）。逐键重写但保留
    /// `allow_http`——那是手写豁免开关，UI 故意不给入口。
    pub fn save(&self) -> Result<(), String> {
        let text = format!(
            "url={}\nusername={}\nallow_http={}\nauto_pull={}\n",
            self.url.trim(),
            self.username.trim(),
            self.allow_http as u8,
            self.auto_pull as u8,
        );
        std::fs::write(config_path(), text).map_err(|err| format!("写入同步配置失败：{err}"))
    }
}

// ---- 设置页的凭据存取（Windows 凭据管理器；其余平台用环境变量） ----

/// WebDAV 密码是否已可用（凭据管理器或环境变量任一即可）。
pub fn has_password() -> bool {
    webdav_password().is_some()
}

pub fn has_passphrase() -> bool {
    sync_passphrase().is_some()
}

#[cfg(windows)]
pub fn store_password(username: &str, secret: &str) -> Result<(), String> {
    crate::ssh_credentials::windows_store::save_secret(
        credentials::PASSWORD_TARGET,
        username,
        secret.trim().as_bytes(),
    )
    .map_err(|err| format!("保存到凭据管理器失败：{err}"))
}

/// E2E 口令入库前先过弱口令闸——拒绝的口令连凭据管理器都不该进，
/// 否则「保存成功」和「同步被拒」会互相矛盾。
#[cfg(windows)]
pub fn store_passphrase(username: &str, secret: &str) -> Result<(), String> {
    let webdav = webdav_password().unwrap_or_default();
    if let Some(reason) = passphrase_weakness(secret.trim(), username, &webdav) {
        return Err(reason.to_owned());
    }
    crate::ssh_credentials::windows_store::save_secret(
        credentials::PASSPHRASE_TARGET,
        username,
        secret.trim().as_bytes(),
    )
    .map_err(|err| format!("保存到凭据管理器失败：{err}"))
}

#[cfg(not(windows))]
pub fn store_password(_username: &str, _secret: &str) -> Result<(), String> {
    Err("此平台请设环境变量 PEBREL_WEBDAV_PASSWORD".to_owned())
}

#[cfg(not(windows))]
pub fn store_passphrase(_username: &str, _secret: &str) -> Result<(), String> {
    Err("此平台请设环境变量 PEBREL_SYNC_PASSPHRASE".to_owned())
}

/// WebDAV 密码：环境变量 → Windows 凭据管理器。明文永不落盘。
fn webdav_password() -> Option<String> {
    if let Ok(password) = std::env::var("PEBREL_WEBDAV_PASSWORD") {
        if !password.trim().is_empty() {
            return Some(password.trim().to_owned());
        }
    }
    #[cfg(windows)]
    if let Some(secret) = credentials::stored_secret(
        credentials::PASSWORD_TARGET,
        credentials::LEGACY_PASSWORD_TARGET,
    ) {
        return String::from_utf8(secret).ok();
    }
    None
}

/// E2E 口令：环境变量 → Windows 凭据管理器。没有口令绝不上传。
fn sync_passphrase() -> Option<String> {
    if let Ok(passphrase) = std::env::var("PEBREL_SYNC_PASSPHRASE") {
        if !passphrase.trim().is_empty() {
            return Some(passphrase.trim().to_owned());
        }
    }
    #[cfg(windows)]
    if let Some(secret) = credentials::stored_secret(
        credentials::PASSPHRASE_TARGET,
        credentials::LEGACY_PASSPHRASE_TARGET,
    ) {
        return String::from_utf8(secret).ok();
    }
    None
}

/// 弱口令闸（硬拒绝）。返回 Some(原因) = 拒绝同步。
/// 与 WebDAV 密码相同也拒绝：服务商能验证那个密码，等于能派生密钥，
/// 端到端就破功了。
fn passphrase_weakness(
    passphrase: &str,
    username: &str,
    webdav_password: &str,
) -> Option<&'static str> {
    if passphrase.chars().count() < 8 {
        return Some("同步口令太短（至少 8 个字符）");
    }
    let lower = passphrase.to_lowercase();
    if WEAK_PASSPHRASES.contains(&lower.as_str()) {
        return Some("同步口令在常见弱口令表里，请换一个");
    }
    if !username.is_empty() && lower == username.to_lowercase() {
        return Some("同步口令不能与 WebDAV 用户名相同");
    }
    if passphrase == webdav_password {
        return Some("同步口令不能与 WebDAV 密码相同（服务商可解密，端到端失效）");
    }
    None
}

// ---- 封包与加密 ----

/// Argon2id 密钥派生，锁定最低推荐档 m=19 MiB、t=2、p=1（用户裁定
/// 2026-07-28：SSH 地址簿与命令历史属高危隐私，必须认真加密；性能上
/// 只在同步动作的后台线程跑 ~0.1s/19 MiB 瞬时，可以上，但克制——
/// 参数取下限、不做档位配置、不做算法协商，加密全部关在本模块）。
fn derive_key(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let params = argon2::Params::new(19_456, 2, 1, Some(32))
        .map_err(|err| format!("argon2 params: {err}"))?;
    let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|err| format!("argon2: {err}"))?;
    Ok(key)
}

/// 明文 → `NEBSYNC1 | salt | nonce | ciphertext`。每次封包新 salt/nonce。
fn seal(plaintext: &[u8], passphrase: &str) -> Result<Vec<u8>, String> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut salt).map_err(|err| format!("rng: {err}"))?;
    getrandom::fill(&mut nonce).map_err(|err| format!("rng: {err}"))?;
    let key = derive_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new((&key).into());
    let ciphertext = cipher
        .encrypt(&Nonce::try_from(&nonce[..]).expect("nonce 长度固定"), plaintext)
        .map_err(|_| "加密失败".to_owned())?;
    let mut packet = Vec::with_capacity(MAGIC.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    packet.extend_from_slice(MAGIC);
    packet.extend_from_slice(&salt);
    packet.extend_from_slice(&nonce);
    packet.extend_from_slice(&ciphertext);
    Ok(packet)
}

/// 封包 → 明文。口令错误与包损坏都表现为 GCM 认证失败，同一句人话。
fn open_packet(packet: &[u8], passphrase: &str) -> Result<Vec<u8>, String> {
    if packet.len() < MAGIC.len() + SALT_LEN + NONCE_LEN || &packet[..MAGIC.len()] != MAGIC {
        return Err("远端文件不是 Pebrel 同步包（或版本不兼容）".to_owned());
    }
    let salt = &packet[MAGIC.len()..MAGIC.len() + SALT_LEN];
    let nonce = &packet[MAGIC.len() + SALT_LEN..MAGIC.len() + SALT_LEN + NONCE_LEN];
    let ciphertext = &packet[MAGIC.len() + SALT_LEN + NONCE_LEN..];
    let key = derive_key(passphrase, salt)?;
    let cipher = Aes256Gcm::new((&key).into());
    cipher
        .decrypt(&Nonce::try_from(nonce).expect("nonce 长度已由封包头校验"), ciphertext)
        .map_err(|_| "解密失败：同步口令不一致或文件损坏".to_owned())
}

// ---- payload ----

/// 一台设备的同步内容快照。合并语义：标量整包新者胜；键位按 combo、
/// 主机表按逗号项、历史按整行——求并集，冲突取新方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPayload {
    pub modified: u64,
    pub device: String,
    pub settings: Vec<(String, String)>,
    pub keybinds: Vec<(String, String)>,
    pub history: Vec<String>,
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".into())
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 从 `nebula_settings.txt` 原文筛出同步集（历史另行读取）。
fn payload_from_settings_text(text: &str, modified: u64, history: Vec<String>) -> SyncPayload {
    // Match RawSettings' last entry, including an explicit empty value.
    let mut values = HashMap::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if let Some(&name) = SYNC_KEYS.iter().find(|name| name.eq_ignore_ascii_case(key)) {
            values.insert(name, value.trim());
        }
    }
    let settings = SYNC_KEYS
        .iter()
        .filter_map(|&key| values.get(key).map(|&value| (key.to_owned(), value.to_owned())))
        .collect();
    let keybinds = pebrel_settings::keybind_pairs_from_text(text)
        .into_iter()
        .map(|(combo, action)| (combo.to_lowercase(), action))
        .collect();
    SyncPayload { modified, device: device_name(), settings, keybinds, history }
}

fn payload_to_json(payload: &SyncPayload) -> Vec<u8> {
    let settings: serde_json::Map<String, serde_json::Value> = payload
        .settings
        .iter()
        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
        .collect();
    serde_json::json!({
        "version": 1,
        "modified": payload.modified,
        "device": payload.device,
        "settings": settings,
        "keybinds": payload.keybinds,
        "history": payload.history,
    })
    .to_string()
    .into_bytes()
}

fn payload_from_json(bytes: &[u8]) -> Result<SyncPayload, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|err| format!("同步包内容损坏：{err}"))?;
    let modified = value["modified"].as_u64().unwrap_or(0);
    let device = value["device"].as_str().unwrap_or("unknown").to_owned();
    let mut settings = Vec::new();
    if let Some(map) = value["settings"].as_object() {
        for (key, val) in map {
            // 白名单在读取侧再过滤一次：远端旧版本或恶意包都不能借同步
            // 写进机器相关键（shell=evil.exe 这类）。
            if SYNC_KEYS.contains(&key.as_str())
                && let Some(text) = val.as_str()
                && !text.contains(['\r', '\n'])
            {
                settings.push((key.clone(), text.to_owned()));
            }
        }
    }
    let mut keybinds = Vec::new();
    if let Some(list) = value["keybinds"].as_array() {
        for entry in list {
            if let (Some(combo), Some(action)) = (entry[0].as_str(), entry[1].as_str())
                && !combo.contains(['\r', '\n', ':'])
                && !action.contains(['\r', '\n'])
                && !combo.trim().is_empty()
                && !action.trim().is_empty()
            {
                keybinds.push((combo.trim().to_lowercase(), action.trim().to_owned()));
            }
        }
    }
    let history = value["history"]
        .as_array()
        .map(|list| list.iter().filter_map(|v| v.as_str()).map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    Ok(SyncPayload { modified, device, settings, keybinds, history })
}

/// 逗号列表并集：新方顺序优先，旧方补差，去重去空。
fn merge_list(newer: &str, older: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for item in newer.split(',').chain(older.split(',')) {
        let item = item.trim();
        if !item.is_empty() && !seen.contains(&item) {
            seen.push(item);
        }
    }
    seen.join(",")
}

fn history_timestamp(line: &str) -> u64 {
    serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|value| value["ts"].as_u64())
        .unwrap_or(0)
}

/// 历史整行去重并集，按 ts 升序（保 load 的 newest-last 语义），cap 取最新。
fn merge_history(a: &[String], b: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let unique =
        a.iter().chain(b).filter(|&line| seen.insert(line)).map(|line| (None, line.as_str()));
    crate::nebula_history::newest_sync_records(unique, HISTORY_SYNC_CAP)
}

/// 类型感知合并（spec 003）。
pub fn merge(local: &SyncPayload, remote: &SyncPayload) -> SyncPayload {
    let (newer, older) =
        if remote.modified >= local.modified { (remote, local) } else { (local, remote) };
    let mut keybind_map: HashMap<String, String> = HashMap::new();
    for (combo, action) in older.keybinds.iter().chain(newer.keybinds.iter()) {
        keybind_map.insert(combo.clone(), action.clone());
    }
    let mut keybinds: Vec<(String, String)> = keybind_map.into_iter().collect();
    keybinds.sort();
    let mut settings = newer.settings.clone();
    for (key, older_val) in &older.settings {
        match settings.iter_mut().find(|(k, _)| k == key) {
            Some((k, v)) if LIST_KEYS.contains(&k.as_str()) => *v = merge_list(v, older_val),
            Some(_) => {},
            None => settings.push((key.clone(), older_val.clone())),
        }
    }
    SyncPayload {
        modified: newer.modified.max(older.modified),
        device: newer.device.clone(),
        settings,
        keybinds,
        history: merge_history(&older.history, &newer.history),
    }
}

/// 把合并结果写回 `nebula_settings.txt` 原文：白名单键行替换、`keybind=`
/// 行整体重写，其余（shell、目录、字体……）原样保留。
pub fn apply_to_settings_text(payload: &SyncPayload, current: &str) -> String {
    let updates: Vec<_> =
        payload.settings.iter().map(|(key, value)| (key.as_str(), value.clone())).collect();
    let updated = pebrel_settings::apply_updates(current, &updates);
    pebrel_settings::apply_keybinds(&updated, &payload.keybinds)
}

// ---- 本地文件 ----

fn settings_file_path() -> PathBuf {
    pebrel_settings::settings_path()
}

fn history_file_path(file_name: &str) -> PathBuf {
    crate::display::nebula_data_dir().join(file_name)
}

fn read_local_text(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(format!("读取同步文件失败：{}：{err}", path.display())),
    }
}

/// Reading preferences is not a local edit. Use the same open file for the
/// timestamp and the text, even if the path is replaced during the read.
fn read_settings_snapshot(path: &std::path::Path) -> Result<(String, u64), String> {
    let error = |err: std::io::Error| format!("读取同步文件失败：{}：{err}", path.display());
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok((String::new(), 0)),
        Err(err) => return Err(error(err)),
    };
    let modified = file.metadata().and_then(|meta| meta.modified()).map_err(error)?;
    let text = std::io::read_to_string(file).map_err(error)?;
    Ok((text, modified.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()))
}

fn read_history_files() -> Result<Vec<(&'static str, String)>, String> {
    crate::nebula_history::history_file_names()
        .into_iter()
        .map(|name| Ok((name, read_local_text(&history_file_path(name))?)))
        .collect()
}

/// Only the transport payload is capped. Local files also own older uses.
fn history_tail(files: &[(&str, String)]) -> Vec<String> {
    let lines =
        files.iter().flat_map(|(name, text)| text.lines().map(move |line| (Some(*name), line)));
    crate::nebula_history::newest_sync_records(lines, HISTORY_SYNC_CAP)
}

fn history_with_imports(current: &str, incoming: Vec<&str>) -> Option<String> {
    // Track only the bounded sync side. Identical local records can be distinct
    // submissions in the same second and contribute separately to ranking.
    let mut missing: HashSet<_> = incoming.iter().copied().collect();
    for line in current.lines() {
        missing.remove(line);
    }
    if missing.is_empty() {
        return None;
    }
    let additions = incoming.into_iter().filter(|line| missing.remove(line));
    let mut records: Vec<_> = current.lines().chain(additions).collect();
    records.sort_by_cached_key(|line| history_timestamp(line));
    let mut text = records.join("\n");
    text.push('\n');
    Some(text)
}

fn write_history(files: &[(&str, String)], lines: &[String]) -> Result<bool, String> {
    let mut categories: HashMap<&'static str, Vec<&str>> = HashMap::new();
    for line in lines {
        let Some(file_name) = crate::nebula_history::record_category_file(line) else { continue };
        categories.entry(file_name).or_default().push(line);
    }
    let mut changed = false;
    for (name, current) in files {
        let Some(incoming) = categories.remove(*name) else { continue };
        let Some(text) = history_with_imports(current, incoming) else { continue };
        let path = history_file_path(name);
        if read_local_text(&path)? != *current {
            return Err("同步期间本地历史已更改，请重试".into());
        }
        std::fs::write(path, text).map_err(|err| format!("写入历史失败：{err}"))?;
        changed = true;
    }
    Ok(changed)
}

// ---- 网络 ----

struct Remote {
    payload: Option<SyncPayload>,
    etag: Option<String>,
}

fn agent() -> ureq::Agent {
    ureq::config::Config::builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .new_agent()
}

fn basic_auth(cfg: &SyncConfig, password: &str) -> String {
    use base64::Engine as _;
    let raw = format!("{}:{password}", cfg.username);
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(raw))
}

fn fetch_remote(cfg: &SyncConfig, password: &str, passphrase: &str) -> Result<Remote, String> {
    let mut response = agent()
        .get(&cfg.url)
        .header("Authorization", &basic_auth(cfg, password))
        .call()
        .map_err(|err| format!("连接失败：{err}"))?;
    match response.status().as_u16() {
        200 => {
            let etag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let body =
                response.body_mut().read_to_vec().map_err(|err| format!("读取远端失败：{err}"))?;
            let payload = payload_from_json(&open_packet(&body, passphrase)?)?;
            Ok(Remote { payload: Some(payload), etag })
        },
        404 => Ok(Remote { payload: None, etag: None }),
        401 | 403 => Err("认证失败：检查 WebDAV 用户名/密码".to_owned()),
        status => Err(format!("远端返回 HTTP {status}")),
    }
}

/// PUT 封包；`etag` 是乐观锁（None = 要求远端不存在）。412 表示并发写。
fn put_remote(
    cfg: &SyncConfig,
    password: &str,
    packet: &[u8],
    etag: Option<&str>,
) -> Result<bool, String> {
    let mut request = agent().put(&cfg.url).header("Authorization", &basic_auth(cfg, password));
    request = match etag {
        Some(etag) => request.header("If-Match", etag),
        None => request.header("If-None-Match", "*"),
    };
    let response = request.send(packet).map_err(|err| format!("上传失败：{err}"))?;
    match response.status().as_u16() {
        200 | 201 | 204 => Ok(true),
        412 => Ok(false),
        401 | 403 => Err("认证失败：检查 WebDAV 用户名/密码".to_owned()),
        status => Err(format!("远端返回 HTTP {status}")),
    }
}

fn preflight() -> Result<(SyncConfig, String, String), String> {
    let cfg = SyncConfig::load();
    if !cfg.configured() {
        return Err(format!("未配置：在 {} 写入 url= 与 username=", config_path().display()));
    }
    if !cfg.url.starts_with("https://") && !cfg.allow_http {
        return Err("已拒绝：url 不是 HTTPS（自建内网服务可写 allow_http=1 豁免）".to_owned());
    }
    let password =
        webdav_password().ok_or("缺少 WebDAV 密码：设 PEBREL_WEBDAV_PASSWORD 环境变量")?;
    let passphrase =
        sync_passphrase().ok_or("缺少端到端加密口令：设 PEBREL_SYNC_PASSPHRASE 环境变量")?;
    if let Some(reason) = passphrase_weakness(&passphrase, &cfg.username, &password) {
        return Err(format!("已拒绝同步：{reason}"));
    }
    Ok((cfg, password, passphrase))
}

/// 一次同步动作的结果；`history_changed` 提示 event 层热加载历史。
pub struct SyncOutcome {
    pub message: String,
    pub history_changed: bool,
}

fn local_payload() -> Result<(SyncPayload, String), String> {
    let (text, modified) = read_settings_snapshot(&settings_file_path())?;
    let payload = payload_from_settings_text(&text, modified, history_tail(&read_history_files()?));
    Ok((payload, text))
}

/// 合并结果落盘（settings + 历史），返回历史是否变化。
fn apply_local(
    merged: &SyncPayload,
    current_text: &str,
    current_history: &[String],
) -> Result<bool, String> {
    // 先核对合并依据，避免把网络等待期间的新命令删掉或把已清空的历史写回。
    let files = read_history_files()?;
    if history_tail(&files) != current_history {
        return Err("同步期间本地历史已更改，请重试".into());
    }
    let path = settings_file_path();
    if read_local_text(&path)? != current_text {
        return Err("同步期间本地设置已更改，请重试".into());
    }
    let new_text = apply_to_settings_text(merged, current_text);
    if new_text != current_text {
        std::fs::write(path, new_text).map_err(|err| format!("写入设置失败：{err}"))?;
    }
    if merged.history != current_history {
        return write_history(&files, &merged.history);
    }
    Ok(false)
}

/// 推送：本地 → 远端（412 时先合并再重试一次）。阻塞，跑在后台线程。
pub fn push() -> Result<SyncOutcome, String> {
    let (cfg, password, passphrase) = preflight()?;
    let (mut local, text) = local_payload()?;
    let remote = fetch_remote(&cfg, &password, &passphrase)?;
    let mut history_changed = false;
    if let Some(remote_payload) = &remote.payload {
        // 远端有别台机器的更新：先并进来，推上去的是合并结果，绝不覆盖。
        let merged = merge(&local, remote_payload);
        history_changed = apply_local(&merged, &text, &local.history)?;
        local = merged;
    } else {
        // 空远端不走写回检查，首次上传也要反映等待期间追加或清空的历史。
        local = local_payload()?.0;
    }
    local.modified = now_unix();
    local.device = device_name();
    let packet = seal(&payload_to_json(&local), &passphrase)?;
    if put_remote(&cfg, &password, &packet, remote.etag.as_deref())? {
        return Ok(SyncOutcome {
            message: format!(
                "同步已推送（{} 项设置、{} 条键位、{} 条历史）",
                local.settings.len(),
                local.keybinds.len(),
                local.history.len()
            ),
            history_changed,
        });
    }
    // 412：拉最新、再并一次、重试一次。仍冲突就把决定权还给用户。
    let fresh = fetch_remote(&cfg, &password, &passphrase)?;
    // 重试要使用当前磁盘内容；保留首次推送时间，不因等待而提高本地优先级。
    let (mut current, text) = local_payload()?;
    current.modified = local.modified;
    if let Some(remote_payload) = &fresh.payload {
        local = merge(&current, remote_payload);
        history_changed = apply_local(&local, &text, &current.history)? || history_changed;
    } else {
        local = current;
    }
    let packet = seal(&payload_to_json(&local), &passphrase)?;
    if put_remote(&cfg, &password, &packet, fresh.etag.as_deref())? {
        Ok(SyncOutcome {
            message: "同步已推送（已并入远端并发修改）".to_owned(), history_changed
        })
    } else {
        Err("远端持续变化，稍后再试".to_owned())
    }
}

/// 拉取：远端 → 本地。settings 写回后由 mtime 监视自动生效；历史变化
/// 由调用方（event 层）热加载。
pub fn pull() -> Result<SyncOutcome, String> {
    let (cfg, password, passphrase) = preflight()?;
    let remote = fetch_remote(&cfg, &password, &passphrase)?;
    let Some(remote_payload) = remote.payload else {
        return Ok(SyncOutcome {
            message: "远端为空：先在这台机器推送一次".to_owned(),
            history_changed: false,
        });
    };
    let (local, text) = local_payload()?;
    let merged = merge(&local, &remote_payload);
    let settings_before = apply_to_settings_text(&merged, &text) != text;
    let history_changed = apply_local(&merged, &text, &local.history)?;
    if !settings_before && !history_changed {
        return Ok(SyncOutcome {
            message: "已是最新（与远端一致）".to_owned(), history_changed
        });
    }
    Ok(SyncOutcome {
        message: format!(
            "已拉取 {} 的设置（{} 条键位、{} 条历史）",
            remote_payload.device,
            merged.keybinds.len(),
            merged.history.len()
        ),
        history_changed,
    })
}

/// 启动自动拉取的守门：配置齐全且 `auto_pull=1` 才值得起线程。不配置
/// 同步的用户在这里一次文件读后就此打住——加密代码永不执行。
pub fn auto_pull_enabled() -> bool {
    let cfg = SyncConfig::load();
    cfg.configured() && cfg.auto_pull && webdav_password().is_some() && sync_passphrase().is_some()
}

pub fn warn_result<T>(result: &Result<T, String>) {
    if let Err(err) = result {
        warn!("sync: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_roundtrip_and_wrong_passphrase() {
        let packet = seal(b"hello nebula", "correct horse").unwrap();
        assert_eq!(&packet[..8], b"NEBSYNC1");
        assert_eq!(open_packet(&packet, "correct horse").unwrap(), b"hello nebula");
        assert!(open_packet(&packet, "wrong").is_err());
        assert!(open_packet(b"garbage", "correct horse").is_err());
    }

    #[test]
    fn payload_respects_whitelist() {
        let text = "theme=nebula-dark\nshell=pwsh\nstartup_directory=C:\\x\nfont_family=Maple\nsaved_hosts=root@10.0.0.1\nkeybind=ctrl+shift+t:CreateNewTab\nopacity=0.95\n";
        let payload = payload_from_settings_text(text, 1, Vec::new());
        let keys: Vec<&str> = payload.settings.iter().map(|(k, _)| k.as_str()).collect();
        assert!(keys.contains(&"theme"));
        assert!(keys.contains(&"opacity"));
        // 用户裁定入集：SSH 地址簿。
        assert!(keys.contains(&"saved_hosts"));
        // 用户裁定排除：自定义字体、机器相关键。
        assert!(!keys.contains(&"font_family"));
        assert!(!keys.contains(&"shell"));
        assert!(!keys.contains(&"startup_directory"));
        assert_eq!(payload.keybinds, vec![("ctrl+shift+t".to_owned(), "CreateNewTab".to_owned())]);
    }

    #[test]
    fn sync_uses_the_effective_scalar_and_replaces_all_keybind_spellings_once() {
        let current = "# keep\nshell=pwsh\n\ntheme=old\n THEME = recent\nopacity=1\nOpacity=\n\
                       keybind = F1:First\n KEYBIND = F2:Second\nkeybind=:invalid\n";
        let local = payload_from_settings_text(current, 1, Vec::new());
        let exported = payload_from_json(&payload_to_json(&local)).unwrap();
        let effective = pebrel_settings::RawSettings::from_text(current);
        assert_eq!(exported.settings.len(), 2);
        assert!(
            exported
                .settings
                .contains(&("theme".into(), effective.value("theme").unwrap().to_owned()))
        );
        assert!(exported.settings.contains(&("opacity".into(), String::new())));
        assert_eq!(
            exported.keybinds,
            [("f1".into(), "First".into()), ("f2".into(), "Second".into())]
        );

        let remote = payload_from_json(
            br#"{"modified":2,"settings":{"theme":"merged"},"keybinds":[["F1","Latest"]]}"#,
        )
        .unwrap();
        let merged = merge(&exported, &remote);
        let applied = apply_to_settings_text(&merged, current);
        assert_eq!(
            applied,
            "# keep\nshell=pwsh\n\ntheme=merged\nopacity=\nkeybind=f1:Latest\nkeybind=f2:Second\n"
        );
        assert_eq!(
            pebrel_settings::RawSettings::from_text(&applied).value("theme"),
            Some("merged")
        );
        assert_eq!(pebrel_settings::keybind_pairs_from_text(&applied), merged.keybinds);
        assert_eq!(apply_to_settings_text(&merged, &applied), applied);
    }

    #[test]
    fn remote_settings_only_accept_single_line_fields() {
        let payload = payload_from_json(
            br#"{
            "settings":{"theme":"a\nb","ghost":"0","language":"c\rd"},
            "keybinds":[["A\nB","Copy"],["C","Line\rBreak"],["D:E","Copy"],[" ","Paste"],
                ["F4"," "],[" F5 "," Action:argument "]]
        }"#,
        )
        .unwrap();
        assert_eq!(payload.settings, [("ghost".into(), "0".into())]);
        assert_eq!(payload.keybinds, [("f5".into(), "Action:argument".into())]);
    }

    #[test]
    fn json_roundtrip() {
        let payload = SyncPayload {
            modified: 1_800_000_000,
            device: "PC-A".into(),
            settings: vec![("theme".into(), "nebula-dark".into())],
            keybinds: vec![("ctrl+shift+t".into(), "CreateNewTab".into())],
            history: vec![r#"{"ts":1,"cwd":"C:\\","cmd":"cargo build"}"#.into()],
        };
        let bytes = payload_to_json(&payload);
        assert_eq!(payload_from_json(&bytes).unwrap(), payload);
    }

    #[test]
    fn remote_payload_cannot_smuggle_machine_keys() {
        // 恶意/旧版远端包里带 shell：读取侧白名单必须丢弃。
        let json = br#"{"version":1,"modified":9,"device":"evil","settings":{"theme":"x","shell":"evil.exe","font_family":"Evil"},"keybinds":[],"history":[]}"#;
        let payload = payload_from_json(json).unwrap();
        let keys: Vec<&str> = payload.settings.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["theme"]);
    }

    #[test]
    fn merge_scalars_lists_keybinds_history() {
        let local = SyncPayload {
            modified: 100,
            device: "A".into(),
            settings: vec![
                ("theme".into(), "old".into()),
                ("saved_hosts".into(), "a@1,b@2".into()),
            ],
            keybinds: vec![
                ("ctrl+shift+t".into(), "CreateNewTab".into()),
                ("f5".into(), "SplitRight".into()),
            ],
            history: vec![
                r#"{"ts":10,"cmd":"ls"}"#.into(),
                r#"{"ts":30,"cmd":"cargo test"}"#.into(),
            ],
        };
        let remote = SyncPayload {
            modified: 200,
            device: "B".into(),
            settings: vec![
                ("theme".into(), "new".into()),
                ("saved_hosts".into(), "b@2,c@3".into()),
            ],
            keybinds: vec![("ctrl+shift+t".into(), "SplitDown".into())],
            history: vec![r#"{"ts":20,"cmd":"git st"}"#.into()],
        };
        let merged = merge(&local, &remote);
        // 标量新者胜；列表并集（新方顺序优先）。
        assert!(merged.settings.contains(&("theme".to_owned(), "new".to_owned())));
        assert!(merged.settings.contains(&("saved_hosts".to_owned(), "b@2,c@3,a@1".to_owned())));
        // 键位并集 + 同 combo 新者胜。
        assert!(merged.keybinds.contains(&("ctrl+shift+t".to_owned(), "SplitDown".to_owned())));
        assert!(merged.keybinds.contains(&("f5".to_owned(), "SplitRight".to_owned())));
        // 历史整行并集按 ts 排序。
        assert_eq!(
            merged.history,
            vec![
                r#"{"ts":10,"cmd":"ls"}"#.to_owned(),
                r#"{"ts":20,"cmd":"git st"}"#.to_owned(),
                r#"{"ts":30,"cmd":"cargo test"}"#.to_owned(),
            ]
        );
    }

    #[test]
    fn reading_settings_does_not_make_older_preferences_win_a_merge() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.txt");
        assert_eq!(read_settings_snapshot(&path).unwrap(), (String::new(), 0));
        let at = 1_700_000_000;
        let remote = payload_from_settings_text("theme=remote\nkeybind=F1:remote\n", at, vec![]);
        for (modified, expected) in [(at - 60, "remote"), (at, "remote"), (at + 60, "local")] {
            std::fs::write(&path, "theme=local\nkeybind=F1:local\n").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(modified))
                .unwrap();
            let (text, timestamp) = read_settings_snapshot(&path).unwrap();
            assert_eq!(timestamp, modified);
            let local = payload_from_settings_text(&text, timestamp, vec![]);
            let merged = merge(&local, &remote);
            assert_eq!(merged.settings[0].1, expected);
            assert_eq!(merged.keybinds[0].1, expected);
        }
    }

    #[test]
    fn sync_rejects_unreadable_inputs_and_changed_settings_before_writing() {
        const CHILD: &str = "PEBREL_TEST_SYNC_LOCAL_INPUTS";
        if std::env::var_os(CHILD).is_none() {
            let directory = tempfile::tempdir().unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("sync_rejects_unreadable_inputs_and_changed_settings_before_writing")
                .env(CHILD, directory.path())
                .env("PEBREL_CONFIG_DIR", directory.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            return;
        }
        let directory = PathBuf::from(std::env::var_os(CHILD).unwrap());
        let settings = settings_file_path();
        let history = history_file_path(crate::nebula_history::LOCAL_HISTORY_FILE);
        assert_eq!(settings.parent(), Some(directory.as_path()));
        assert_eq!(history.parent(), Some(directory.as_path()));
        assert!(!settings.exists());
        for name in crate::nebula_history::history_file_names() {
            assert!(!history_file_path(name).exists());
        }
        let (mut merged, text) = local_payload().unwrap();
        merged.settings.push(("theme".into(), "new".into()));
        merged.history.push(r#"{"cmd":"echo synced"}"#.into());
        for path in [&settings, &history] {
            std::fs::write(path, b"broken\xff").unwrap();
            assert!(local_payload().is_err());
            assert!(apply_local(&merged, &text, &[]).is_err());
            assert_eq!(std::fs::read(path).unwrap(), b"broken\xff");
            std::fs::remove_file(path).unwrap();
            assert!(!settings.exists() && !history.exists());
        }

        std::fs::write(&settings, "shell=edited\n").unwrap();
        assert!(apply_local(&merged, &text, &[]).is_err());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "shell=edited\n");
        assert!(!history.exists());
        std::fs::remove_file(&settings).unwrap();
        let appended = "{\"cmd\":\"echo added\"}\n";
        std::fs::write(&history, appended).unwrap();
        assert!(apply_local(&merged, &text, &[]).is_err());
        assert_eq!(std::fs::read_to_string(&history).unwrap(), appended);
        let before_clear = history_tail(&read_history_files().unwrap());
        std::fs::remove_file(&history).unwrap();
        assert!(apply_local(&merged, &text, &before_clear).is_err());
        assert!(!history.exists() && !settings.exists());

        assert!(apply_local(&merged, &text, &[]).unwrap());
        assert_eq!(std::fs::read_to_string(settings).unwrap(), "theme=new\n");
        assert_eq!(std::fs::read_to_string(&history).unwrap(), "{\"cmd\":\"echo synced\"}\n");

        let mut records: Vec<_> =
            (0..=HISTORY_SYNC_CAP).map(|i| format!(r#"{{"ts":1,"cmd":"echo {i}"}}"#)).collect();
        let latest = r#"{"ts":2,"cmd":"echo latest"}"#.to_owned();
        std::fs::write(&history, format!("{latest}\n{}", records.join("\n"))).unwrap();
        records.push(latest);
        assert_eq!(history_tail(&read_history_files().unwrap()), records[2..]);

        let wsl = history_file_path(crate::nebula_history::WSL_HISTORY_FILE);
        let older = "{\"ts\":0,\"scope\":\"wsl\",\"target\":\"dev\",\"cmd\":\"pwd\"}\n";
        std::fs::write(&wsl, older).unwrap();
        let (local, text) = local_payload().unwrap();
        let new_record = r#"{"ts":3,"cmd":"echo remote"}"#.to_owned();
        let remote = payload_from_settings_text("", now_unix(), vec![new_record.clone()]);
        let combined = merge(&local, &remote);
        assert_eq!(combined.history.len(), HISTORY_SYNC_CAP);
        assert!(apply_local(&combined, &text, &local.history).unwrap());
        records.push(new_record);
        assert_eq!(std::fs::read_to_string(&history).unwrap(), records.join("\n") + "\n");
        assert_eq!(std::fs::read_to_string(wsl).unwrap(), older);
        let (local, text) = local_payload().unwrap();
        assert_eq!(local.history, records[3..]);
        assert!(!apply_local(&merge(&local, &remote), &text, &local.history).unwrap());
    }

    #[test]
    fn transfer_window_rejects_misfiled_and_unloadable_history_before_limiting() {
        use crate::nebula_history::{LOCAL_HISTORY_FILE, WSL_HISTORY_FILE};

        let local = r#"{"cmd":"local"}"#;
        let wsl = r#"{"ts":1,"scope":"wsl","target":"dev","cmd":"one\ntwo"}"#;
        let files = [
            (LOCAL_HISTORY_FILE, format!("{wsl}\n{local}\n{local}\n")),
            (WSL_HISTORY_FILE, format!("{wsl}\n{local}\n")),
        ];
        let tail = history_tail(&files);
        assert_eq!(tail, [local, local, wsl]);
        let mut remote: Vec<_> = (0..HISTORY_SYNC_CAP)
            .map(|i| format!(r#"{{"ts":{},"scope":null,"cmd":"bad {i}"}}"#, i + 2))
            .collect();
        remote.push("{\"ts\":3,\n\"cmd\":\"two physical lines\"}".into());
        remote.push(wsl.into());
        assert_eq!(merge_history(&tail, &remote), [local, wsl]);
    }

    #[test]
    fn bounded_transfer_agrees_with_stable_timestamp_order_across_files() {
        use crate::nebula_history::{LOCAL_HISTORY_FILE, SSH_HISTORY_FILE};

        let mut files = [(LOCAL_HISTORY_FILE, String::new()), (SSH_HISTORY_FILE, String::new())];
        for i in 0..HISTORY_SYNC_CAP * 3 {
            let scope = if i % 2 == 0 { "" } else { r#","scope":"ssh","target":"deV@host""# };
            let ts = i * 17 % 31;
            let line = format!(r#"{{"cmd":"entry {i}","ts":{ts}{scope}}}"#);
            files[i % 2].1.push_str(&line);
            files[i % 2].1.push('\n');
        }
        let mut expected: Vec<_> = files.iter().flat_map(|(_, text)| text.lines()).collect();
        expected.sort_by_cached_key(|line| history_timestamp(line));
        assert_eq!(history_tail(&files), expected[expected.len() - HISTORY_SYNC_CAP..]);
    }

    #[test]
    fn imported_history_preserves_local_frequency_and_deduplicates_only_additions() {
        let first = r#"{"ts":1,"cmd":"one"}"#;
        let second = r#"{"ts":2,"cmd":"two"}"#;
        let last = r#"{"ts":3,"cmd":"three"}"#;
        let local = format!("{first}\n{first}\n{last}\n");
        let imported = history_with_imports(&local, vec![second, first, second]).unwrap();
        assert_eq!(imported, format!("{first}\n{first}\n{second}\n{last}\n"));
        assert!(history_with_imports(&imported, vec![second, last]).is_none());
    }

    #[test]
    fn apply_preserves_local_only_lines() {
        let payload = SyncPayload {
            modified: 1,
            device: "A".into(),
            settings: vec![("theme".into(), "synced".into()), ("ghost".into(), "0".into())],
            keybinds: vec![("f5".into(), "SplitRight".into())],
            history: Vec::new(),
        };
        let current = "theme=local\nshell=pwsh\nfont_family=Maple\nkeybind=ctrl+q:none\n";
        let applied = apply_to_settings_text(&payload, current);
        assert!(applied.contains("theme=synced\n"));
        assert!(applied.contains("shell=pwsh\n"));
        assert!(applied.contains("font_family=Maple\n"));
        assert!(applied.contains("ghost=0\n"));
        assert!(applied.contains("keybind=f5:SplitRight\n"));
        assert!(!applied.contains("ctrl+q"));
    }

    #[test]
    fn weak_passphrases_are_rejected() {
        assert!(passphrase_weakness("123456", "u", "pw").is_some());
        assert!(passphrase_weakness("P@ssw0rd", "u", "pw").is_some());
        assert!(passphrase_weakness("short7", "u", "pw").is_some());
        assert!(passphrase_weakness("same-as-dav", "u", "same-as-dav").is_some());
        assert!(passphrase_weakness("user@example.com", "user@example.com", "pw").is_some());
        assert!(passphrase_weakness("correct horse battery", "u", "pw").is_none());
    }
}
