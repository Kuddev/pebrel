//! Pull muted H.264 frames from the distribution's GStreamer codec on the media worker.
#[path = "gstreamer/api.rs"]
mod api;

use super::Frame;
use anyhow::{Result, ensure};
use gpui::StreamImageBudgets;
use std::{
    ffi::CString,
    fs::File,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const SOURCE_LIMIT: u64 = 32 * 1024 * 1024;
const FRAME_LIMIT: u64 = 4 * 1024 * 1024;

pub(super) struct Reader {
    // Transition the pipeline to NULL before closing fdsrc's borrowed file descriptor.
    pipeline: api::Pipeline,
    _file: File,
    budgets: StreamImageBudgets,
    sequence: u64,
    loops: u64,
    frames_this_loop: u64,
    pts: Duration,
}

impl Reader {
    pub(super) fn open(path: &Path, budgets: StreamImageBudgets) -> Result<Self> {
        // A FIFO with a video suffix must never strand the only decoder worker on open.
        let file = File::options().read(true).custom_flags(libc::O_NONBLOCK).open(path)?;
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file() && (1..=SOURCE_LIMIT).contains(&metadata.len()),
            "video source must be a regular file of at most 32 MiB"
        );
        let fd = file.as_raw_fd();
        // qtdemux's encoded caps are checked before avdec sees a packet. The one-slot
        // sink blocks upstream producers until the application asks for another frame.
        // videorate normalizes variable timestamps to the negotiated source cadence.
        let description = CString::new(format!(
            "fdsrc fd={fd} ! qtdemux ! video/x-h264,width=(int)[1,1280],height=(int)[1,720],framerate=(fraction)[1/10,60/1] ! \
             avdec_h264 max-threads=2 ! videoconvert ! videorate ! \
             video/x-raw,format=BGRA,framerate=(fraction)[1/10,60/1] ! \
             appsink name=frames max-buffers=1 drop=false sync=false enable-last-sample=false wait-on-eos=false"
        ))?;
        let pipeline = api::Pipeline::start(description)?;
        Ok(Self {
            pipeline,
            _file: file,
            budgets,
            sequence: 0,
            loops: 0,
            frames_this_loop: 0,
            pts: Duration::ZERO,
        })
    }

    pub(super) fn next_looping(&mut self, cancelled: &AtomicBool) -> Result<Frame> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            ensure!(!cancelled.load(Ordering::Acquire), "video source closed");
            ensure!(Instant::now() < deadline, "timed out waiting for a decoded H.264 frame");
            if let Some(sample) = self.pipeline.pull()? {
                let (width, height, rate, scale) = sample.layout()?;
                let bytes = u64::from(width) * u64::from(height) * 4;
                ensure!(
                    width <= 1280
                        && height <= 720
                        && bytes <= FRAME_LIMIT
                        && u64::from(rate) <= u64::from(scale) * 60,
                    "decoded video exceeds 720p/60 admission"
                );
                let lease = self.budgets.reserve(bytes)?;
                let mut pixels = vec![0; bytes as usize];
                sample.copy_into(&mut pixels)?;
                let delay =
                    Duration::from_nanos(1_000_000_000 * u64::from(scale) / u64::from(rate));
                let pts_100ns = (self.pts.as_nanos() / 100).min(i64::MAX as u128) as i64;
                self.pts = self.pts.saturating_add(delay);
                self.sequence += 1;
                self.frames_this_loop += 1;
                return Ok(Frame {
                    width,
                    height,
                    pixels,
                    delay,
                    pts_100ns,
                    sequence: self.sequence,
                    loops: self.loops,
                    lease,
                });
            }
            if self.pipeline.ended() {
                ensure!(self.frames_this_loop != 0, "video ended without an admitted H.264 frame");
                self.pipeline.rewind()?;
                self.frames_this_loop = 0;
                self.loops += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::StreamImageBudget;

    fn budgets() -> StreamImageBudgets {
        StreamImageBudgets::new(
            StreamImageBudget::new(32 * 1024 * 1024),
            StreamImageBudget::new(96 * 1024 * 1024),
        )
    }

    #[test]
    fn local_h264_preserves_dimensions_cadence_color_and_eos_rewind() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/theme-package/minimal-video.mp4");
        let local = StreamImageBudget::new(FRAME_LIMIT);
        let mut reader = Reader::open(
            &file,
            StreamImageBudgets::new(local.clone(), StreamImageBudget::new(FRAME_LIMIT)),
        )
        .unwrap();
        let cancelled = AtomicBool::new(false);
        // FFmpeg BGRA oracle at (80,45). GStreamer's YUV conversion can differ by a few levels.
        let center: [[u8; 4]; 6] = [
            [254, 0, 3, 255],
            [252, 5, 0, 255],
            [255, 214, 11, 255],
            [255, 216, 2, 255],
            [255, 206, 3, 255],
            [255, 194, 0, 255],
        ];
        let mut first = Vec::new();
        for index in 0..=center.len() {
            let frame = reader.next_looping(&cancelled).unwrap();
            assert_eq!(
                (frame.width, frame.height, frame.delay),
                (160, 90, Duration::from_millis(100))
            );
            assert_eq!(
                (frame.sequence, frame.loops),
                (index as u64 + 1, (index / center.len()) as u64)
            );
            let pixel =
                |x: usize, y: usize| &frame.pixels[(y * 160 + x) * 4..(y * 160 + x) * 4 + 4];
            for (actual, expected) in [
                (pixel(80, 45), center[index % center.len()]),
                (pixel(153, 84), [255, 255, 0, 255]),
            ] {
                assert!(
                    actual.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 8),
                    "{actual:?} vs {expected:?}"
                );
            }
            assert_eq!(local.used(), 160 * 90 * 4);
            if index == 0 {
                first.clone_from(&frame.pixels);
            } else if index == center.len() {
                assert_eq!(frame.pixels, first);
            }
        }
        assert_eq!(local.used(), 0);
        cancelled.store(true, Ordering::Release);
        assert!(reader.next_looping(&cancelled).is_err());
    }

    #[test]
    fn refuses_devices_and_oversized_files_before_initializing_the_codec() {
        assert!(Reader::open(Path::new("/dev/null"), budgets()).is_err());
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(SOURCE_LIMIT + 1).unwrap();
        assert!(Reader::open(file.path(), budgets()).is_err());
    }
}
