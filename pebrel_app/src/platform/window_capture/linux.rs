//! Read only the GPUI client's own backing pixels, never a screen rectangle.
use std::io;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateGCAux, GetGeometryReply, ImageFormat, ImageOrder, MapState,
    VisualClass,
};
use x11rb::protocol::{ErrorKind, Event};

use super::{ClientFrame, checked_len};

type XResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(super) fn target(window: &gpui::Window) -> io::Result<u32> {
    let unsupported = || io::Error::new(io::ErrorKind::Unsupported, "Expected an X11 client");
    let handle = HasWindowHandle::window_handle(window).map_err(|_| unsupported())?;
    match handle.as_raw() {
        RawWindowHandle::Xcb(handle) => Ok(handle.window.get()),
        RawWindowHandle::Xlib(handle) => {
            u32::try_from(handle.window).ok().filter(|id| *id != 0).ok_or_else(unsupported)
        },
        _ => Err(unsupported()),
    }
}

/// `id` comes exclusively from `target` on the UI thread, not a caller-supplied XID.
pub(super) fn capture(id: u32) -> io::Result<ClientFrame> {
    // A private connection owns the pixmap and GC on every exit path, and has
    // its own event queue for the synchronous CopyArea completeness check.
    let (x, _) = x11rb::connect(None).map_err(io::Error::other)?;
    snapshot(&x, id).map_err(io::Error::other)
}

fn snapshot(x: &impl Connection, id: u32) -> XResult<ClientFrame> {
    let setup = x.setup();
    if id == 0 || setup.roots.iter().any(|screen| screen.root == id) {
        return Err("Not an X11 client window".into());
    }
    let attrs = x.get_window_attributes(id)?.reply()?;
    if attrs.map_state != MapState::VIEWABLE {
        return Err("The X11 client is not viewable".into());
    }
    let g = x.get_geometry(id)?.reply()?;
    let (width, height) = (u32::from(g.width), u32::from(g.height));
    let len = checked_len(width, height)?;
    let visual = setup
        .roots
        .iter()
        .filter(|screen| screen.root == g.root)
        .flat_map(|screen| &screen.allowed_depths)
        .filter(|depth| depth.depth == g.depth)
        .flat_map(|depth| &depth.visuals)
        .find(|v| v.visual_id == attrs.visual && v.class == VisualClass::TRUE_COLOR)
        .ok_or("Expected a TrueColor X11 visual")?;
    let masks = [visual.blue_mask, visual.green_mask, visual.red_mask];
    let format = setup
        .pixmap_formats
        .iter()
        .find(|f| f.depth == g.depth)
        .ok_or("Missing X11 pixmap format")?;
    if !matches!(format.bits_per_pixel, 16 | 24 | 32) || !matches!(format.scanline_pad, 8 | 16 | 32)
    {
        return Err("Unsupported X11 pixel layout".into());
    }
    let bytes = usize::from(format.bits_per_pixel / 8);
    let pad = usize::from(format.scanline_pad / 8);
    let stride = (usize::from(g.width) * bytes).next_multiple_of(pad);
    let little = setup.image_byte_order == ImageOrder::LSB_FIRST;
    let channels = masks.map(|mask| (mask, mask.trailing_zeros()));
    for (mask, shift) in channels {
        if mask == 0
            || mask.leading_zeros() < 32 - u32::from(format.bits_per_pixel)
            || mask.count_ones() > 16
            || (mask >> shift).trailing_ones() != mask.count_ones()
        {
            return Err("Invalid X11 color mask".into());
        }
    }

    let pixmap = x.generate_id()?;
    let offset = client_pixmap(x, id, pixmap, &g)?;
    let image = x
        .get_image(ImageFormat::Z_PIXMAP, pixmap, offset, offset, g.width, g.height, !0)?
        .reply()?;
    let size = stride * usize::from(g.height);
    if image.depth != g.depth || image.data.len() != size.next_multiple_of(4) {
        return Err("Invalid X11 image reply".into());
    }
    if little && bytes == 4 && masks == [0xff, 0xff00, 0xff0000] {
        let mut bgra = image.data;
        for pixel in bgra.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        return Ok(ClientFrame { width, height, bgra });
    }
    let mut bgra = Vec::with_capacity(len);
    for row in image.data[..size].chunks_exact(stride) {
        for src in row[..usize::from(g.width) * bytes].chunks_exact(bytes) {
            let mut raw = [0; 4];
            let pixel = if little {
                raw[..bytes].copy_from_slice(src);
                u32::from_le_bytes(raw)
            } else {
                raw[4 - bytes..].copy_from_slice(src);
                u32::from_be_bytes(raw)
            };
            let [b, g, r] = channels.map(|(mask, shift)| {
                let max = mask >> shift;
                ((((pixel & mask) >> shift) * 255 + max / 2) / max) as u8
            });
            bgra.extend_from_slice(&[b, g, r, 255]);
        }
    }
    Ok(ClientFrame { width, height, bgra })
}

fn name_pixmap(x: &impl Connection, id: u32, pixmap: u32) -> XResult<bool> {
    if !x.query_extension(b"Composite")?.reply()?.present {
        return Ok(false);
    }
    let version = x.composite_query_version(0, 4)?.reply()?;
    if (version.major_version, version.minor_version) < (0, 2) {
        return Ok(false);
    }
    match x.composite_name_window_pixmap(id, pixmap)?.check() {
        Ok(()) => Ok(true),
        Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Match => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn client_pixmap(x: &impl Connection, id: u32, pixmap: u32, g: &GetGeometryReply) -> XResult<i16> {
    if name_pixmap(x, id, pixmap)? {
        // Named pixmaps include the border. Reject a concurrent resize.
        let p = x.get_geometry(pixmap)?.reply()?;
        let border = g.border_width.checked_mul(2).ok_or("Invalid X11 border")?;
        if p.depth != g.depth
            || p.width.checked_sub(border) != Some(g.width)
            || p.height.checked_sub(border) != Some(g.height)
        {
            return Err("X11 pixmap geometry changed".into());
        }
        return Ok(i16::try_from(g.border_width)?);
    }

    // Bare Xvfb: redirecting now cannot recover pixels already lost to overlap.
    // CopyArea clips unavailable source regions. Graphics exposures default to
    // true; require NoExposure before reading even one byte of the destination.
    x.create_pixmap(g.depth, pixmap, id, g.width, g.height)?.check()?;
    let gc = x.generate_id()?;
    x.create_gc(gc, pixmap, &CreateGCAux::new())?.check()?;
    x.copy_area(id, pixmap, gc, 0, 0, 0, 0, g.width, g.height)?.check()?;
    match x.poll_for_event()? {
        Some(Event::NoExposure(event)) if event.drawable == pixmap => Ok(0),
        _ => Err("X11 client pixels are obscured or unavailable".into()),
    }
}

#[cfg(test)]
#[test]
#[ignore = "Only on a dedicated isolated 24-bit Xvfb with Composite and no window manager"]
fn isolated_xvfb_client_pixels() -> XResult<()> {
    use x11rb::protocol::composite::Redirect;
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};

    assert_eq!(std::env::var("PEBREL_ISOLATED_XVFB").as_deref(), Ok("1"));
    let (x, index) = x11rb::connect(None)?;
    let screen = &x.setup().roots[index];
    assert_eq!(screen.root_depth, 24);
    let window = |color: u32| -> XResult<u32> {
        let id = x.generate_id()?;
        x.create_window(
            24,
            id,
            screen.root,
            10,
            10,
            37,
            19,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new().background_pixel(color),
        )?
        .check()?;
        x.map_window(id)?.check()?;
        Ok(id)
    };
    let client = window(0x123456)?;
    let verify = || -> XResult<()> {
        let frame = capture(client)?;
        assert_eq!((frame.width, frame.height), (37, 19));
        assert_eq!(frame.bgra, [0x56, 0x34, 0x12, 255].repeat(37 * 19));
        Ok(())
    };
    verify()?;
    let cover = window(0xff0000)?;
    assert!(capture(client).is_err());
    x.unmap_window(cover)?.check()?;

    // Establish backing storage *before* painting and covering the client.
    x.composite_query_version(0, 4)?.reply()?;
    x.composite_redirect_window(client, Redirect::AUTOMATIC)?.check()?;
    x.clear_area(false, client, 0, 0, 0, 0)?.check()?;
    x.map_window(cover)?.check()?;
    verify()?;
    x.destroy_window(client)?.check()?;
    assert!(capture(client).is_err());
    Ok(())
}
