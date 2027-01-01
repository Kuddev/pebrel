use std::borrow::Cow;
use std::fmt::{self, Debug, Formatter};
use std::process::ExitStatus;
use std::sync::Arc;

use crate::term::ClipboardType;
use crate::vte::ansi::Rgb;

/// Terminal event.
///
/// These events instruct the UI over changes that can't be handled by the terminal emulation layer
/// itself.
#[derive(Clone)]
pub enum Event {
    /// Grid has changed possibly requiring a mouse cursor shape change.
    MouseCursorDirty,

    /// Window title change.
    Title(String),

    /// Reset to the default window title.
    ResetTitle,

    /// Shell-reported working directory (OSC 7 `file://` URI or OSC 9;9 path).
    ///
    /// vte drops these as "unhandled"; Nebula sniffs them out of the raw PTY
    /// stream so new tabs/splits can inherit the focused pane's directory,
    /// independent of the `NEBULA|cwd|branch` title convention (which only the
    /// bundled PowerShell prompt emits).
    CwdReport(String),

    /// An OSC 1337 or SIXEL image, placed at the ordered VT replay point.
    ///
    /// Grid cells own placement and lifetime; frontends only decode/cache pixels.
    InlineImage {
        data: crate::inline_image::ImageData,
        placement: crate::inline_image::ImagePlacement,
    },

    /// A Kitty protocol image, published once its cells are already in the grid.
    ///
    /// `data` is raw pixels (`channels` 3 = RGB, 4 = RGBA), never an encoded
    /// container: the protocol transfers pixels, and re-encoding them would put
    /// a compressor between the PTY reader and the frontend. `placement.layout`
    /// carries the bitmap's pixel size, so neither side divides by a cell size
    /// it may not know.
    KittyImage {
        data: std::sync::Weak<Vec<u8>>,
        channels: u8,
        placement: crate::inline_image::ImagePlacement,
    },

    /// OSC 133;C — a command started executing in this pane.
    CommandStart,

    /// OSC 133;D — the command finished. `exit_code` comes from Nebula's own
    /// shell integration (`133;D;<code>`); bare third-party `133;D` is `None`.
    CommandDone {
        exit_code: Option<i32>,
        /// OSC 133 B, C and D;0 arrived consecutively with no command text or output.
        empty_prompt_zone: bool,
    },

    /// OSC 1337 `SetUserVar` — a shell-integration variable (assistant
    /// queries and future channels).
    UserVar { name: String, value: String },

    /// OSC 9 — free-text notification from a program.
    Notify(String),

    /// OSC 9;4 — ConEmu 任务进度（`state` 原始码，`value` 为 0..=100）。
    /// Windows 任务栏原生支持这套语义，映射在消费端。
    Progress { state: u8, value: Option<u8> },

    /// OSC 7501 records changed; consumers read the latest bounded set from Term.
    ProgramStatusChanged,

    /// 已通过 SSH 通道令牌校验的远端 AI Hook 原始信封。
    AiHookEnvelope(Vec<u8>),

    /// Request to store a text string in the clipboard.
    ClipboardStore(ClipboardType, String),

    /// Request to write the contents of the clipboard to the PTY.
    ///
    /// The attached function is a formatter which will correctly transform the clipboard content
    /// into the expected escape sequence format.
    ClipboardLoad(ClipboardType, Arc<dyn Fn(&str) -> String + Sync + Send + 'static>),

    /// Request to write the RGB value of a color to the PTY.
    ///
    /// The attached function is a formatter which will correctly transform the RGB color into the
    /// expected escape sequence format.
    ColorRequest(usize, Arc<dyn Fn(Rgb) -> String + Sync + Send + 'static>),

    /// Write some text to the PTY.
    PtyWrite(String),

    /// A remote program started a ZMODEM transfer, which Pebrel does not
    /// implement. The stream has already queued the cancel sequence as a
    /// preceding `PtyWrite`; frontends only tell the user what happened.
    ZmodemCancelled(crate::zmodem::ZmodemOffer),

    /// Request to write the text area size.
    TextAreaSizeRequest(Arc<dyn Fn(WindowSize) -> String + Sync + Send + 'static>),

    /// Cursor blinking state has changed.
    CursorBlinkingChange,

    /// New terminal content available.
    Wakeup,

    /// Terminal bell ring.
    Bell,

    /// Shutdown request.
    Exit,

    /// Child process exited.
    ChildExit(ExitStatus),

    /// The PTY transport died without the child exiting first (console host
    /// crash, pipe failure, poller error). Carries a human-readable reason;
    /// the session is unrecoverable and `Exit` follows.
    PtyFailure(String),
}

impl Debug for Event {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Event::ClipboardStore(ty, text) => write!(f, "ClipboardStore({ty:?}, {text})"),
            Event::ClipboardLoad(ty, _) => write!(f, "ClipboardLoad({ty:?})"),
            Event::TextAreaSizeRequest(_) => write!(f, "TextAreaSizeRequest"),
            Event::ColorRequest(index, _) => write!(f, "ColorRequest({index})"),
            Event::PtyWrite(text) => write!(f, "PtyWrite({text})"),
            Event::ZmodemCancelled(offer) => write!(f, "ZmodemCancelled({offer:?})"),
            Event::Title(title) => write!(f, "Title({title})"),
            Event::CwdReport(cwd) => write!(f, "CwdReport({cwd})"),
            Event::InlineImage { data, placement } => {
                write!(f, "InlineImage({} bytes, id={})", data.len(), placement.id)
            },
            Event::KittyImage { data, channels, placement } => write!(
                f,
                "KittyImage({} bytes, {channels} channels, {}x{} cells, id={})",
                data.upgrade().map_or(0, |data| data.len()),
                placement.layout.columns,
                placement.layout.rows,
                placement.id
            ),
            Event::CommandStart => write!(f, "CommandStart"),
            Event::CommandDone { exit_code, .. } => write!(f, "CommandDone({exit_code:?})"),
            Event::UserVar { name, value } => {
                write!(f, "UserVar({name}, {} chars)", value.chars().count())
            },
            Event::Notify(text) => write!(f, "Notify({text})"),
            Event::Progress { state, value } => write!(f, "Progress({state}, {value:?})"),
            Event::ProgramStatusChanged => write!(f, "ProgramStatusChanged"),
            Event::AiHookEnvelope(envelope) => {
                write!(f, "AiHookEnvelope({} bytes)", envelope.len())
            },
            Event::CursorBlinkingChange => write!(f, "CursorBlinkingChange"),
            Event::MouseCursorDirty => write!(f, "MouseCursorDirty"),
            Event::ResetTitle => write!(f, "ResetTitle"),
            Event::Wakeup => write!(f, "Wakeup"),
            Event::Bell => write!(f, "Bell"),
            Event::Exit => write!(f, "Exit"),
            Event::ChildExit(status) => write!(f, "ChildExit({status:?})"),
            Event::PtyFailure(reason) => write!(f, "PtyFailure({reason})"),
        }
    }
}

/// Byte sequences are sent to a `Notify` in response to some events.
pub trait Notify {
    /// Notify that an escape sequence should be written to the PTY.
    ///
    /// TODO this needs to be able to error somehow.
    fn notify<B: Into<Cow<'static, [u8]>>>(&self, _: B);
}

#[derive(Copy, Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WindowSize {
    pub num_lines: u16,
    pub num_cols: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl crate::grid::Dimensions for WindowSize {
    #[inline]
    fn total_lines(&self) -> usize {
        usize::from(self.num_lines)
    }

    #[inline]
    fn screen_lines(&self) -> usize {
        usize::from(self.num_lines)
    }

    #[inline]
    fn columns(&self) -> usize {
        usize::from(self.num_cols)
    }
}

/// Types that are interested in when the display is resized.
pub trait OnResize {
    fn on_resize(&mut self, window_size: WindowSize);
}

/// Changes in the order committed by the PTY worker. Callbacks must not block,
/// call back into the terminal, or retain borrowed input beyond the call.
pub enum StreamChange<'a> {
    /// Raw PTY bytes and the total bytes still buffered for synchronized output after parsing.
    Output(&'a [u8], usize),
    /// Applied grid size and committed PTY size. A preview changes only the grid.
    Resize { grid: WindowSize, pty: WindowSize },
    /// Stream dimensions used for cell-size queries, independent of grid reflow.
    Metrics(WindowSize),
    /// Zero-based cursor row in the ConPTY viewport used to realign the grid.
    Realign(usize),
    /// The watchdog committed a synchronized update without its end marker.
    Flush,
}

/// Event Loop for notifying the renderer about terminal events.
pub trait EventListener {
    fn stream_change(&self, _change: StreamChange<'_>) {}

    fn send_event(&self, _event: Event) {}

    /// Whether the host currently accepts automatic views from shell command boundaries.
    fn automatic_command_views_enabled(&self) -> bool {
        true
    }

    /// The host chooses a renderer for a literal shell command. Core only owns its source range.
    fn command_view(
        &self,
        _shell: &str,
        _command: &str,
    ) -> Option<crate::inline_content::CommandView> {
        None
    }
}

/// Null sink for events.
pub struct VoidListener;

impl EventListener for VoidListener {}

/// Field payload of a shell-integration title (`NEBULA|cwd|branch|program`).
///
/// Shell scripts written into the shared data directory and remote bridges emit
/// the original `NEBULA|` marker, so concurrently running older installs keep
/// working. `PEBREL|` is accepted too, so a later switch is backward compatible.
pub fn shell_title_payload(title: &str) -> Option<&str> {
    title.strip_prefix("NEBULA|").or_else(|| title.strip_prefix("PEBREL|"))
}

#[cfg(test)]
mod shell_title_tests {
    use super::shell_title_payload;

    #[test]
    fn both_markers_carry_the_same_fields() {
        assert_eq!(shell_title_payload("NEBULA|/srv|main|"), Some("/srv|main|"));
        assert_eq!(shell_title_payload("PEBREL|/srv|main|"), Some("/srv|main|"));
        assert_eq!(shell_title_payload("vim NEBULA|x"), None);
        assert_eq!(shell_title_payload("nebula|/srv"), None);
    }
}
