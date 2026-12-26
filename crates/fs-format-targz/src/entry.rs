//! Pattern: Adapter - the read of ONE named file of an archive, on the same walk as [`read`](crate::read).

use std::io::Read;
use std::path::{Component, Path};

use crate::limits::Limits;
use crate::names::hostile;
use crate::read::{Kind, read};
use crate::refusal::Refusal;

/// What the walk found at the wanted path, judged only after the whole archive was accepted.
enum Found {
    Nothing,
    File(Vec<u8>),
    NotAFile,
    TooBig,
}

/// A wanted path is relative to the wrapper folder: one or more parts, each non-empty, no `.` or `..`, no `\`, no control or invisible
/// format character, within `limits.max_name_len` (the part rules of the entry names, never weaker).
fn check_wanted(wanted: &str, limits: Limits) -> Result<(), Refusal> {
    let plain = !wanted.is_empty()
        && wanted.len() <= limits.max_name_len
        && !wanted.contains('\\')
        && !wanted.chars().any(hostile)
        && wanted
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && Path::new(wanted)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
    if plain {
        Ok(())
    } else {
        Err(Refusal::LeavesDirectory)
    }
}

/// Reads ONE regular file of the archive in `bytes` into memory: the entry at `wanted`, a path relative to the wrapper folder (the
/// folder named after `name` is taken off, as in [`read`]). Nothing is written to disk and nothing is unpacked.
///
/// This is [`read`] with a visitor that keeps one body: the same decoder, the same bounds ([`Limits`]), the same refusals, and the walk
/// always goes to the END of the archive (trailing data, a missing end marker, a duplicate or a bad name further on) before any answer, so
/// an archive that [`read`] refuses is refused here with the same [`Refusal`], never answered from a prefix.
///
/// `max_bytes` bounds the one entry in memory (a declaration is small; [`Limits`] has only a bound for all entries together, so the
/// bound of the one entry is the caller's to say, and never more than `limits.max_unpacked`). `stop` is asked between the entries.
///
/// Returns `Ok(None)` when the archive is good and has no entry at `wanted`.
///
/// # Errors
/// [`Refusal`] for the archive as [`read`]; [`Refusal::LeavesDirectory`] for a bad `wanted`; [`Refusal::TooLarge`] for an entry over
/// the bound (no partial bytes); [`Refusal::Broken`] when `wanted` names a folder (a link or special entry is already refused as
/// [`Refusal::LinkOrSpecial`] by the walk).
pub fn read_entry(
    bytes: &[u8],
    name: &str,
    limits: Limits,
    stop: &dyn Fn() -> bool,
    wanted: &str,
    max_bytes: u64,
) -> Result<Option<Vec<u8>>, Refusal> {
    check_wanted(wanted, limits)?;
    let bound = max_bytes.min(limits.max_unpacked);
    let target = Path::new(wanted);
    let mut found = Found::Nothing;
    read(bytes, name, limits, stop, &mut |path, kind, body| {
        if path != target {
            return Ok(());
        }
        found = match kind {
            Kind::Folder => Found::NotAFile,
            Kind::File { .. } => {
                let mut data = Vec::new();
                body.take(bound.saturating_add(1)).read_to_end(&mut data)?;
                if data.len() as u64 > bound {
                    Found::TooBig
                } else {
                    Found::File(data)
                }
            }
        };
        Ok(())
    })?;
    match found {
        Found::Nothing => Ok(None),
        Found::File(data) => Ok(Some(data)),
        Found::TooBig => Err(Refusal::TooLarge),
        Found::NotAFile => Err(Refusal::Broken(
            "the wanted entry is not a regular file".into(),
        )),
    }
}
