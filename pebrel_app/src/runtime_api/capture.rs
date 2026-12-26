//! Explicit window captures. Never put image bytes into snapshots, subscriptions or logs.
mod composition;
mod export;

pub(super) use export::save;
pub(super) const MAX_REPLY: u64 = 72 * 1024 * 1024;

use super::{ApiError, Value, json, parse_params};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_PNG: usize = 52 * 1024 * 1024;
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
    use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

    // Only top-level bullets under the requested language are addressable.
    // Example fences, quotes, nested lists and contributor links must not
    // shift --highlight or switch languages. Keep the rendered inline text.
    let mut selected = false;
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut list = false;
    let mut item = None::<String>;
    let mut finished = false;
    for (event, range) in Parser::new(section).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                let markdown = &section[range];
                match tag {
                    Tag::Heading { level: HeadingLevel::H3, .. } if depth == 0 => {
                        let heading = markdown.trim().trim_matches('#').trim();
                        selected = if english {
                            heading == "English"
                        } else {
                            matches!(heading, "中文" | "简体中文")
                        };
                    },
                    Tag::Heading { level: HeadingLevel::H1 | HeadingLevel::H2, .. }
                        if depth == 0 =>
                    {
                        selected = false
                    },
                    Tag::List(None) if selected && depth == 0 => list = true,
                    Tag::Item if list && depth == 1 && markdown.starts_with("- ") => {
                        item = Some(String::new());
                        finished = false;
                    },
                    Tag::List(_) | Tag::BlockQuote(_) | Tag::CodeBlock(_) if item.is_some() => {
                        finished = true
                    },
                    Tag::Link { .. } if markdown.starts_with("[#") => {
                        if let Some(text) = item.as_mut() {
                            for prefix in ["Addresses ", "对应 "] {
                                if let Some(body) = text.strip_suffix(prefix) {
                                    text.truncate(body.len());
                                    finished = true;
                                    break;
                                }
                            }
                        }
                    },
                    _ => {},
                }
                depth += 1;
            },
            Event::End(tag) => {
                depth -= 1;
                if depth == 1
                    && tag == TagEnd::Item
                    && let Some(text) = item.take()
                {
                    let text = text.trim();
                    if !text.is_empty() {
                        result.push(text.to_owned());
                    }
                }
                if depth == 0 {
                    list = false;
                }
            },
            Event::Text(text) | Event::Code(text) if !finished => {
                if let Some(item) = item.as_mut() {
                    item.push_str(&text);
                }
            },
            Event::SoftBreak | Event::HardBreak if !finished => {
                if let Some(item) = item.as_mut() {
                    item.push(' ');
                }
            },
            _ => {},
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

#[cfg(test)]
mod tests;
