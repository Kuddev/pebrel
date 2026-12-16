//! Identify the running AppImage before publishing a path outside its mount.

use std::path::Path;

#[cfg(any(unix, test))]
pub(super) fn image_for<'a>(
    executable: &Path,
    image: Option<&'a Path>,
    appdir: Option<&Path>,
) -> Option<&'a Path> {
    let image = image?;
    (image.is_absolute()
        && image.is_file()
        && executable.canonicalize().ok()?.starts_with(appdir?.canonicalize().ok()?))
    .then_some(image)
}

#[cfg(target_os = "linux")]
mod helper;
#[cfg(target_os = "linux")]
pub(crate) use helper::provider_helper;

#[cfg(not(target_os = "linux"))]
pub(crate) fn provider_helper(
    _: &Path,
    helper: std::path::PathBuf,
) -> std::io::Result<std::path::PathBuf> {
    Ok(helper)
}
