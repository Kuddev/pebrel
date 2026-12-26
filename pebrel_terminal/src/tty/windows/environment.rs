use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey,
    RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

use crate::tty::Options;

const SYSTEM_ENVIRONMENT_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
const USER_ENVIRONMENT_KEY: &str = r"Environment";
const VOLATILE_ENVIRONMENT_KEY: &str = r"Volatile Environment";
const PATH_VARIABLES: [&str; 3] = ["Path", "LibPath", "Os2LibPath"];

static ENVIRONMENT_STATE: OnceLock<Mutex<EnvironmentState>> = OnceLock::new();

/// 为新建的 Windows 终端重建子进程环境。
///
/// `options.env` 里的现有条目是 pane 专属覆盖，最后叠加到最新注册表快照上。
pub fn refresh_environment(options: &mut Options) -> io::Result<()> {
    let state = ENVIRONMENT_STATE
        .get_or_init(|| Mutex::new(EnvironmentState::new(CaseInsensitiveEnv::from_process())));
    let mut state = state
        .lock()
        .map_err(|_| io::Error::other("Windows environment refresh state is poisoned"))?;
    let snapshot = RegistrySnapshot::read()?;

    // 只有在注册表读取完整成功后才取走原覆盖项；失败时 pane 仍可沿用旧的继承模式。
    let overrides = CaseInsensitiveEnv::from_hash_map(std::mem::take(&mut options.env));
    options.env = state.merge(snapshot, overrides).into_hash_map();
    options.env_is_complete = true;
    Ok(())
}

#[derive(Clone, Debug, Default)]
struct CaseInsensitiveEnv {
    entries: BTreeMap<String, EnvironmentEntry>,
}

#[derive(Clone, Debug)]
struct EnvironmentEntry {
    name: String,
    value: String,
}

impl CaseInsensitiveEnv {
    fn from_process() -> Self {
        let mut environment = Self::default();
        for (name, value) in std::env::vars_os() {
            environment
                .insert(name.to_string_lossy().into_owned(), value.to_string_lossy().into_owned());
        }
        environment
    }

    fn from_hash_map(entries: HashMap<String, String>) -> Self {
        let mut environment = Self::default();
        for (name, value) in entries {
            environment.insert(name, value);
        }
        environment
    }

    fn insert(&mut self, name: String, value: String) {
        self.entries.insert(normalize_name(&name), EnvironmentEntry { name, value });
    }

    fn append_path(&mut self, name: String, value: String) {
        if value.is_empty() {
            return;
        }
        let normalized = normalize_name(&name);
        if let Some(existing) = self.entries.get_mut(&normalized) {
            if !existing.value.is_empty() && !existing.value.ends_with(';') {
                existing.value.push(';');
            }
            existing.value.push_str(&value);
        } else {
            self.entries.insert(normalized, EnvironmentEntry { name, value });
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.entries.get(&normalize_name(name)).map(|entry| entry.value.as_str())
    }

    fn remove_normalized(&mut self, name: &str) {
        self.entries.remove(name);
    }

    fn into_hash_map(self) -> HashMap<String, String> {
        self.entries.into_values().map(|entry| (entry.name, entry.value)).collect()
    }
}

fn normalize_name(name: &str) -> String {
    name.to_uppercase()
}

struct EnvironmentState {
    inherited: CaseInsensitiveEnv,
    registry_keys: HashSet<String>,
}

impl EnvironmentState {
    fn new(inherited: CaseInsensitiveEnv) -> Self {
        Self { inherited, registry_keys: HashSet::new() }
    }

    fn merge(
        &mut self,
        snapshot: RegistrySnapshot,
        overrides: CaseInsensitiveEnv,
    ) -> CaseInsensitiveEnv {
        let current_keys = snapshot.keys();
        let mut environment = self.inherited.clone();

        // 进程环境里混有启动时的注册表值。记住历次出现过的键，才能让运行期间
        // 被删除的注册表变量从新 pane 消失，同时保住从父进程继承的私有变量。
        for name in self.registry_keys.iter().chain(&current_keys) {
            environment.remove_normalized(name);
        }

        // Resolve order-independent references before appending the machine and
        // user paths. Deleted registry keys must not reappear via inheritance.
        let defaults = snapshot.expansion_defaults(&environment);
        let mut expansion_environment = defaults.clone();
        for hive in snapshot.hives {
            apply_registry_hive(&mut environment, &mut expansion_environment, &defaults, &hive);
        }
        for entry in overrides.entries.into_values() {
            environment.insert(entry.name, entry.value);
        }

        self.registry_keys.extend(current_keys);
        environment
    }
}

struct RegistrySnapshot {
    hives: Vec<Vec<RegistryValue>>,
}

impl RegistrySnapshot {
    fn read() -> io::Result<Self> {
        let mut hives = vec![
            read_registry_key(HKEY_LOCAL_MACHINE, SYSTEM_ENVIRONMENT_KEY)?,
            read_registry_key(HKEY_CURRENT_USER, USER_ENVIRONMENT_KEY)?,
            read_registry_key(HKEY_CURRENT_USER, VOLATILE_ENVIRONMENT_KEY)?,
        ];

        let mut session_id = 0;
        let has_session = unsafe { ProcessIdToSessionId(std::process::id(), &mut session_id) } != 0;
        if !has_session {
            return Err(io::Error::last_os_error());
        }
        hives.push(read_registry_key(
            HKEY_CURRENT_USER,
            &format!(r"{VOLATILE_ENVIRONMENT_KEY}\{session_id}"),
        )?);

        Ok(Self { hives })
    }

    fn keys(&self) -> HashSet<String> {
        self.hives.iter().flatten().map(|value| normalize_name(&value.name)).collect()
    }

    fn expansion_defaults(&self, inherited: &CaseInsensitiveEnv) -> CaseInsensitiveEnv {
        let mut final_values = BTreeMap::<String, &RegistryValue>::new();
        let mut overridden = HashSet::new();
        for value in self.hives.iter().flatten() {
            if value.kind != RegistryValueKind::Unsupported
                && !value.value.is_empty()
                && !is_path_variable(&value.name)
            {
                let key = normalize_name(&value.name);
                if final_values.insert(key.clone(), value).is_some() {
                    overridden.insert(key);
                }
            }
        }

        let mut environment = inherited.clone();
        let mut pending = Vec::new();
        for (key, value) in final_values {
            if value.kind == RegistryValueKind::String {
                environment.insert(value.name.clone(), value.value.clone());
            } else if !overridden.contains(&key) {
                pending.push(value);
            }
        }
        // A machine PATH may reference a user tool directory which in turn
        // references a volatile USERPROFILE. Only preload unique definitions
        // whose dependencies are already known. Leave cycles, PATH-dependent
        // values and overrides to the ordered hive pass below.
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|entry| {
                let Some(value) = try_expand_value(entry, &environment, |_, v| v.is_none()) else {
                    return true;
                };
                if !value.is_empty() {
                    environment.insert(entry.name.clone(), value);
                }
                false
            });
            if pending.len() == before {
                break;
            }
        }
        environment
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistryValueKind {
    String,
    ExpandString,
    Unsupported,
}

#[derive(Clone, Debug)]
struct RegistryValue {
    name: String,
    value: String,
    kind: RegistryValueKind,
}

fn apply_registry_hive(
    environment: &mut CaseInsensitiveEnv,
    expansion_environment: &mut CaseInsensitiveEnv,
    defaults: &CaseInsensitiveEnv,
    values: &[RegistryValue],
) {
    // RegEnumValueW 不保证顺序。即使旧 hive 已提供同名变量，也要等本层的
    // 覆盖值就绪后再展开引用它的 PATH。已预装的独立值无需等待。
    let mut pending: Vec<_> = values
        .iter()
        .filter(|value| value.kind != RegistryValueKind::Unsupported && !value.value.is_empty())
        .collect();
    let mut unresolved: HashSet<_> = pending
        .iter()
        .filter(|value| defaults.get(&value.name).is_none())
        .map(|value| normalize_name(&value.name))
        .collect();

    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|registry_value| {
            let is_path = is_path_variable(&registry_value.name);
            let value = if is_path || registry_value.kind == RegistryValueKind::ExpandString {
                let Some(value) =
                    try_expand_value(registry_value, expansion_environment, |name, _| {
                        // A self-reference such as %PATH% reads the preceding hive.
                        let key = normalize_name(name);
                        unresolved.contains(&key) && key != normalize_name(&registry_value.name)
                    })
                else {
                    return true;
                };
                value
            } else {
                registry_value.value.clone()
            };
            unresolved.remove(&normalize_name(&registry_value.name));
            if value.is_empty() {
                return false;
            }
            // An explicit first component of %PATH% already expanded to the
            // previous hive. Do not concatenate that whole prefix a second time.
            // Never infer this from matching path text or a partial component.
            let includes_prefix = is_path
                && registry_value
                    .value
                    .split(';')
                    .next()
                    .and_then(|part| part.strip_prefix('%')?.strip_suffix('%'))
                    .is_some_and(|name| name.eq_ignore_ascii_case(&registry_value.name));
            if is_path && !includes_prefix {
                environment.append_path(registry_value.name.clone(), value.clone());
                expansion_environment.append_path(registry_value.name.clone(), value);
            } else {
                environment.insert(registry_value.name.clone(), value.clone());
                // 最终由普通字符串覆盖的键已提前装入展开上下文。早期 hive
                // 不得把它改回旧值，否则 TEMP 又会看不到后置 USERPROFILE。
                if defaults.get(&registry_value.name).is_none() {
                    expansion_environment.insert(registry_value.name.clone(), value);
                }
            }
            false
        });
        if pending.len() == before {
            // 循环引用无法继续，剩余项沿用原来的单次展开，不反复替换结果。
            unresolved.clear();
        }
    }
}

// Both passes use identical tokenization. A deferred reference never publishes
// a partially expanded string to other entries.
fn try_expand_value(
    entry: &RegistryValue,
    environment: &CaseInsensitiveEnv,
    defer: impl Fn(&str, Option<&str>) -> bool,
) -> Option<String> {
    let input = &entry.value;
    let mut output = String::with_capacity(input.len());
    let mut variable = None::<String>;

    for character in input.chars() {
        if character == '%' {
            if let Some(name) = variable.take() {
                let value = environment.get(&name);
                if defer(&name, value) {
                    return None;
                }
                if let Some(value) = value {
                    output.push_str(value);
                } else {
                    output.push('%');
                    output.push_str(&name);
                    output.push('%');
                }
            } else {
                variable = Some(String::new());
            }
        } else if let Some(name) = variable.as_mut() {
            name.push(character);
        } else {
            output.push(character);
        }
    }

    if let Some(name) = variable {
        output.push('%');
        output.push_str(&name);
    }
    Some(output)
}

fn is_path_variable(name: &str) -> bool {
    PATH_VARIABLES.iter().any(|path_name| name.eq_ignore_ascii_case(path_name))
}

struct RegistryKey(HKEY);

impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

fn read_registry_key(root: HKEY, path: &str) -> io::Result<Vec<RegistryValue>> {
    let path: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
    let mut raw_key = ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &mut raw_key) };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(Vec::new());
    }
    check_registry_status(status)?;
    let key = RegistryKey(raw_key);

    let mut value_count = 0;
    let mut max_name_length = 0;
    let mut max_data_length = 0;
    let status = unsafe {
        RegQueryInfoKeyW(
            key.0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut value_count,
            &mut max_name_length,
            &mut max_data_length,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    check_registry_status(status)?;

    let mut values = Vec::with_capacity(value_count as usize);
    let mut name_buffer = vec![0_u16; max_name_length.saturating_add(1).max(1) as usize];
    let mut data_buffer = vec![0_u8; max_data_length.max(2) as usize];
    let mut index = 0;

    loop {
        let mut retries = 0;
        let (name_length, data_length, value_type) = loop {
            let mut name_length = name_buffer.len() as u32;
            let mut data_length = data_buffer.len() as u32;
            let mut value_type = 0;
            let status = unsafe {
                RegEnumValueW(
                    key.0,
                    index,
                    name_buffer.as_mut_ptr(),
                    &mut name_length,
                    ptr::null(),
                    &mut value_type,
                    data_buffer.as_mut_ptr(),
                    &mut data_length,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                return Ok(values);
            }
            if status == ERROR_MORE_DATA && retries < 8 {
                name_buffer
                    .resize(name_buffer.len().saturating_mul(2).max(name_length as usize + 1), 0);
                data_buffer.resize(
                    data_buffer.len().saturating_mul(2).max(data_length as usize).max(2),
                    0,
                );
                retries += 1;
                continue;
            }
            check_registry_status(status)?;
            break (name_length, data_length, value_type);
        };

        let name = String::from_utf16_lossy(&name_buffer[..name_length as usize]);
        if !name.is_empty() {
            let kind = match value_type {
                REG_SZ => RegistryValueKind::String,
                REG_EXPAND_SZ => RegistryValueKind::ExpandString,
                _ => RegistryValueKind::Unsupported,
            };
            let value = if kind == RegistryValueKind::Unsupported {
                String::new()
            } else {
                decode_registry_string(&data_buffer[..data_length as usize])
            };
            values.push(RegistryValue { name, value, kind });
        }
        index += 1;
    }
}

fn decode_registry_string(bytes: &[u8]) -> String {
    let mut wide: Vec<u16> =
        bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    if let Some(end) = wide.iter().position(|character| *character == 0) {
        wide.truncate(end);
    }
    String::from_utf16_lossy(&wide)
}

fn check_registry_status(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(status as i32)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(entries: &[(&str, &str)]) -> CaseInsensitiveEnv {
        let mut environment = CaseInsensitiveEnv::default();
        for (name, value) in entries {
            environment.insert((*name).to_owned(), (*value).to_owned());
        }
        environment
    }

    fn plain(name: &str, value: &str) -> RegistryValue {
        RegistryValue {
            name: name.to_owned(),
            value: value.to_owned(),
            kind: RegistryValueKind::String,
        }
    }

    fn expanded(name: &str, value: &str) -> RegistryValue {
        RegistryValue {
            name: name.to_owned(),
            value: value.to_owned(),
            kind: RegistryValueKind::ExpandString,
        }
    }

    fn snapshot(hives: Vec<Vec<RegistryValue>>) -> RegistrySnapshot {
        RegistrySnapshot { hives }
    }

    #[test]
    fn user_variables_override_machine_variables() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![vec![plain("SDK", "machine")], vec![plain("SDK", "user")]]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.get("SDK"), Some("user"));
    }

    #[test]
    fn path_variables_append_machine_before_user() {
        let machine = PATH_VARIABLES.map(|name| plain(name, "machine"));
        let user = PATH_VARIABLES.map(|name| plain(name, "user"));
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state
            .merge(snapshot(vec![machine.to_vec(), user.to_vec()]), CaseInsensitiveEnv::default());

        for name in PATH_VARIABLES {
            assert_eq!(merged.get(name), Some("machine;user"), "{name}");
        }
    }

    #[test]
    fn variable_names_are_case_insensitive() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![vec![plain("MixedCase", "machine")], vec![plain("mIXEDcASE", "user")]]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.entries.len(), 1);
        assert_eq!(merged.get("MIXEDCASE"), Some("user"));
    }

    #[test]
    fn expandable_values_see_plain_values_from_the_same_hive() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![vec![expanded("SDK", r"%ROOT%\sdk"), plain("ROOT", r"C:\tools")]]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.get("SDK"), Some(r"C:\tools\sdk"));
    }

    #[test]
    fn expandable_values_see_plain_values_from_later_hives() {
        // Volatile Environment 排在 HKCU\Environment 之后：TEMP 引用的
        // USERPROFILE 不能按枚举顺序展开，否则 pane 的 TEMP/TMP 会保留字面量，
        // shell 一写临时文件就在启动目录下建出 %USERPROFILE% 文件夹。
        // 用户目录随电脑而不同，直接从当前进程取真实 USERPROFILE，断言值
        // 也由它推导，避免把某台机器的用户名写进测试导致其他电脑失败。
        let profile = std::env::var_os("USERPROFILE")
            .expect("USERPROFILE must be set in the test process")
            .to_string_lossy()
            .into_owned();
        let temp = format!(r"%USERPROFILE%\AppData\Local\Temp");
        let mut state = EnvironmentState::new(environment(&[("USERPROFILE", profile.as_str())]));
        let merged = state.merge(
            snapshot(vec![
                Vec::new(),
                vec![expanded("TEMP", temp.as_str())],
                vec![plain("USERPROFILE", profile.as_str())],
            ]),
            CaseInsensitiveEnv::default(),
        );

        let expected_temp = format!(r"{profile}\AppData\Local\Temp");
        assert_eq!(merged.get("TEMP"), Some(expected_temp.as_str()));
        assert_eq!(merged.get("USERPROFILE"), Some(profile.as_str()));
    }

    #[test]
    fn later_plain_value_still_overrides_an_earlier_expanded_value() {
        let mut state = EnvironmentState::new(environment(&[("ROOT", r"C:\base")]));
        let merged = state.merge(
            snapshot(vec![
                vec![expanded("PROFILE", r"%ROOT%\machine")],
                vec![plain("PROFILE", r"C:\Users\test")],
            ]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.get("PROFILE"), Some(r"C:\Users\test"));
    }

    #[test]
    fn explicit_path_prefix_is_not_appended_a_second_time() {
        for name in PATH_VARIABLES {
            let machine = r"C:\Windows;C:\Tools";
            let prefix = format!("%{}%", name.to_ascii_uppercase());
            let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
            let merged = state.merge(
                snapshot(vec![
                    vec![plain(name, machine)],
                    vec![
                        expanded(name, &format!(r"{prefix};%NODE_HOME%\bin")),
                        plain("NODE_HOME", r"C:\用户\node"),
                    ],
                    vec![expanded(name, &prefix)],
                ]),
                CaseInsensitiveEnv::default(),
            );
            assert_eq!(merged.get(name), Some(r"C:\Windows;C:\Tools;C:\用户\node\bin"));
            let absent = state.merge(
                snapshot(vec![vec![expanded(name, &prefix)]]),
                CaseInsensitiveEnv::default(),
            );
            assert_eq!(absent.get(name), Some(prefix.as_str()));
        }
    }

    #[test]
    fn path_prefix_normalization_keeps_literal_entries_and_prior_precedence() {
        for (user, expected) in [
            (r"%Path%\extra", r"C:\bin;C:\bin\extra"),
            (r"C:\bin;D:\bin", r"C:\bin;C:\bin;D:\bin"),
            (r"%OTHER%;D:\bin", r"C:\bin;C:\bin;D:\bin"),
            (r"D:\bin;%Path%", r"C:\bin;D:\bin;C:\bin"),
        ] {
            let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
            let merged = state.merge(
                snapshot(vec![
                    vec![plain("PATH", r"C:\bin"), plain("OTHER", r"C:\bin")],
                    vec![expanded("path", user)],
                ]),
                CaseInsensitiveEnv::default(),
            );
            assert_eq!(merged.get("Path"), Some(expected), "{user}");
        }
    }

    #[test]
    fn path_sees_expandable_tool_directory_in_either_registry_order() {
        let path = expanded("Path", r"%node_home%\bin");
        let home = expanded("NODE_HOME", r"%USERPROFILE%\工具\node");
        for user in [vec![path.clone(), home.clone()], vec![home, path]] {
            let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
            let machine = vec![plain("PATH", r"C:\Windows")];
            let volatile = vec![plain("USERPROFILE", r"C:\Users\test")];
            let merged =
                state.merge(snapshot(vec![machine, user, volatile]), CaseInsensitiveEnv::default());

            assert_eq!(merged.get("PATH"), Some(r"C:\Windows;C:\Users\test\工具\node\bin"));
        }
    }

    #[test]
    fn machine_path_sees_later_expandable_node_variables_without_reusing_stale_values() {
        let mut state = EnvironmentState::new(environment(&[("NVM_HOME", r"C:\stale")]));
        let home = expanded("NVM_HOME", r"%tools%\nvm");
        let tools = expanded("TOOLS", r"%USERPROFILE%\工具");
        for user in [vec![home.clone(), tools.clone()], vec![tools, home]] {
            let merged = state.merge(
                snapshot(vec![
                    vec![expanded("Path", r"C:\Windows;%nvm_home%")],
                    user,
                    vec![plain("USERPROFILE", r"C:\Users\test")],
                ]),
                CaseInsensitiveEnv::default(),
            );
            assert_eq!(merged.get("Path"), Some(r"C:\Windows;C:\Users\test\工具\nvm"));
            assert_eq!(merged.get("NVM_HOME"), Some(r"C:\Users\test\工具\nvm"));
        }
        let deleted = state.merge(
            snapshot(vec![vec![expanded("Path", "%NVM_HOME%")]]),
            CaseInsensitiveEnv::default(),
        );
        assert_eq!(deleted.get("Path"), Some("%NVM_HOME%"));
    }

    #[test]
    fn native_child_finds_tools_using_the_expanded_path_alone() {
        let root = std::env::var("SystemRoot").unwrap();
        let mut state = EnvironmentState::new(environment(&[("SystemRoot", &root)]));
        let merged = state.merge(
            snapshot(vec![
                vec![expanded("Path", "%TOOL_BIN%")],
                vec![expanded("TOOL_BIN", r"%SystemRoot%\System32")],
            ]),
            CaseInsensitiveEnv::default(),
        );
        // Explicit search variable: don't let the child's working directory or
        // the runner's own PATH make an unresolved literal look successful.
        let lookup = |path: &str| {
            std::process::Command::new(std::path::Path::new(&root).join(r"System32\where.exe"))
                .env("PATH", path)
                .args(["/Q", "$PATH:cmd.exe"])
                .status()
                .unwrap()
                .success()
        };
        assert!(!lookup("%TOOL_BIN%"));
        assert!(lookup(merged.get("PATH").unwrap()));
    }

    #[test]
    fn forward_expansion_does_not_reorder_overrides_or_feed_back_a_path() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![
                vec![plain("SDK", r"C:\base"), expanded("Path", r"%SDK%;%LATER%;%UNKNOWN%")],
                vec![
                    expanded("SDK", r"%SDK%\local"),
                    expanded("LATER", "%PATH%"),
                    expanded("LibPath", r"%SDK%\lib"),
                ],
            ]),
            CaseInsensitiveEnv::default(),
        );
        assert_eq!(merged.get("Path"), Some(r"C:\base;%LATER%;%UNKNOWN%"));
        assert_eq!(merged.get("LATER"), merged.get("Path"));
        assert_eq!(merged.get("LibPath"), Some(r"C:\base\local\lib"));
    }

    #[test]
    fn path_and_its_consumers_use_the_user_tool_directory() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![
                vec![plain("Path", r"C:\Windows"), plain("NODE_HOME", r"C:\old")],
                vec![
                    expanded("TOOLS", r"%PATH%;%UNKNOWN%"),
                    plain("Path", r"%NODE_HOME%\bin"),
                    expanded("NODE_HOME", r"%TOOLS_ROOT%\node"),
                    expanded("TOOLS_ROOT", r"%USERPROFILE%\tools"),
                ],
                vec![plain("USERPROFILE", r"C:\Users\test")],
            ]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.get("PATH"), Some(r"C:\Windows;C:\Users\test\tools\node\bin"));
        assert_eq!(merged.get("TOOLS"), Some(r"C:\Windows;C:\Users\test\tools\node\bin;%UNKNOWN%"));
    }

    #[test]
    fn cyclic_references_keep_single_pass_expansion_and_plain_strings_stay_literal() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let machine = vec![plain("BASE", r"C:\root")];
        let user = vec![
            expanded("A", "%B%"),
            expanded("B", "%A%"),
            expanded("BASE", r"%BASE%\local"),
            plain("LITERAL", "%BASE%"),
            expanded("Path", "%LITERAL%;%BASE%"),
        ];
        let merged = state.merge(snapshot(vec![machine, user]), CaseInsensitiveEnv::default());

        assert_eq!(merged.get("A"), Some("%B%"));
        assert_eq!(merged.get("B"), Some("%B%"));
        assert_eq!(merged.get("PATH"), Some(r"%BASE%;C:\root\local"));
    }

    #[test]
    fn path_stored_as_reg_sz_is_still_expanded() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![vec![plain("Path", r"%ROOT%\bin"), plain("ROOT", r"C:\tools")]]),
            CaseInsensitiveEnv::default(),
        );

        assert_eq!(merged.get("PATH"), Some(r"C:\tools\bin"));
    }

    #[test]
    fn deleted_registry_values_do_not_remove_process_private_values() {
        let mut state = EnvironmentState::new(environment(&[
            ("SESSION_ONLY", "keep"),
            ("RemovedLater", "stale inherited value"),
        ]));
        let first = state.merge(
            snapshot(vec![vec![plain("RemovedLater", "fresh")]]),
            CaseInsensitiveEnv::default(),
        );
        assert_eq!(first.get("RemovedLater"), Some("fresh"));

        let second = state.merge(snapshot(vec![Vec::new()]), CaseInsensitiveEnv::default());
        assert_eq!(second.get("RemovedLater"), None);
        assert_eq!(second.get("SESSION_ONLY"), Some("keep"));
    }

    #[test]
    fn pane_overrides_are_applied_after_the_registry_snapshot() {
        let mut state = EnvironmentState::new(CaseInsensitiveEnv::default());
        let merged = state.merge(
            snapshot(vec![vec![plain("PaneValue", "registry")]]),
            environment(&[("pANEvALUE", "pane")]),
        );

        assert_eq!(merged.get("PANEvalue"), Some("pane"));
        assert_eq!(merged.entries.len(), 1);
    }
}
