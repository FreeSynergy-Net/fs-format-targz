//! Pattern: Adapter - the read of ONE file name in every folder directly below the wrapper, on the same walk as [`read`](crate::read).

use std::io::Read;
use std::path::{Component, Path};

use crate::limits::Limits;
use crate::names::hostile;
use crate::read::{Kind, common_top, read};
use crate::refusal::Refusal;

/// One match of [`read_named_at_depth_one`]: the folder below the wrapper and the bytes of the file in it.
///
/// `folder` is the name of an archive entry and nothing more: a caller that uses it as a program name parses it as one first (the
/// reader only guarantees one plain path part, not the rules of a program name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedEntry {
    /// The name of the folder directly below the wrapper folder: one plain path part, never containing `/`.
    pub folder: String,
    /// The content of the file, valid UTF-8 text.
    pub bytes: Vec<u8>,
}

/// What went wrong with a match; judged only after the whole archive was accepted.
enum Problem {
    TooMany,
    TooBig,
    NotText,
    IsFolder,
}

/// Text: valid UTF-8, no NUL and no control character except a line feed, a tab and a carriage return.
fn is_text(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|t| {
        t.chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r'))
    })
}

/// The folder and the file of a clean path relative to the wrapper: exactly two plain parts, else `None`.
fn two_parts(path: &Path) -> Option<(&str, &str)> {
    let mut parts = path.components().map(|c| match c {
        Component::Normal(part) => part.to_str(),
        _ => None,
    });
    let (folder, file) = (parts.next()??, parts.next()??);
    parts.next().is_none().then_some((folder, file))
}

/// Reads, in memory, every regular file named exactly `file_name` that sits directly in a folder directly below the wrapper folder:
/// `<name>/<folder>/<file_name>` (the wrapper is depth 1, the folder depth 2). The matches come back in the order of the archive.
/// Entries of that name at other depths (in the wrapper itself, or deeper than the folder) are not matches and are ignored. The
/// content is not parsed.
///
/// This is [`read`] with a visitor: the same decoder, bounds ([`Limits`]) and refusals, and the walk always goes to the END of the
/// archive before any answer, so an archive that [`read`] refuses is refused here with the same [`Refusal`]. The archive must also have
/// exactly one wrapper folder named after `name`, else the depth would mean something else. `stop` is asked between the entries.
///
/// `max_entry_bytes` bounds each match (never more than `limits.max_unpacked`); `max_entries` bounds the number of matches.
///
/// # Errors
/// [`Refusal`] for the archive as [`read`]; [`Refusal::LeavesDirectory`] for a bad `file_name` (empty, `.`, `..`, a `/` or `\`, a control
/// or invisible character); [`Refusal::Broken`] when there is no single wrapper folder or when a folder is named `file_name`;
/// [`Refusal::TooLarge`] for more than `max_entries` matches or a match over the bound (no partial bytes); [`Refusal::NotText`] for a
/// match that is not text.
pub fn read_named_at_depth_one(
    bytes: &[u8],
    name: &str,
    limits: Limits,
    stop: &dyn Fn() -> bool,
    file_name: &str,
    max_entry_bytes: u64,
    max_entries: usize,
) -> Result<Vec<NamedEntry>, Refusal> {
    let plain = !file_name.is_empty()
        && file_name.len() <= limits.max_name_len
        && file_name != "."
        && file_name != ".."
        && !file_name.contains(['/', '\\'])
        && !file_name.chars().any(hostile);
    if !plain {
        return Err(Refusal::LeavesDirectory);
    }
    if common_top(bytes, name, limits, stop)?.is_none() {
        return Err(Refusal::Broken(
            "the archive has no single wrapper folder named after the package".into(),
        ));
    }
    let bound = max_entry_bytes.min(limits.max_unpacked);
    let mut found: Vec<NamedEntry> = Vec::new();
    let mut count = 0usize;
    let mut problem: Option<Problem> = None;
    read(bytes, name, limits, stop, &mut |path, kind, body| {
        let Some((folder, _)) = two_parts(path).filter(|(_, file)| *file == file_name) else {
            return Ok(());
        };
        if problem.is_some() {
            return Ok(());
        }
        if matches!(kind, Kind::Folder) {
            problem = Some(Problem::IsFolder);
            return Ok(());
        }
        count += 1;
        if count > max_entries {
            problem = Some(Problem::TooMany);
            return Ok(());
        }
        let mut data = Vec::new();
        body.take(bound.saturating_add(1)).read_to_end(&mut data)?;
        if data.len() as u64 > bound {
            problem = Some(Problem::TooBig);
        } else if !is_text(&data) {
            problem = Some(Problem::NotText);
        } else {
            found.push(NamedEntry {
                folder: folder.to_owned(),
                bytes: data,
            });
        }
        Ok(())
    })?;
    match problem {
        None => Ok(found),
        Some(Problem::TooMany | Problem::TooBig) => Err(Refusal::TooLarge),
        Some(Problem::NotText) => Err(Refusal::NotText),
        Some(Problem::IsFolder) => Err(Refusal::Broken(
            "a folder has the name of the wanted file".into(),
        )),
    }
}
