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

use std::collections::BTreeSet;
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

/// The most bytes of one PAX record (the key-value text of an extension): a path, a size and a few more. A bound as a data floor.
const PAX_MAX: u64 = 64 * 1024;

/// One entry of the archive with the name and size of the records before it already applied.
struct Logical {
    path: String,
    kind: tar::EntryType,
    mode: u32,
}

/// Reads one record that is only text (a long name, a PAX record) into memory, but only if its HEADER size is within `bound`: a record
/// that claims gigabytes is refused before one byte of it is read (the tar crate itself would read the whole record into a vector).
fn record(entry: &mut dyn Read, size: u64, bound: u64) -> Result<Vec<u8>, Refusal> {
    if size > bound {
        return Err(Refusal::TooLarge);
    }
    let mut data = Vec::new();
    entry.take(size).read_to_end(&mut data)?;
    Ok(data)
}

/// A character that has no place in a name: every control character (NUL, a line break, an escape) and the invisible format characters that
/// change how a name is shown or break a line (bidirectional marks and overrides, zero-width marks, line and paragraph separators, the byte
/// order mark).
fn hostile(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{061C}'
                | '\u{FEFF}'
        )
}

/// The text of a name: UTF-8, no NUL inside (a trailing NUL of the long-name record is dropped).
fn name_text(mut data: Vec<u8>) -> Result<String, Refusal> {
    while data.last() == Some(&0) {
        data.pop();
    }
    String::from_utf8(data)
        .ok()
        .filter(|text| !text.chars().any(hostile))
        .ok_or(Refusal::LeavesDirectory)
}

/// Walks the entries in the order of the archive WITHOUT letting the tar crate resolve the long-name and PAX records (it reads those whole
/// into memory before any bound can apply): they are read here, within their own bounds, and applied to the entry that follows.
fn walk(
    bytes: &[u8],
    limits: Limits,
    stop: &dyn Fn() -> bool,
    each: &mut dyn FnMut(&Logical, &mut dyn Read) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let mut archive = open(bytes, limits);
    let mut seen = Seen::default();
    let mut long_path: Option<String> = None;
    let mut pax_size: Option<u64> = None;
    let name_bound = u64::try_from(limits.max_name_len)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    for entry in archive.entries()?.raw(true) {
        stopped(stop)?;
        let mut entry = entry?;
        let header_size = entry.header().size()?;
        let kind = entry.header().entry_type();
        if kind.is_gnu_longname() {
            seen.take(0, limits)?;
            long_path = Some(name_text(record(&mut entry, header_size, name_bound)?)?);
            continue;
        }
        if kind.is_gnu_longlink() || kind.is_pax_global_extensions() {
            seen.take(0, limits)?;
            let bound = if kind.is_gnu_longlink() {
                name_bound
            } else {
                PAX_MAX
            };
            record(&mut entry, header_size, bound)?;
            continue;
        }
        if kind.is_pax_local_extensions() {
            seen.take(0, limits)?;
            let data = record(&mut entry, header_size, PAX_MAX)?;
            for extension in tar::PaxExtensions::new(&data) {
                let extension = extension.map_err(|e| Refusal::Broken(e.to_string()))?;
                match extension.key() {
                    Ok("path") => {
                        let value = extension
                            .value()
                            .map_err(|e| Refusal::Broken(e.to_string()))?;
                        long_path = Some(name_text(value.as_bytes().to_vec())?);
                    }
                    Ok("size") => {
                        let value = extension
                            .value()
                            .map_err(|e| Refusal::Broken(e.to_string()))?;
                        pax_size = Some(
                            value
                                .parse::<u64>()
                                .map_err(|e| Refusal::Broken(e.to_string()))?,
                        );
                    }
                    _ => {}
                }
            }
            continue;
        }
        // a size in a PAX record must be the size of the header: the walk goes by the header, so a different one is a hidden size
        let size = match pax_size.take() {
            Some(pax) if pax != header_size => {
                return Err(if pax > limits.max_unpacked {
                    Refusal::TooLarge
                } else {
                    Refusal::Broken("a PAX size differs from the size of the header".into())
                });
            }
            _ => header_size,
        };
        seen.take(size, limits)?;
        let path = match long_path.take() {
            Some(path) => path,
            None => name_text(entry.header().path_bytes().into_owned())?,
        };
        let logical = Logical {
            path,
            kind,
            mode: entry.header().mode()?,
        };
        each(&logical, &mut entry)?;
    }
    Ok(())
}

/// The one directory every entry sits in, when there is exactly one and it is named after the package.
fn common_top(
    bytes: &[u8],
    name: &str,
    limits: Limits,
    stop: &dyn Fn() -> bool,
) -> Result<Option<OsString>, Refusal> {
    let mut top: Option<OsString> = None;
    let mut mixed = false;
    walk(bytes, limits, stop, &mut |entry, _| {
        if mixed {
            return Ok(());
        }
        let Some(path) = clean(Path::new(&entry.path), limits)? else {
            return Ok(());
        };
        let mut comps = path.components();
        let Some(Component::Normal(first)) = comps.next() else {
            mixed = true;
            return Ok(());
        };
        let nested = comps.next().is_some() || entry.kind.is_dir();
        if !nested || top.as_ref().is_some_and(|t| t != first) {
            mixed = true;
            return Ok(());
        }
        top = Some(first.to_owned());
        Ok(())
    })?;
    if mixed {
        return Ok(None);
    }
    // Only a directory named after the package is a wrapper; `bin/` or `share/` alone are content.
    Ok(top.filter(|t| t.to_str().is_some_and(|t| is_wrapper(t, name))))
}

/// What the caller does with one entry: its clean path, its [`Kind`] and, for a file, its content.
pub type Visit<'a> = dyn FnMut(&Path, Kind, &mut dyn Read) -> Result<(), Refusal> + 'a;

/// Reads the archive in `bytes` and hands every folder and regular file to `visit`, in the order of the archive: the path (relative, clean,
/// without a wrapper folder named after `name`), the [`Kind`] and, for a file, its content as a reader. The archive is judged as it goes:
/// the first refused entry ends the read with its [`Refusal`]; what `visit` was given before stays the caller's to undo. `stop` is asked
/// between the entries. A path given twice, or a path below a file, is refused.
///
/// The long-name and PAX records are read within their own bounds before they are applied, so a record that claims gigabytes never
/// reaches memory; the whole inflated stream is bounded too ([`Limits::max_inflated`]).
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
    let mut files: BTreeSet<PathBuf> = BTreeSet::new();
    let mut folders: BTreeSet<PathBuf> = BTreeSet::new();
    walk(bytes, limits, stop, &mut |entry, body| {
        // the old tar form of a folder is a "file" whose name ends in `/`
        let folder = entry.kind.is_dir() || entry.path.ends_with('/');
        let Some(path) = clean(Path::new(&entry.path), limits)? else {
            return Ok(());
        };
        let rel = match &top {
            Some(t) => match path.strip_prefix(t) {
                Ok(r) if r.as_os_str().is_empty() => return Ok(()),
                Ok(r) => r.to_owned(),
                Err(e) => return Err(Refusal::Broken(e.to_string())),
            },
            None => path,
        };
        if !(entry.kind.is_file() || entry.kind.is_dir()) {
            return Err(Refusal::LinkOrSpecial);
        }
        // a path below a file, or a file twice, or a file where a folder was: the later entry would replace or hide the earlier one
        let key = fold(&rel);
        if key.ancestors().skip(1).any(|up| files.contains(up))
            || (!folder && (files.contains(&key) || folders.contains(&key)))
        {
            return Err(Refusal::Duplicate);
        }
        if folder {
            if files.contains(&key) {
                return Err(Refusal::Duplicate);
            }
            folders.insert(key);
            return visit(&rel, Kind::Folder, &mut std::io::empty());
        }
        files.insert(key);
        let runnable = entry.mode & 0o111 != 0;
        visit(&rel, Kind::File { runnable }, body)
    })
}

/// The name of the wrapper folder of an archive made for `name`: exactly `name`, or `name-` and a version that starts with a digit
/// (`tasks-1.0.3`). Never a folder that only STARTS with the name (`tasksevil`, `tasks-evil`).
fn is_wrapper(folder: &str, name: &str) -> bool {
    match folder.strip_prefix(name) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix('-')
            .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit())),
        None => false,
    }
}

/// The path as a case-insensitive file system sees it: two names that differ only in case are one place on Windows and macOS. This is
/// simple case folding (`str::to_lowercase`), not full Unicode case folding: a pair such as `ß` and `SS` is not seen as one place here.
fn fold(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}
