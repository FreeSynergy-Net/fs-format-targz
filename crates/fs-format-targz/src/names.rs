//! Pattern: Guard - what may be a name: clean paths, no hostile characters, the wrapper folder, the case-folded key.

use std::path::{Component, Path, PathBuf};

use fs_lib_package_spec::is_format_character;

use crate::limits::Limits;
use crate::refusal::Refusal;

/// An entry path without `.` parts; `None` when it is empty (the archive root) or leaves its directory.
pub(crate) fn clean(path: &Path, limits: Limits) -> Result<Option<PathBuf>, Refusal> {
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

/// A character that has no place in a name: every control character (NUL, a line break, an escape) and every invisible format character
/// (the whole Unicode category `Cf` and the line and paragraph separators: the ONE list of `fs-lib-package-spec`).
pub(crate) fn hostile(c: char) -> bool {
    c.is_control() || is_format_character(c)
}

/// The text of a name: UTF-8, no NUL inside (a trailing NUL of the long-name record is dropped).
pub(crate) fn name_text(mut data: Vec<u8>) -> Result<String, Refusal> {
    while data.last() == Some(&0) {
        data.pop();
    }
    String::from_utf8(data)
        .ok()
        .filter(|text| !text.chars().any(hostile))
        .ok_or(Refusal::LeavesDirectory)
}

/// The name of the wrapper folder of an archive made for `name`: exactly `name`, or `name-` and a version that starts with a digit
/// (`tasks-1.0.3`). Never a folder that only STARTS with the name (`tasksevil`, `tasks-evil`).
pub(crate) fn is_wrapper(folder: &str, name: &str) -> bool {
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
pub(crate) fn fold(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

#[cfg(test)]
#[path = "names_table_tests.rs"]
mod table_tests;
