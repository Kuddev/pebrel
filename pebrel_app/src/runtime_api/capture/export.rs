use super::*;
use crate::runtime_api::cli;
use std::error::Error;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

pub(in crate::runtime_api) fn save(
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
    let result = response
        .result
        .as_mut()
        .ok_or_else(|| cli::CliError::new("invalid_response", "no capture payload"))?;
    store_response(result, request, output, old)?;
    cli::print_response(&response, pretty)
}

fn store_response(
    payload: &mut Value,
    request: Request,
    output: Option<PathBuf>,
    old: Option<RgbaImage>,
) -> Result<(), Box<dyn Error>> {
    let invalid = || cli::CliError::new("invalid_response", "invalid window capture response");
    let result = payload.as_object_mut().ok_or_else(invalid)?;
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn both_spellings_accept_local_paths_and_select_the_same_window() {
        use crate::cli::{ControlCommand, Options, Subcommands};
        use clap::Parser;
        for command in ["screenshot", "shot"] {
            let args = Options::try_parse_from([
                "pebrel",
                "ctl",
                command,
                "--window",
                "3",
                "--before",
                "earlier.png",
                "--highlight",
                "2",
                "--changes",
                "-o",
                "comparison.png",
            ])
            .unwrap();
            let Some(Subcommands::Ctl(ctl)) = args.subcommands else { panic!("missing ctl") };
            let ControlCommand::Screenshot { window, output, before, highlight, changes, .. } =
                ctl.command
            else {
                panic!("unexpected ctl command")
            };
            assert_eq!(window, Some(3));
            assert_eq!(highlight, Some(2));
            assert!(changes);
            assert_eq!(before.unwrap(), Path::new("earlier.png"));
            assert_eq!(output.unwrap(), Path::new("comparison.png"));
        }
    }

    #[test]
    fn saves_a_real_png_and_never_prints_the_encoded_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("comparison.png");
        let old = RgbaImage::from_pixel(100, 70, Rgba([7, 8, 9, 255]));
        let new = RgbaImage::from_pixel(100, 70, Rgba([120, 130, 140, 255]));
        let req = Request { window_id: Some(3), highlight: Some(1), ..Default::default() };
        let mut payload = json!({"window_id":3,"version":"2.7.0","format":"png","width":100,"height":70,"png_base64":STANDARD.encode(encode(&new).unwrap()),"changes":["修复惯性滚动。"]});
        store_response(&mut payload, req, Some(file.clone()), Some(old)).unwrap();
        assert_eq!(payload["highlight"], "修复惯性滚动。");
        assert!(payload.get("png_base64").is_none() && payload.get("changes").is_none());
        let image = baseline(&file).unwrap();
        assert_eq!(payload["width"], image.width());
        assert_eq!(payload["height"], image.height());
        assert_eq!(image.pixels().filter(|p| p.0 == [7, 8, 9, 255]).count(), 7000);
        assert_eq!(image.pixels().filter(|p| p.0 == [120, 130, 140, 255]).count(), 7000);
    }

    #[test]
    fn output_never_overwrites_a_baseline_or_decodes_non_png_input() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("original.png");
        let image = RgbaImage::from_pixel(8, 7, Rgba([6, 7, 8, 255]));
        save_new(&file, &encode(&image).unwrap()).unwrap();
        assert!(save_new(&file, b"not a png").is_err());
        assert_eq!(baseline(&file).unwrap(), image);
        assert!(baseline(dir.path()).is_err());
        assert!(decode(b"not a png").is_err());
    }
}
