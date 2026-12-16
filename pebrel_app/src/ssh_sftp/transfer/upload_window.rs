//! Size pipelined SFTP writes from the rate at which the server releases write slots.

use std::time::{Duration, Instant};

use super::super::limits::{TRANSFER_CHUNK, UPLOAD_WINDOW};

const INITIAL_CHUNK: usize = 256;
const MIN_CHUNK: usize = 128;
const QUEUE_BUDGET: Duration = Duration::from_millis(75);

pub(super) struct UploadWindow {
    chunk_size: usize,
    queued_requests: usize,
    queued_bytes: usize,
    previous: Option<(usize, Instant)>,
    target_time: Duration,
}

impl UploadWindow {
    pub(super) fn new(open_time: Duration) -> Self {
        Self {
            chunk_size: INITIAL_CHUNK,
            queued_requests: 0,
            queued_bytes: 0,
            previous: None,
            target_time: open_time.min(Duration::from_secs(2)) + QUEUE_BUDGET,
        }
    }

    pub(super) fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    pub(super) fn queued(&mut self, bytes: usize) {
        self.queued_bytes += bytes;
        self.queued_requests += 1;
        if self.queued_requests == UPLOAD_WINDOW {
            let bytes = std::mem::take(&mut self.queued_bytes);
            self.queued_requests = 0;
            self.window_queued(bytes, Instant::now());
        }
    }

    fn window_queued(&mut self, bytes: usize, now: Instant) {
        // russh-sftp accepts the very first window immediately. Queuing another
        // complete window requires an acknowledgement for every previous slot.
        let Some((acknowledged, start)) = self.previous.replace((bytes, now)) else { return };
        let elapsed = now.duration_since(start).max(Duration::from_micros(1));
        let target = acknowledged as f64 * self.target_time.as_secs_f64() / elapsed.as_secs_f64();
        // A burst of cached acknowledgements can double a window, up to the
        // interoperable packet limit. A slow window can shrink immediately.
        self.chunk_size = ((target / UPLOAD_WINDOW as f64) as usize)
            .clamp(MIN_CHUNK, (self.chunk_size * 2).min(TRANSFER_CHUNK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_rtt_fast_links_reach_full_packets_and_a_slow_link_shrinks() {
        let rtt = Duration::from_millis(150);
        let mut window = UploadWindow::new(rtt);
        let mut now = Instant::now();
        for _ in 0..40 {
            window.window_queued(window.chunk_size() * UPLOAD_WINDOW, now);
            now += rtt;
        }
        assert_eq!(window.chunk_size(), TRANSFER_CHUNK);
        window.window_queued(TRANSFER_CHUNK * UPLOAD_WINDOW, now + Duration::from_secs(5));
        assert!(window.chunk_size() * UPLOAD_WINDOW < 100 * 1024);
    }

    #[test]
    fn instantaneous_first_window_does_not_expand_the_queue() {
        let mut window = UploadWindow::new(Duration::ZERO);
        let now = Instant::now();
        let bytes = window.chunk_size() * UPLOAD_WINDOW;
        window.window_queued(bytes, now);
        assert_eq!(window.chunk_size() * UPLOAD_WINDOW, 16 * 1024);
        window.window_queued(bytes, now + Duration::from_secs(10));
        assert_eq!(window.chunk_size(), MIN_CHUNK);
    }
}
