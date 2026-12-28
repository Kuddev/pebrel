//! Input sources for a single Runtime request. The body never travels in CLI arguments.

use super::*;
use std::io::{self, Read};

#[derive(Args, Debug)]
pub struct RequestSource {
    /// Read a UTF-8 JSON object containing method and params through EOF.
    #[clap(long, conflicts_with = "file", required_unless_present = "file")]
    stdin: bool,
    /// Read the request body from a UTF-8 JSON file.
    #[clap(long, value_hint = ValueHint::FilePath, conflicts_with = "stdin")]
    file: Option<PathBuf>,
}

impl RequestSource {
    pub(crate) fn read(self, limit: usize) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        match (self.stdin, self.file) {
            (true, None) => io::stdin().take(limit as u64).read_to_end(&mut bytes)?,
            (false, Some(path)) => {
                std::fs::File::open(path)?.take(limit as u64).read_to_end(&mut bytes)?
            },
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "choose --stdin or --file",
                ));
            },
        };
        Ok(bytes)
    }
}
