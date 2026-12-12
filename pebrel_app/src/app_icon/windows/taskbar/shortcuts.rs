//! A pinned taskbar button reads its shortcut icon, even after WM_SETICON.
//! Only update links targeting this exact executable; preserve all other link
//! metadata and leave links to other installations or applications untouched.

use super::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHCNE_ASSOCCHANGED, SHCNE_CREATE, SHCNE_UPDATEITEM, SHCNF_FLUSH, SHCNF_IDLIST,
    SHCNF_PATHW, SHChangeNotify, SLGP_RAWPATH, SetCurrentProcessExplicitAppUserModelID, ShellLink,
};
use windows::core::Interface;

mod resource;

// Explorer can ignore a notification path containing forward slashes even when
// IPersistFile opens the same shortcut successfully.
fn shell_path(path: &Path) -> HSTRING {
    let native: PathBuf = path.components().collect();
    HSTRING::from(native.as_os_str())
}

fn same_existing_path(left: &Path, right: &Path) -> bool {
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => {
            left.to_string_lossy().eq_ignore_ascii_case(&right.to_string_lossy())
        },
        _ => false,
    }
}

// None is a foreign target; Some reports whether an owned link changed.
fn update_link(path: &Path, executable: &Path, icon: &Path) -> windows::core::Result<Option<bool>> {
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    let file: IPersistFile = link.cast()?;
    let filename = shell_path(path);
    unsafe { file.Load(&filename, STGM_READWRITE)? };
    let mut target = vec![0u16; 32768];
    unsafe { link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)? };
    let length = target.iter().position(|unit| *unit == 0).unwrap_or(target.len());
    let target = PathBuf::from(String::from_utf16_lossy(&target[..length]));
    if !same_existing_path(&target, executable) {
        return Ok(None);
    }
    let mut location = vec![0u16; 32768];
    let mut index = -1;
    unsafe { link.GetIconLocation(&mut location, &mut index)? };
    let length = location.iter().position(|unit| *unit == 0).unwrap_or(location.len());
    let icon = shell_path(icon);
    if index == 0
        && String::from_utf16_lossy(&location[..length])
            .eq_ignore_ascii_case(&icon.to_string_lossy())
    {
        return Ok(Some(false));
    }
    unsafe {
        link.SetIconLocation(&icon, 0)?;
        file.Save(&filename, true)?;
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW | SHCNF_FLUSH,
            Some(filename.as_ptr().cast()),
            None,
        );
    }
    Ok(Some(true))
}

fn isolated_configuration() -> bool {
    // 更新器也会显式传入正式配置目录；只有不同的目录才需要保护已安装的快捷方式。
    pebrel_settings::settings_dir_override()
        .is_some_and(|path| separate_profile(&path, &pebrel_settings::default_settings_dir()))
}

fn separate_profile(configured: &Path, installed: &Path) -> bool {
    configured != installed && !same_existing_path(configured, installed)
}

fn start_menu_link(app_data: &Path) -> PathBuf {
    // Match the installer's DefaultGroupName and {group}\\Pebrel entry.
    app_data.join("Microsoft/Windows/Start Menu/Programs/Pebrel/Pebrel.lnk")
}

fn ensure_start_menu_link(
    path: &Path,
    executable: &Path,
    icon: &Path,
) -> Result<Option<bool>, Box<dyn std::error::Error>> {
    if path.exists() {
        let Some(changed) = update_link(path, executable, icon)? else {
            return Ok(None);
        };
        let link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let file: IPersistFile = link.cast()?;
        let filename = shell_path(path);
        unsafe { file.Load(&filename, STGM_READWRITE)? };
        let properties: IPropertyStore = link.cast()?;
        let identity = unsafe { properties.GetValue(&APP_ID)? };
        if windows::core::BSTR::try_from(&identity)
            .ok()
            .as_ref()
            .map(|value| value.to_string())
            .as_deref()
            == Some(crate::brand::WINDOWS_APP_ID)
        {
            return Ok(Some(changed));
        }
        set_string(&properties, &APP_ID, crate::brand::WINDOWS_APP_ID)?;
        unsafe {
            properties.Commit()?;
            file.Save(&filename, true)?;
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW | SHCNF_FLUSH,
                Some(filename.as_ptr().cast()),
                None,
            );
        };
        return Ok(Some(true));
    }
    let parent = path.parent().ok_or("Start menu shortcut has no parent")?;
    std::fs::create_dir_all(parent)?;
    let temporary = tempfile::Builder::new().suffix(".lnk").tempfile_in(parent)?.into_temp_path();
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    unsafe {
        link.SetPath(&shell_path(executable))?;
        link.SetArguments(windows::core::w!("--gpui"))?;
        link.SetDescription(&HSTRING::from(crate::brand::NAME))?;
        link.SetIconLocation(&shell_path(icon), 0)?;
    }
    let properties: IPropertyStore = link.cast()?;
    set_string(&properties, &APP_ID, crate::brand::WINDOWS_APP_ID)?;
    unsafe {
        properties.Commit()?;
        link.cast::<IPersistFile>()?.Save(&shell_path(&temporary), true)?;
    }
    // A concurrently created or user-owned link must never be overwritten.
    if let Err(error) = temporary.persist_noclobber(path) {
        if path.exists() {
            return Ok(None);
        }
        return Err(error.error.into());
    }
    let filename = shell_path(path);
    unsafe {
        SHChangeNotify(
            SHCNE_CREATE,
            SHCNF_PATHW | SHCNF_FLUSH,
            Some(filename.as_ptr().cast()),
            None,
        )
    };
    Ok(Some(true))
}

static REGISTERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

pub(super) fn registered() -> bool {
    REGISTERED.get().copied().unwrap_or(false)
}

pub(crate) fn prepare() {
    REGISTERED.get_or_init(|| {
        if isolated_configuration() {
            return false;
        }
        let Some(app_data) = std::env::var_os("APPDATA") else { return false };
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if initialized.is_err() {
            return false;
        }
        let result = (|| -> Result<bool, Box<dyn std::error::Error>> {
            let executable = std::env::current_exe()?;
            let resource = resource::CurrentIcon::acquire(&crate::display::nebula_data_dir())?;
            let raw = pebrel_settings::RawSettings::try_load()?;
            let variant = pebrel_settings::RuntimeSettings::from_raw(&raw).app_icon;
            let changed = resource.replace(&ico(variant)?)?;
            let shortcut = start_menu_link(Path::new(&app_data));
            let Some(link_changed) =
                ensure_start_menu_link(&shortcut, &executable, resource.path())?
            else {
                return Ok(false);
            };
            unsafe {
                SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(
                    crate::brand::WINDOWS_APP_ID,
                ))?
            };
            if changed || link_changed {
                notify_resource_change(resource.path(), &[shortcut]);
            }
            Ok(true)
        })();
        unsafe { CoUninitialize() };
        match result {
            Ok(value) => value,
            Err(error) => {
                log::warn!("Could not register taskbar shortcut: {error}");
                false
            },
        }
    });
    // Existing pins can still reference a previous version's palette even when
    // the saved selection has not changed during this process's lifetime.
    refresh_pinned(crate::app_icon::selected());
}

pub(crate) fn refresh_pinned(variant: AppIconName) {
    // An isolated preview/test instance must not rewrite the installed app's pins.
    if isolated_configuration() {
        return;
    }
    let Some(app_data) = std::env::var_os("APPDATA") else { return };
    let app_data = PathBuf::from(app_data);
    std::thread::spawn(move || {
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _writer = WRITER.lock().unwrap_or_else(|error| error.into_inner());
        // Serializing the workers and rechecking selection makes rapid changes
        // converge on the newest icon, including when an older write was in flight.
        if crate::app_icon::selected() != variant {
            return;
        }
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return;
        }
        if let Err(error) = refresh_owned_links(&app_data, variant) {
            log::warn!("Could not refresh taskbar palette: {error}");
        }
        unsafe { CoUninitialize() };
    });
}

fn shell_links(directory: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(directory).into_iter().flatten().flatten().map(|entry| entry.path()).filter(
        |path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lnk")),
    )
}

fn refresh_owned_links(
    app_data: &Path,
    variant: AppIconName,
) -> Result<(), Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()?;
    let resource = resource::CurrentIcon::acquire(&crate::display::nebula_data_dir())?;
    // Recheck under the cross-process lock: a resident peer may still have an
    // older local palette when a newer selection has already been published.
    let raw = pebrel_settings::RawSettings::try_load()?;
    if crate::app_icon::selected() != variant
        || pebrel_settings::RuntimeSettings::from_raw(&raw).app_icon != variant
    {
        return Ok(());
    }
    let mut changed = resource.replace(&ico(variant)?)?;
    let mut owned = Vec::new();
    let mut links = Vec::new();
    if registered() {
        links.push(start_menu_link(app_data));
    }
    let quick_launch = app_data.join("Microsoft/Internet Explorer/Quick Launch");
    links.extend(shell_links(&quick_launch.join("User Pinned/TaskBar")));
    // Windows can store a pin made from a running window in an implicit group.
    // Inspect only that directory level, with the same exact-target ownership rule.
    for group in
        std::fs::read_dir(quick_launch.join("ImplicitAppShortcuts")).into_iter().flatten().flatten()
    {
        if group.file_type().is_ok_and(|kind| kind.is_dir()) {
            links.extend(shell_links(&group.path()));
        }
    }
    for path in links {
        match update_link(&path, &executable, resource.path()) {
            Ok(Some(updated)) => {
                owned.push(path);
                changed |= updated;
            },
            Ok(None) => {},
            Err(error) => log::warn!("Could not refresh owned taskbar shortcut: {error}"),
        }
    }
    if !owned.is_empty() && changed {
        notify_resource_change(resource.path(), &owned);
    }
    Ok(())
}

fn notify_resource_change(icon: &Path, shortcuts: &[PathBuf]) {
    let path = shell_path(icon);
    // Updating only the .lnk or WM_SETICON leaves Explorer's grouped image
    // cached. Keep one icon path, then invalidate Shell's icon/thumbnail cache.
    // This runs only after a changed resource/link, outside the GPUI event loop.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW | SHCNF_FLUSH,
            Some(path.as_ptr().cast()),
            None,
        );
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST | SHCNF_FLUSH, None, None);
        for shortcut in shortcuts {
            let path = shell_path(shortcut);
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW | SHCNF_FLUSH,
                Some(path.as_ptr().cast()),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_handoff_uses_the_installed_profile_but_custom_profiles_remain_isolated() {
        let root = tempfile::tempdir().unwrap();
        let installed = root.path().join("Pebrel");
        let custom = root.path().join("preview");
        std::fs::create_dir(&installed).unwrap();
        std::fs::create_dir(&custom).unwrap();
        assert!(!separate_profile(&installed, &installed));
        assert!(!separate_profile(&std::fs::canonicalize(&installed).unwrap(), &installed));
        assert!(separate_profile(&custom, &installed));
        assert!(separate_profile(&root.path().join("new-profile"), &installed));
    }

    #[test]
    fn shell_item_names_use_windows_separators_without_a_verbatim_prefix() {
        for (input, expected) in [
            (
                r"C:\Users\示例\Microsoft/Windows/Start Menu/Pebrel.lnk",
                r"C:\Users\示例\Microsoft\Windows\Start Menu\Pebrel.lnk",
            ),
            (
                r"\\server\share\Quick Launch/User Pinned/TaskBar/Pebrel.lnk",
                r"\\server\share\Quick Launch\User Pinned\TaskBar\Pebrel.lnk",
            ),
        ] {
            assert_eq!(shell_path(Path::new(input)).to_string_lossy(), expected);
        }
    }

    #[test]
    fn startup_link_registers_identity_and_preserves_foreign_or_custom_launches() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("pebrel.exe");
        let other = directory.path().join("other.exe");
        std::fs::write(&executable, []).unwrap();
        std::fs::write(&other, []).unwrap();
        let path = directory.path().join("Programs/Pebrel.lnk");
        let first = directory.path().join("first.ico");
        let second = directory.path().join("app-icons/current.ico");
        assert_eq!(ensure_start_menu_link(&path, &executable, &first).unwrap(), Some(true));
        let link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let file: IPersistFile = link.cast().unwrap();
        let filename = HSTRING::from(path.as_os_str());
        unsafe { file.Load(&filename, STGM_READWRITE) }.unwrap();
        let properties: IPropertyStore = link.cast().unwrap();
        let identity = unsafe { properties.GetValue(&APP_ID) }.unwrap();
        assert_eq!(
            windows::core::BSTR::try_from(&identity).unwrap().to_string(),
            crate::brand::WINDOWS_APP_ID
        );
        unsafe {
            link.SetArguments(windows::core::w!("--gpui --working-directory C:\\project")).unwrap();
            file.Save(&filename, true).unwrap();
        }
        assert_eq!(ensure_start_menu_link(&path, &executable, &second).unwrap(), Some(true));
        unsafe { file.Load(&filename, STGM_READWRITE) }.unwrap();
        let mut arguments = [0u16; 256];
        unsafe { link.GetArguments(&mut arguments) }.unwrap();
        let end = arguments.iter().position(|unit| *unit == 0).unwrap();
        assert_eq!(
            String::from_utf16_lossy(&arguments[..end]),
            "--gpui --working-directory C:\\project"
        );
        let before = std::fs::read(&path).unwrap();
        assert_eq!(ensure_start_menu_link(&path, &executable, &second).unwrap(), Some(false));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(ensure_start_menu_link(&path, &other, &first).unwrap(), None);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        unsafe { CoUninitialize() };
    }

    #[test]
    fn updating_owned_pin_preserves_arguments_and_ignores_other_targets() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("pebrel.exe");
        let other = directory.path().join("other.exe");
        std::fs::write(&executable, []).unwrap();
        std::fs::write(&other, []).unwrap();
        let icon = directory.path().join("selected.ico");
        for (index, target) in [&executable, &other].into_iter().enumerate() {
            let path = directory.path().join(format!("pin-{index}.lnk"));
            let link: IShellLinkW =
                unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.unwrap();
            unsafe {
                link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
                link.SetArguments(windows::core::w!("--gpui --working-directory C:\\project"))
                    .unwrap();
                link.SetIconLocation(windows::core::w!("original.ico"), 2).unwrap();
                link.cast::<IPersistFile>()
                    .unwrap()
                    .Save(&HSTRING::from(path.as_os_str()), true)
                    .unwrap();
            }
            let before = std::fs::read(&path).unwrap();
            assert_eq!(
                update_link(&path, &executable, &icon).unwrap(),
                (index == 0).then_some(true)
            );
            if index == 1 {
                assert_eq!(std::fs::read(&path).unwrap(), before);
                continue;
            }
            unsafe {
                link.cast::<IPersistFile>()
                    .unwrap()
                    .Load(&HSTRING::from(path.as_os_str()), STGM_READWRITE)
            }
            .unwrap();
            let mut arguments = [0u16; 256];
            unsafe { link.GetArguments(&mut arguments) }.unwrap();
            let length = arguments.iter().position(|unit| *unit == 0).unwrap();
            assert_eq!(
                String::from_utf16_lossy(&arguments[..length]),
                "--gpui --working-directory C:\\project"
            );
            let mut location = [0u16; 1024];
            let mut frame = -1;
            unsafe { link.GetIconLocation(&mut location, &mut frame) }.unwrap();
            let length = location.iter().position(|unit| *unit == 0).unwrap();
            assert_eq!(PathBuf::from(String::from_utf16_lossy(&location[..length])), icon);
            assert_eq!(frame, 0);
            let updated = std::fs::read(&path).unwrap();
            assert_eq!(update_link(&path, &executable, &icon).unwrap(), Some(false));
            assert_eq!(std::fs::read(&path).unwrap(), updated);
        }
        unsafe { CoUninitialize() };
    }
}
