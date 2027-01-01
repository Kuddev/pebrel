//! Version 1, authenticated loopback only. Control records are JSON. PTY data is
//! binary (including NUL, invalid UTF-8 and partial escape sequences), never lines.
use std::io::{self, Read, Write};

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::event_loop::MouseBatch;
use pebrel_terminal::tty;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub(super) const CONTROL: usize = 1024 * 1024;
pub(super) const SNAPSHOT: usize = 128 * CONTROL;
pub(super) const CHUNK: usize = 64 * 1024;

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    List,
    Create {
        id: u64,
        identity: String,
        size: WindowSize,
        directory: Option<std::ffi::OsString>,
        options: tty::Options,
        history: usize,
        keyboard_protocol: bool,
        waking: bool,
    },
    Attach {
        id: u64,
        identity: String,
        observe: bool,
        #[serde(default)]
        hooks: bool,
    },
}

#[derive(Serialize, Deserialize)]
pub(super) enum Input {
    Bytes(Option<MouseBatch>),
    Resize(WindowSize),
    Preview(WindowSize),
    Metrics(WindowSize),
    Close,
    Detach,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Output {
    Ready {
        pid: u32,
        size: WindowSize,
        #[serde(default)]
        hooks: bool,
    },
    Hook {
        remote: bool,
    },
    Snapshot {
        size: WindowSize,
        title: Option<String>,
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<Box<crate::ai_hook::lifecycle::AgentCheckpoint>>,
    },
    Bytes,
    Resize {
        grid: WindowSize,
        pty: WindowSize,
    },
    Metrics(WindowSize),
    Realign(usize),
    Flush,
    ChildExit(i64),
    Failure(String),
    Exit,
}

pub(super) fn write_block(mut stream: impl Write, bytes: &[u8], max: usize) -> io::Result<()> {
    if bytes.len() > max {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "session frame too large"));
    }
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(bytes)
}

pub(super) fn read_block(mut stream: impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid session frame length"));
    }
    let mut data = vec![0; len];
    stream.read_exact(&mut data)?;
    Ok(data)
}

/// Enforce the same frame budget while encoding, before an oversized value
/// can grow an unbounded temporary buffer or emit an incomplete frame.
pub(super) fn encode(value: &impl Serialize, max: usize) -> io::Result<Vec<u8>> {
    struct Limited {
        data: Vec<u8>,
        max: usize,
    }
    impl Write for Limited {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.max - self.data.len() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "session frame too large"));
            }
            self.data.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut buffer = Limited { data: Vec::new(), max };
    serde_json::to_writer(&mut buffer, value)?;
    Ok(buffer.data)
}

pub(super) fn send(stream: impl Write, value: &impl Serialize) -> io::Result<()> {
    write_block(stream, &encode(value, CONTROL)?, CONTROL)
}

pub(super) fn receive<T: DeserializeOwned>(stream: impl Read) -> io::Result<T> {
    Ok(serde_json::from_slice(&read_block(stream, CONTROL)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_size_is_checked_including_escaping_before_publishing_the_length() {
        let text = "\n界\u{0}";
        let encoded = serde_json::to_vec(text).unwrap();
        assert_eq!(encode(&text, encoded.len()).unwrap(), encoded);
        assert!(encode(&text, encoded.len() - 1).is_err());
        let mut wire = Vec::new();
        assert!(send(&mut wire, &"a".repeat(CONTROL)).is_err());
        assert!(wire.is_empty());
    }

    #[test]
    fn blocks_do_not_cross_boundaries_or_trust_lengths() {
        let mut wire = Vec::new();
        write_block(&mut wire, b"\0\xff\x1b[", 4).unwrap();
        write_block(&mut wire, b"1m", 4).unwrap();
        let mut input = &wire[..];
        assert_eq!(read_block(&mut input, 4).unwrap(), b"\0\xff\x1b[");
        assert_eq!(read_block(&mut input, 4).unwrap(), b"1m");
        assert!(read_block(&wire[..6], 4).is_err());
        assert!(read_block(&u32::MAX.to_be_bytes()[..], SNAPSHOT).is_err());
    }
}
