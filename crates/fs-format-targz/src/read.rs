//! Pattern: Adapter - the read of an archive: the wrapper folder, the order, the duplicates.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::limits::Limits;
use crate::names::{clean, fold, is_wrapper};
use crate::refusal::Refusal;
use crate::walk::walk;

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

/// The one directory every entry sits in, when there is exactly one and it is named after the package.
pub(crate) fn common_top(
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
