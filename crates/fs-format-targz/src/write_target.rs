//! The target of a symbolic link to write.
//!
//! Pattern: Guard - the target must stay inside the archive root, judged by the same part rules as an entry name (UTF-8, no control or
//! invisible format character, within the name bound); the reader never gives a link out, so this is the writer's own rule.

use std::path::{Component, Path};

use crate::limits::Limits;
use crate::names::name_text;
use crate::refusal::Refusal;

/// Accepts `target` for a link at the clean path `link`: relative, not empty, and every `..` stays below the root of the archive when the
/// target is followed from the folder of the link.
pub(crate) fn check_target(link: &Path, target: &str, limits: Limits) -> Result<(), Refusal> {
    let text = name_text(target.as_bytes().to_vec())?;
    if text.is_empty() || text.len() > limits.max_name_len || text.contains('\\') {
        return Err(Refusal::LeavesDirectory);
    }
    let mut depth = link.components().count().saturating_sub(1);
    for part in Path::new(&text).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                depth = depth.checked_sub(1).ok_or(Refusal::LeavesDirectory)?;
            }
            _ => return Err(Refusal::LeavesDirectory),
        }
    }
    Ok(())
}
