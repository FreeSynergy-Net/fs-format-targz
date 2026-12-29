//! The writing function: entries in, the bytes of a tar.gz out.
//!
//! Pattern: Guard - what is written must pass the same reader with the same `Limits`; Builder for the container (the crates `tar` and
//! `flate2` behind one function, used unchanged). The bytes are reproducible: the order given, one time stamp, owner root, the modes
//! given, a fixed level, no file name in the gzip header.

use std::collections::HashSet;
use std::path::Path;

use flate2::{Compression, GzBuilder};
use tar::Builder;

use crate::limits::Limits;
use crate::names::{clean, fold, name_text};
use crate::read::read;
use crate::refusal::Refusal;
use crate::walk::walk;
use crate::write_entry::WriteEntry;
use crate::write_header::append;
use crate::write_kind::WriteKind;
use crate::write_options::WriteOptions;
use crate::write_problem::{Stage, WriteProblem};
use crate::write_target::{check_target, passes_through_link};

/// The gzip level (the best the format has).
const LEVEL: u32 = 9;

/// The package name given to the reader for the check: it holds a NUL, which no accepted name holds, so no wrapper folder is ever taken off.
const NO_WRAPPER: &str = "\0";

/// The bits of a mode that may be set: the nine permission bits.
const PERMISSIONS: u32 = 0o777;

/// The bytes of a tar.gz that holds `entries` in the order given.
///
/// The bytes are reproducible: the same entries and options give the same bytes (the time stamp of `options` in every header and in the
/// gzip header, user and group 0 with the names `root`, the mode of each entry, no file name in the gzip header, level 9). With
/// [`WriteOptions::dot_prefix`] every name gets a leading `./`. The finished bytes are read back with the same `limits` before they are
/// returned, so an archive written here always passes the reading side. A symbolic link is the one thing [`read`] never gives out, so
/// for an archive that holds one the read-back is the reader's own walk (the same decoder, bounds, name rules and end checks) that
/// accepts the link entries.
///
/// A very compressible entry can trip the reader's inflated-size bound ([`Limits::max_inflated`]) on the writer's own output: the writer
/// then fails closed with [`Refusal::TooLarge`], it never returns an archive its own reader would refuse, and the entry is never altered
/// to get under the bound.
///
/// # Errors
/// [`WriteProblem::Refused`] before anything is written for too many entries or too many file bytes ([`Refusal::TooLarge`]), a name the
/// reader refuses, a name that starts with `./` or is too long, and a link target that is absolute or leaves the root
/// ([`Refusal::LeavesDirectory`]), a duplicate name or a name below a file or link ([`Refusal::Duplicate`]); with any [`Refusal`] of the
/// reader on the finished bytes; [`WriteProblem::KindMismatch`] when a name ending in `/` is not a directory or a directory name does not
/// end in `/`; [`WriteProblem::ModeNotAllowed`] for a mode with a bit outside `0o777`; [`WriteProblem::Container`] when the foreign tar
/// or gzip writer fails, with the stage in the word.
pub fn write(
    entries: &[WriteEntry],
    options: &WriteOptions,
    limits: &Limits,
) -> Result<Vec<u8>, WriteProblem> {
    check_entries(entries, limits)?;
    let gzip = GzBuilder::new()
        .mtime(options.mtime)
        .write(Vec::new(), Compression::new(LEVEL));
    let mut builder = Builder::new(gzip);
    for entry in entries {
        append(&mut builder, entry, *options)?;
    }
    let bytes = builder
        .into_inner()
        .and_then(flate2::write::GzEncoder::finish)
        .map_err(|_| WriteProblem::Container(Stage::Finish))?;
    read_back(&bytes, entries, *limits).map_err(WriteProblem::Refused)?;
    Ok(bytes)
}

/// The check of the finished bytes by the crate's own reader; a link is never given out by [`read`], so with a link the walk is used.
fn read_back(bytes: &[u8], entries: &[WriteEntry], limits: Limits) -> Result<(), Refusal> {
    let sink = |body: &mut dyn std::io::Read| {
        std::io::copy(body, &mut std::io::sink())
            .map(|_| ())
            .map_err(Refusal::from)
    };
    if entries
        .iter()
        .any(|entry| matches!(entry.kind, WriteKind::Symlink(_)))
    {
        return walk(bytes, limits, &|| false, &mut |logical, body| {
            if logical.kind.is_file() || logical.kind.is_dir() || logical.kind.is_symlink() {
                sink(body)
            } else {
                Err(Refusal::LinkOrSpecial)
            }
        });
    }
    read(bytes, NO_WRAPPER, limits, &|| false, &mut |_, _, body| {
        sink(body)
    })
}

/// Everything that is refused before one byte is written.
fn check_entries(entries: &[WriteEntry], limits: &Limits) -> Result<(), WriteProblem> {
    if entries.len() > limits.max_entries {
        return Err(WriteProblem::Refused(Refusal::TooLarge));
    }
    let total = entries
        .iter()
        .map(|entry| match &entry.kind {
            WriteKind::File(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            _ => 0,
        })
        .fold(0, u64::saturating_add);
    if total > limits.max_unpacked {
        return Err(WriteProblem::Refused(Refusal::TooLarge));
    }
    let mut seen = HashSet::new();
    let mut leaves = HashSet::new();
    let mut keys = Vec::with_capacity(entries.len());
    for entry in entries {
        let key = check_entry(entry, limits)?;
        if !seen.insert(key.clone()) {
            return Err(WriteProblem::Refused(Refusal::Duplicate));
        }
        if !matches!(entry.kind, WriteKind::Directory) {
            leaves.insert(key.clone());
        }
        keys.push(key);
    }
    // a link target may end at another link but never walk through one (two links can climb above the root together)
    let links: HashSet<_> = entries
        .iter()
        .zip(&keys)
        .filter(|(entry, _)| matches!(entry.kind, WriteKind::Symlink(_)))
        .map(|(_, key)| key.clone())
        .collect();
    for (entry, key) in entries.iter().zip(&keys) {
        if let WriteKind::Symlink(target) = &entry.kind
            && passes_through_link(key, target, &links)
        {
            return Err(WriteProblem::Refused(Refusal::LeavesDirectory));
        }
    }
    // nothing may sit below a file or a link: the later entry would be written through it
    if keys
        .iter()
        .any(|key| key.ancestors().skip(1).any(|up| leaves.contains(up)))
    {
        return Err(WriteProblem::Refused(Refusal::Duplicate));
    }
    Ok(())
}

/// The checks of one entry; gives its case-folded clean path.
fn check_entry(entry: &WriteEntry, limits: &Limits) -> Result<std::path::PathBuf, WriteProblem> {
    if entry.mode & !PERMISSIONS != 0 {
        return Err(WriteProblem::ModeNotAllowed);
    }
    if entry.name.starts_with("./") {
        return Err(WriteProblem::Refused(Refusal::LeavesDirectory));
    }
    let is_directory = matches!(entry.kind, WriteKind::Directory);
    if entry.name.ends_with('/') != is_directory {
        return Err(WriteProblem::KindMismatch);
    }
    let text = name_text(entry.name.clone().into_bytes()).map_err(WriteProblem::Refused)?;
    let path = clean(Path::new(&text), *limits)
        .map_err(WriteProblem::Refused)?
        .ok_or(WriteProblem::Refused(Refusal::LeavesDirectory))?;
    if let WriteKind::Symlink(target) = &entry.kind {
        check_target(&path, target, *limits).map_err(WriteProblem::Refused)?;
    }
    Ok(fold(&path))
}
