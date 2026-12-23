//! Explicit window captures. Never put image bytes into snapshots, subscriptions or logs.
mod composition;

use super::{ApiError, Value, cli, json, parse_params};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_PNG: usize = 52 * 1024 * 1024;
pub(super) const MAX_REPLY: u64 = 72 * 1024 * 1024;
static BUSY: AtomicBool = AtomicBool::new(false);

/// Hold until the socket write completes, not just until the pixels are ready.
pub(super) struct Permit;
impl Permit {
    pub(super) fn acquire() -> Option<Self> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub(crate) window_id: Option<u64>,
    pub(super) promo: bool,
    pub(super) changes: bool,
    pub(super) highlight: Option<usize>,
    pub(super) english: bool,
}

impl Request {
    pub(super) fn parse(value: &Value) -> Result<Self, ApiError> {
        let request: Self = parse_params(value)?;
        if request.window_id == Some(0) || request.highlight == Some(0) {
            return Err(ApiError::invalid_params("window_id and highlight must be positive"));
        }
        Ok(request)
    }
}

fn entries(section: &str, english: bool) -> Vec<String> {
    let mut selected = false;
    let mut result = Vec::new();
    for line in section.lines() {
        if let Some(heading) = line.strip_prefix("### ") {
            selected = if english {
                heading == "English"
            } else {
                matches!(heading, "中文" | "简体中文")
            };
        } else if selected && let Some(item) = line.strip_prefix("- ") {
            let item = item.split("Addresses [#").next().unwrap_or(item);
            let item = item.split("对应 [#").next().unwrap_or(item).trim().replace('`', "");
            if !item.is_empty() {
                result.push(item);
            }
        }
    }
    result
}

fn encode(image: &RgbaImage) -> io::Result<Vec<u8>> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)
        .map_err(io::Error::other)?;
    if png.len() > MAX_PNG {
        return Err(io::Error::other("capture exceeds the PNG budget"));
    }
    Ok(png)
}

#[cfg(feature = "gpui-shell")]
pub(crate) fn render(
    window_id: u64,
    mut frame: crate::platform::window_capture::ClientFrame,
    request: &Request,
) -> Result<Value, ApiError> {
    let version = env!("CARGO_PKG_VERSION");
    let invalid = || ApiError::new("capture_failed", "invalid native frame or PNG");
    for pixel in frame.bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let pixels = RgbaImage::from_raw(frame.width, frame.height, frame.bgra).ok_or_else(invalid)?;
    let mut result = json!({"window_id":window_id,"version":version,"format":"png"});
    let mut notes = Vec::new();
    if request.changes || request.highlight.is_some() {
        let section =
            crate::update_check::release_notes::current_version_section().unwrap_or_default();
        notes = entries(&section, request.english);
        if notes.is_empty() {
            return Err(ApiError::new(
                "changes_unavailable",
                "no release notes for the running build",
            ));
        }
    }
    let highlight = request
        .highlight
        .map(|index| {
            notes.get(index.saturating_sub(1)).map(String::as_str).ok_or_else(|| {
                ApiError::invalid_params("highlight is outside this release's change list")
            })
        })
        .transpose()?;
    let output = if request.promo || highlight.is_some() {
        composition::compose(&pixels, None, true, version, highlight).map_err(|_| invalid())?
    } else {
        pixels
    };
    let png = encode(&output).map_err(|_| invalid())?;
    result["width"] = output.width().into();
    result["height"] = output.height().into();
    if request.changes {
        result["changes"] = json!(notes);
    }
    if let Some(text) = highlight {
        result["highlight"] = text.into();
    }
    result["png_base64"] = Value::String(STANDARD.encode(png));
    Ok(result)
}

fn decode(bytes: &[u8]) -> io::Result<RgbaImage> {
    let mut reader =
        image::ImageReader::with_format(io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(io::Error::other)?;
    if image.width() * image.height() > 12_000_000 {
        return Err(io::Error::other("capture exceeds 12 megapixels"));
    }
    Ok(image.into_rgba8())
}

fn baseline(path: &Path) -> io::Result<RgbaImage> {
    let info = path.metadata()?;
    if !info.is_file() || info.len() > MAX_PNG as u64 {
        return Err(io::Error::other("expected a local PNG file of at most 52 MiB"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_PNG as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PNG {
        return Err(io::Error::other("baseline exceeds 52 MiB"));
    }
    decode(&bytes)
}

fn save_new(path: &Path, png: &[u8]) -> io::Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(png)?;
    temp.flush()?;
    temp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn save(
    request: Request,
    output: Option<PathBuf>,
    before: Option<PathBuf>,
    timeout: Duration,
    pretty: bool,
) -> Result<(), Box<dyn Error>> {
    if request.highlight == Some(0) || request.window_id == Some(0) {
        return Err(
            cli::CliError::new("invalid_params", "window and highlight must be positive").into()
        );
    }
    let old = before.as_deref().map(baseline).transpose()?;
    // The server must not be given file paths or bytes from the CLI host. In comparison
    // mode request the original image and compose once, after receipt, on the CLI host.
    let mut remote = request.clone();
    if old.is_some() {
        remote.promo = false;
        remote.changes |= remote.highlight.take().is_some();
    }
    let mut response = cli::request_once("window.capture", serde_json::to_value(remote)?, timeout)?;
    if !response.ok {
        return cli::print_response(&response, pretty);
    }
    let invalid = || cli::CliError::new("invalid_response", "invalid window capture response");
    let result = response.result.as_mut().and_then(Value::as_object_mut).ok_or_else(invalid)?;
    let id = result.get("window_id").and_then(Value::as_u64).ok_or_else(invalid)?;
    if id == 0
        || request.window_id.is_some_and(|wanted| wanted != id)
        || result.get("format").and_then(Value::as_str) != Some("png")
    {
        return Err(invalid().into());
    }
    let Some(Value::String(encoded)) = result.remove("png_base64") else {
        return Err(invalid().into());
    };
    let mut png = STANDARD.decode(encoded).map_err(|_| invalid())?;
    if png.len() > MAX_PNG {
        return Err(invalid().into());
    }
    let pixels = decode(&png)?;
    if result.get("width") != Some(&json!(pixels.width()))
        || result.get("height") != Some(&json!(pixels.height()))
    {
        return Err(invalid().into());
    }
    if let Some(old) = old {
        let version = result.get("version").and_then(Value::as_str).ok_or_else(invalid)?;
        let text = request
            .highlight
            .map(|i| {
                result
                    .get("changes")
                    .and_then(|items| items.get(i.saturating_sub(1)))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        cli::CliError::new(
                            "invalid_params",
                            "highlight is outside this release's change list",
                        )
                    })
            })
            .transpose()?;
        let out = composition::compose(
            &pixels,
            Some(&old),
            request.promo || text.is_some(),
            version,
            text,
        )?;
        png = encode(&out)?;
        if let Some(text) = text {
            let text = text.to_owned();
            result.insert("highlight".into(), Value::String(text));
        }
        if !request.changes {
            result.remove("changes");
        }
        result.insert("width".into(), out.width().into());
        result.insert("height".into(), out.height().into());
        result.insert("comparison".into(), true.into());
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let path = output.unwrap_or_else(|| PathBuf::from(format!("Pebrel-{id}-{stamp}.png")));
    save_new(&path, &png).map_err(|e| {
        cli::CliError::new("capture_write_failed", format!("{}: {e}", path.display()))
    })?;
    result.insert("path".into(), path.display().to_string().into());
    result.insert("bytes".into(), png.len().into());
    cli::print_response(&response, pretty)
}

#[cfg(test)]
mod tests;
