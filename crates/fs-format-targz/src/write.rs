//! The writing function: entries in, the bytes of a tar.gz out.
//!
//! Pattern: Guard - what is written must pass the same reader with the same `Limits`; Builder for the container (the crates `tar` and
//! `flate2` behind one function, used unchanged). The bytes are reproducible: the order given, time stamp 0, owner root, fixed modes, a
//! fixed level, no file name in the gzip header.

use std::collections::HashSet;
use std::path::Path;

use flate2::{Compression, GzBuilder};
use tar::{Builder, EntryType, Header};

use crate::limits::Limits;
use crate::names::{clean, fold, name_text};
use crate::read::read;
use crate::refusal::Refusal;
use crate::write_entry::WriteEntry;
use crate::write_problem::{Stage, WriteProblem};

/// The gzip level (the best the format has).
const LEVEL: u32 = 9;

/// The package name given to the reader for the check: it holds a NUL, which no accepted name holds, so no wrapper folder is ever taken off.
const NO_WRAPPER: &str = "\0";

/// The bytes of a tar.gz that holds `entries` in the order given.
///
/// The bytes are reproducible: the same entries give the same bytes (time stamp 0, user and group 0 with empty names, mode `0o755` for a
/// directory or an executable file and `0o644` otherwise, no file name in the gzip header, level 9). The finished bytes are read by this
/// crate's own [`read`] with the same `limits` before they are returned, so an archive written here always passes the reading side.
///
/// A very compressible entry can trip the reader's inflated-size bound ([`Limits::max_inflated`]) on the writer's own output: the writer
/// then fails closed with [`Refusal::TooLarge`], it never returns an archive its own reader would refuse, and the entry is never altered
/// to get under the bound.
///
/// # Errors
/// [`WriteProblem::Refused`] before anything is written for too many entries or too many bytes ([`Refusal::TooLarge`]), a name the reader
/// refuses or that is too long ([`Refusal::LeavesDirectory`]) and a duplicate name ([`Refusal::Duplicate`]); with any [`Refusal`] of the
/// reader on the finished bytes; [`WriteProblem::DirectoryWithBytes`] for a name ending in `/` that carries bytes;
/// [`WriteProblem::Container`] when the foreign tar or gzip writer fails, with the stage in the word.
pub fn write(entries: &[WriteEntry], limits: &Limits) -> Result<Vec<u8>, WriteProblem> {
    check_entries(entries, limits)?;
    let gzip = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::new(LEVEL));
    let mut builder = Builder::new(gzip);
    for entry in entries {
        append(&mut builder, entry)?;
    }
    let bytes = builder
        .into_inner()
        .and_then(flate2::write::GzEncoder::finish)
        .map_err(|_| WriteProblem::Container(Stage::Finish))?;
    read(&bytes, NO_WRAPPER, *limits, &|| false, &mut |_, _, body| {
        std::io::copy(body, &mut std::io::sink())
            .map(|_| ())
            .map_err(Refusal::from)
    })
    .map_err(WriteProblem::Refused)?;
    Ok(bytes)
}

/// Everything that is refused before one byte is written.
fn check_entries(entries: &[WriteEntry], limits: &Limits) -> Result<(), WriteProblem> {
    if entries.len() > limits.max_entries {
        return Err(WriteProblem::Refused(Refusal::TooLarge));
    }
    let total = entries
        .iter()
        .map(|entry| u64::try_from(entry.bytes.len()).unwrap_or(u64::MAX))
        .fold(0, u64::saturating_add);
    if total > limits.max_unpacked {
        return Err(WriteProblem::Refused(Refusal::TooLarge));
    }
    let mut seen = HashSet::new();
    for entry in entries {
        let text = name_text(entry.name.clone().into_bytes()).map_err(WriteProblem::Refused)?;
        let path = clean(Path::new(&text), *limits)
            .map_err(WriteProblem::Refused)?
            .ok_or(WriteProblem::Refused(Refusal::LeavesDirectory))?;
        if !seen.insert(fold(&path)) {
            return Err(WriteProblem::Refused(Refusal::Duplicate));
        }
        if entry.name.ends_with('/') && !entry.bytes.is_empty() {
            return Err(WriteProblem::DirectoryWithBytes);
        }
    }
    Ok(())
}

fn append<W: std::io::Write>(
    builder: &mut Builder<W>,
    entry: &WriteEntry,
) -> Result<(), WriteProblem> {
    let directory = entry.name.ends_with('/');
    let mut header = Header::new_gnu();
    header.set_entry_type(if directory {
        EntryType::Directory
    } else {
        EntryType::Regular
    });
    header.set_size(u64::try_from(entry.bytes.len()).unwrap_or(u64::MAX));
    header.set_mode(if directory || entry.executable {
        0o755
    } else {
        0o644
    });
    header.set_mtime(0);
    header.set_uid(0);
    header.set_gid(0);
    header
        .set_username("")
        .and_then(|()| header.set_groupname(""))
        .map_err(|_| WriteProblem::Container(Stage::Start))?;
    builder
        .append_data(&mut header, &entry.name, entry.bytes.as_slice())
        .map_err(|_| WriteProblem::Container(Stage::Bytes))
}
