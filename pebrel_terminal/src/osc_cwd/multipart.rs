//! OSC 1337 MultipartFile/FilePart/FileEnd form a contiguous transfer. No file
//! is opened or saved. Only the terminating record can publish a grid event.
use super::{MAX_IMAGE_PAYLOAD, OscEvent, decode_image};

// Allow 32 KiB chunks from slide renderers without lending all OSC metadata
// the multi-megabyte image budget. Part data is never decoded independently.
pub(super) const PART_LIMIT: usize = 1024 * 1024;

pub(super) struct Transfer {
    args: Vec<u8>,
    encoded: Vec<u8>,
    size: Option<usize>,
}

impl Transfer {
    pub(super) fn start(args: &[u8]) -> Option<Self> {
        let mut size = None;
        let mut inline = false;
        for field in args.split(|b| *b == b';') {
            if let Some(value) = field.strip_prefix(b"size=") {
                let count = std::str::from_utf8(value).ok()?.parse::<usize>().ok()?;
                if count > MAX_IMAGE_PAYLOAD / 4 * 3 || size.replace(count).is_some() {
                    return None;
                }
            }
            if let Some(value) = field.strip_prefix(b"inline=") {
                if inline || value != b"1" {
                    return None;
                }
                inline = true;
            }
        }
        inline.then(|| Self { args: args.to_vec(), encoded: Vec::new(), size })
    }

    pub(super) fn push(&mut self, part: &[u8]) -> Option<()> {
        let total = self.encoded.len().checked_add(part.len())?;
        if part.is_empty() || total > MAX_IMAGE_PAYLOAD - self.args.len() {
            return None;
        }
        if !part.iter().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(b)) {
            return None;
        }
        // Grow geometrically without reserving the untrusted declared size.
        if total > self.encoded.capacity() {
            let capacity = (self.encoded.capacity() * 2).max(total).min(MAX_IMAGE_PAYLOAD);
            self.encoded.try_reserve_exact(capacity - self.encoded.len()).ok()?;
        }
        self.encoded.extend_from_slice(part);
        Some(())
    }

    pub(super) fn finish(self) -> Option<OscEvent> {
        let event = decode_image(&self.args, &self.encoded)?;
        if let (Some(size), OscEvent::InlineImage { data, .. }) = (self.size, &event)
            && data.len() != size
        {
            return None;
        }
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc_cwd::CwdSniffer;

    #[test]
    fn multipart_rejects_downloads_ambiguous_headers_and_false_sizes() {
        for args in [
            "",
            "inline=0",
            "inline=0;inline=1",
            "inline=1;size=x",
            "inline=1;size=1;size=2",
            "inline=1;size=99999999",
        ] {
            assert!(Transfer::start(args.as_bytes()).is_none(), "{args}");
        }
        let mut parser = CwdSniffer::default();
        let wire = b"\x1b]1337;MultipartFile=inline=1;size=4\x07\x1b]1337;FilePart=R0lGODlhAQABAA==\x07\x1b]1337;FileEnd\x07";
        assert!(parser.feed(wire).is_empty());
        assert!(parser.multipart.is_none());
    }

    #[test]
    fn oversize_or_replaced_parts_do_not_pin_memory_or_join_other_images() {
        let mut transfer = Transfer::start(b"inline=1").unwrap();
        let chunk = vec![b'A'; PART_LIMIT];
        for _ in 1..MAX_IMAGE_PAYLOAD / PART_LIMIT {
            transfer.push(&chunk).unwrap();
        }
        assert!(transfer.push(&chunk).is_none());
        let mut parser = CwdSniffer::default();
        parser.feed(b"\x1b]1337;MultipartFile=inline=1\x07\x1b]1337;FilePart=");
        parser.feed(&chunk);
        assert!(parser.multipart.is_none());
        parser.feed(b"\x07");
        assert!(parser.payload.capacity() <= super::super::MAX_PAYLOAD);
        let start = b"\x1b]1337;MultipartFile=inline=1\x07";
        parser.feed(start);
        parser.feed(b"\x1b]1337;FilePart=AAAA\x07");
        parser.feed(start);
        assert!(parser.multipart.as_ref().unwrap().encoded.is_empty());
        assert!(matches!(
            parser.feed(b"\x1b]7;file:///next\x07").as_slice(),
            [(_, OscEvent::Cwd(_))]
        ));
        assert!(parser.multipart.is_none());
    }
}
