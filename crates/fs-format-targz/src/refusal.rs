//! Pattern: Value Object - why an archive was refused, and the guard that stops an inflate past its bound.

use std::fmt;
use std::io::Read;

use crate::limits::CANCELLED;

/// Why an archive was refused. The text of each is the word the install gives the person.
#[derive(Debug)]
#[non_exhaustive]
pub enum Refusal {
    /// An entry leaves its directory (`..`, an absolute path), or a name is too long.
    LeavesDirectory,
    /// An entry is a link or a special entry (device, fifo).
    LinkOrSpecial,
    /// A bound of [`Limits`] was reached.
    TooLarge,
    /// The offer was taken back between two entries.
    Cancelled,
    /// A path is given twice, or lies below a file, or a file takes the place of a folder.
    Duplicate,
    /// The bytes are not a gzip tar, or the visitor failed.
    Broken(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LeavesDirectory => f.write_str("archive entry leaves its directory"),
            Self::LinkOrSpecial => f.write_str("archive has a link or special entry"),
            Self::TooLarge => f.write_str("archive is larger than allowed"),
            Self::Duplicate => f.write_str("archive names a path twice or below a file"),
            Self::Cancelled => f.write_str(CANCELLED),
            Self::Broken(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Self {
        if error
            .get_ref()
            .is_some_and(<dyn std::error::Error + Send + Sync>::is::<InflatedTooMuch>)
        {
            Self::TooLarge
        } else {
            Self::Broken(error.to_string())
        }
    }
}

/// The marker error of [`Bounded`]: the stream inflated past [`Limits::max_inflated`].
#[derive(Debug)]
struct InflatedTooMuch;

impl fmt::Display for InflatedTooMuch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("archive is larger than allowed")
    }
}

impl std::error::Error for InflatedTooMuch {}

/// Pattern: Guard - a reader that stops with [`InflatedTooMuch`] once more than `left` bytes have come out of it.
pub(crate) struct Bounded<R> {
    pub(crate) inner: R,
    pub(crate) left: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        match self.left.checked_sub(n as u64) {
            Some(left) => {
                self.left = left;
                Ok(n)
            }
            None => Err(std::io::Error::other(InflatedTooMuch)),
        }
    }
}
