//! Resolve AppKit state on the UI thread; only a window number crosses to the worker.

use super::{ClientFrame, checked_len};
use image::{ColorType, ImageDecoder, Limits, codecs::png::PngDecoder};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSView};
use std::ffi::c_void;
use std::fs::{File, Permissions};
use std::io::{self, BufReader, Error, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

const TIMEOUT: Duration = Duration::from_secs(3);
// Allow PNG framing, color profiles and incompressible rows above the pixel budget.
const MAX_PNG_BYTES: u64 = 36 * 1024 * 1024;

fn unsupported() -> Error {
    ErrorKind::Unsupported.into()
}

// Do not pass zero, negative sentinels or a value that could overflow a signed CLI argument.
fn checked_id(number: i64) -> io::Result<u32> {
    if !(1..=i64::from(i32::MAX)).contains(&number) {
        return Err(unsupported());
    }
    Ok(number as u32)
}

pub(super) fn target(window: &gpui::Window) -> io::Result<u32> {
    let mtm = MainThreadMarker::new().ok_or_else(unsupported)?;
    let handle = HasWindowHandle::window_handle(window).map_err(|_| unsupported())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err(unsupported());
    };
    // SAFETY: the GPUI handle borrows a live NSView on the AppKit main thread.
    let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    let native = view.window().ok_or_else(unsupported)?;
    if NSApplication::sharedApplication(mtm).isHidden()
        || !native.isVisible()
        || native.isMiniaturized()
    {
        return Err(unsupported());
    }
    checked_id(native.windowNumber() as i64)
}

type CFRef = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, window: u32) -> CFRef;
    static kCGWindowNumber: CFRef;
    static kCGWindowOwnerPID: CFRef;
    static kCGWindowIsOnscreen: CFRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(array: CFRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFRef, index: isize) -> CFRef;
    fn CFDictionaryGetValue(dict: CFRef, key: CFRef) -> CFRef;
    fn CFNumberGetValue(number: CFRef, kind: isize, value: *mut c_void) -> u8;
    static kCFBooleanTrue: CFRef;
    fn CFRelease(value: CFRef);
}

// A queued request may outlive its NSWindow. Query only this ID, never enumerate the desktop.
fn check_window(id: u32) -> io::Result<()> {
    const INCLUDING_WINDOW: u32 = 1 << 3;
    const SINT32: isize = 3;
    // SAFETY: the copied array owns its dictionaries and their values until CFRelease.
    // CoreGraphics specifies CFNumbers for number/PID and a CFBoolean for onscreen.
    let valid = unsafe {
        let list = CGWindowListCopyWindowInfo(INCLUDING_WINDOW, id);
        if list.is_null() {
            return Err(unsupported());
        }
        let valid = CFArrayGetCount(list) == 1 && {
            let info = CFArrayGetValueAtIndex(list, 0);
            let matches_number = |key, expected: u32| {
                let number = CFDictionaryGetValue(info, key);
                let mut value = 0_i32;
                !number.is_null()
                    && CFNumberGetValue(number, SINT32, std::ptr::from_mut(&mut value).cast()) != 0
                    && value > 0
                    && value as u32 == expected
            };
            matches_number(kCGWindowNumber, id)
                && matches_number(kCGWindowOwnerPID, std::process::id())
                && CFDictionaryGetValue(info, kCGWindowIsOnscreen) == kCFBooleanTrue
        };
        CFRelease(list);
        valid
    };
    valid.then_some(()).ok_or_else(unsupported)
}

pub(super) fn capture(id: u32) -> io::Result<ClientFrame> {
    let id = checked_id(i64::from(id))?;
    let dir = tempfile::Builder::new().permissions(Permissions::from_mode(0o700)).tempdir()?;
    let file = screenshot(id, &dir.path().join("window.png"));
    // Unlink even on failure. On success the open descriptor remains readable on macOS.
    dir.close()?;
    decode(file?)
}

fn screenshot(id: u32, path: &Path) -> io::Result<File> {
    let path = std::path::absolute(path)?;
    check_window(id)?;
    let start = Instant::now();
    let mut child = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-o"])
        .arg(format!("-l{id}"))
        .args(["-t", "png"])
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    loop {
        let error = match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(Error::other("Window capture failed")),
            Ok(None) if start.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            },
            Ok(None) => ErrorKind::TimedOut.into(),
            Err(error) => error,
        };
        // An exit racing kill still needs to be reaped, including on polling errors.
        let _ = child.kill();
        child.wait()?;
        return Err(error);
    }
    check_window(id)?;
    File::open(path)
}

fn decode(file: File) -> io::Result<ClientFrame> {
    let meta = file.metadata()?;
    if !meta.is_file() || !(1..=MAX_PNG_BYTES).contains(&meta.len()) {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PNG_BYTES);
    let decoder = PngDecoder::with_limits(BufReader::new(file), limits)
        .map_err(|error| Error::new(ErrorKind::InvalidData, error))?;
    let (width, height) = decoder.dimensions();
    let len = checked_len(width, height)?;
    let channels = match decoder.color_type() {
        ColorType::Rgba8 => 4,
        ColorType::Rgb8 => 3,
        _ => return Err(ErrorKind::InvalidData.into()),
    };
    let mut bgra = vec![0; len];
    decoder
        .read_image(&mut bgra[..len / 4 * channels])
        .map_err(|error| Error::new(ErrorKind::InvalidData, error))?;
    // Expand RGB backwards in place, retaining alpha for transparent window corners.
    for pixel in (0..len / 4).rev() {
        let src = pixel * channels;
        let alpha = if channels == 4 { bgra[src + 3] } else { 255 };
        let color = [bgra[src + 2], bgra[src + 1], bgra[src], alpha];
        bgra[pixel * 4..][..4].copy_from_slice(&color);
    }
    Ok(ClientFrame { width, height, bgra })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, codecs::png::PngEncoder};
    use std::io::Seek;

    #[test]
    fn rejects_invalid_numbers_before_capture() {
        for number in [-1, 0, i64::from(i32::MAX) + 1, i64::from(u32::MAX)] {
            assert_eq!(checked_id(number).unwrap_err().kind(), ErrorKind::Unsupported);
        }
        assert_eq!(checked_id(42).unwrap(), 42);
    }

    #[test]
    fn converts_two_pixels_without_overwriting_the_second() {
        for (color, bytes, alpha) in [
            (ColorType::Rgb8, &[1, 2, 3, 4, 5, 6][..], 255),
            (ColorType::Rgba8, &[1, 2, 3, 7, 4, 5, 6, 7][..], 7),
        ] {
            let mut file = tempfile::tempfile().unwrap();
            PngEncoder::new(&mut file).write_image(bytes, 2, 1, color.into()).unwrap();
            file.rewind().unwrap();
            let frame = decode(file).unwrap();
            assert_eq!(frame.bgra, [3, 2, 1, alpha, 6, 5, 4, alpha]);
        }
    }
}
