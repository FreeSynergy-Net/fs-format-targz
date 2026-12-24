//! The reading side of the tar.gz format.
//!
//! Pattern: Adapter (the crates `tar` and `flate2` behind one function, [`read`]: the bytes of an archive in, its entries out one by one)
//! with Guard (every bound is data, [`Limits`]; every entry is judged before the caller sees it). The archive is HOSTILE input: it is read
//! in memory, nothing is written to disk, a link or special entry is refused, a path that leaves the archive is refused, a size that a PAX
//! record hides from the header is counted as the reader takes it. Bytes in, calls out: no file, process or clock, so the crate builds for
//! `wasm32-unknown-unknown`. The writing of files, the permission bits of the target and the list of what was installed are the install
//! kind's (`fs-os-linux`), not here.
//!
//! Moved out of `fs-os-targz` (`unpack.rs`); written with AI help (Claude Sonnet 5.5).
#![deny(missing_docs)]

use std::ffi::OsString;
use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;

/// The detail of the refusal when the bytes were withdrawn (the person cancelled).
pub const CANCELLED: &str = "cancelled by the person";

/// Pattern: Value Object - the bounds of one archive. Data, so the host can say its own; the floor in code is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most unpacked bytes of all entries together.
    pub max_unpacked: u64,
    /// The most entries.
    pub max_entries: usize,
    /// The longest path of one entry, in bytes.
    pub max_name_len: usize,
    /// The most bytes the gzip stream may inflate to (headers, padding and content together): the guard against a stream that inflates
    /// far beyond what its tar headers say. The default is the unpacked bound plus room for the headers of every allowed entry.
    pub max_inflated: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_unpacked: 4 * 1024 * 1024 * 1024,
            max_entries: 100_000,
            max_name_len: 4096,
            // 4 GiB of content + 1536 bytes (header and padding) for each of 100 000 entries + 1 MiB of PAX records
            max_inflated: 4 * 1024 * 1024 * 1024 + 100_000 * 1536 + 1024 * 1024,
        }
    }
}

/// What one entry is: a folder, or a file that can (or cannot) be run. Links and special entries are never given out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder.
    Folder,
    /// A regular file; `runnable` when the archive gives it an execute bit (the other mode bits are never carried over).
    File {
        /// An execute bit was set.
        runnable: bool,
    },
}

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
    /// The bytes are not a gzip tar, or the visitor failed.
    Broken(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LeavesDirectory => f.write_str("archive entry leaves its directory"),
            Self::LinkOrSpecial => f.write_str("archive has a link or special entry"),
            Self::TooLarge => f.write_str("archive is larger than allowed"),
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
struct Bounded<R> {
    inner: R,
    left: u64,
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

/// What one pass over the archive has seen so far.
#[derive(Default)]
struct Seen {
    entries: usize,
    bytes: u64,
}

impl Seen {
    /// `size` is the size the reader really takes (a PAX record overrides the header field).
    fn take(&mut self, size: u64, limits: Limits) -> Result<(), Refusal> {
        self.entries += 1;
        self.bytes = self.bytes.saturating_add(size);
        if self.entries > limits.max_entries || self.bytes > limits.max_unpacked {
            return Err(Refusal::TooLarge);
        }
        Ok(())
    }
}

/// An entry path without `.` parts; `None` when it is empty (the archive root) or leaves its directory.
fn clean(path: &Path, limits: Limits) -> Result<Option<PathBuf>, Refusal> {
    if path.as_os_str().len() > limits.max_name_len {
        return Err(Refusal::LeavesDirectory);
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(n) => out.push(n),
            _ => return Err(Refusal::LeavesDirectory),
        }
    }
    Ok((!out.as_os_str().is_empty()).then_some(out))
}

fn open(bytes: &[u8], limits: Limits) -> tar::Archive<Bounded<GzDecoder<&[u8]>>> {
    tar::Archive::new(Bounded {
        inner: GzDecoder::new(bytes),
        left: limits.max_inflated,
    })
}

fn stopped(stop: &dyn Fn() -> bool) -> Result<(), Refusal> {
    if stop() {
        Err(Refusal::Cancelled)
    } else {
        Ok(())
    }
}

/// The one directory every entry sits in, when there is exactly one and it is named after the package.
fn common_top(
    bytes: &[u8],
    name: &str,
    limits: Limits,
    stop: &dyn Fn() -> bool,
) -> Result<Option<OsString>, Refusal> {
    let mut top: Option<OsString> = None;
    let mut seen = Seen::default();
    for entry in open(bytes, limits).entries()? {
        stopped(stop)?;
        let entry = entry?;
        seen.take(entry.size(), limits)?;
        let Some(path) = clean(&entry.path()?, limits)? else {
            continue;
        };
        let mut comps = path.components();
        let Some(Component::Normal(first)) = comps.next() else {
            return Ok(None);
        };
        let nested = comps.next().is_some() || entry.header().entry_type().is_dir();
        if !nested || top.as_ref().is_some_and(|t| t != first) {
            return Ok(None);
        }
        top = Some(first.to_owned());
    }
    // Only a directory named after the package is a wrapper; `bin/` or `share/` alone are content.
    Ok(top.filter(|t| t.to_str().is_some_and(|t| t.starts_with(name))))
}

/// What the caller does with one entry: its clean path, its [`Kind`] and, for a file, its content.
pub type Visit<'a> = dyn FnMut(&Path, Kind, &mut dyn Read) -> Result<(), Refusal> + 'a;

/// Reads the archive in `bytes` and hands every folder and regular file to `visit`, in the order of the archive: the path (relative, clean,
/// without a wrapper folder named after `name`), the [`Kind`] and, for a file, its content as a reader. The archive is judged as it goes:
/// the first refused entry ends the read with its [`Refusal`]; what `visit` was given before stays the caller's to undo. `stop` is asked
/// between the entries.
///
/// # Errors
/// [`Refusal`] for the archive, or whatever `visit` returns as [`Refusal::Broken`].
pub fn read(
    bytes: &[u8],
    name: &str,
    limits: Limits,
    stop: &dyn Fn() -> bool,
    visit: &mut Visit<'_>,
) -> Result<(), Refusal> {
    let top = common_top(bytes, name, limits, stop)?;
    let mut seen = Seen::default();
    for entry in open(bytes, limits).entries()? {
        stopped(stop)?;
        let mut entry = entry?;
        seen.take(entry.size(), limits)?;
        let kind = entry.header().entry_type();
        // the old tar form of a folder is a "file" whose name ends in `/`
        let folder = kind.is_dir() || entry.path_bytes().ends_with(b"/");
        let Some(path) = clean(&entry.path()?, limits)? else {
            continue;
        };
        let rel = match &top {
            Some(t) => match path.strip_prefix(t) {
                Ok(r) if r.as_os_str().is_empty() => continue,
                Ok(r) => r.to_owned(),
                Err(e) => return Err(Refusal::Broken(e.to_string())),
            },
            None => path,
        };
        if !(kind.is_file() || kind.is_dir()) {
            return Err(Refusal::LinkOrSpecial);
        }
        if folder {
            visit(&rel, Kind::Folder, &mut std::io::empty())?;
            continue;
        }
        let runnable = entry.header().mode()? & 0o111 != 0;
        visit(&rel, Kind::File { runnable }, &mut entry)?;
    }
    Ok(())
}
