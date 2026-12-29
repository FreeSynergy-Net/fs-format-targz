//! The target of a symbolic link to write.
//!
//! Pattern: Guard - the target must stay inside the archive root, judged by the same part rules as an entry name (UTF-8, no control or
//! invisible format character, within the name bound); the reader never gives a link out, so this is the writer's own rule.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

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

/// Does `target`, followed from the folder of the link at the case-folded path `link`, pass THROUGH another link of the archive (a part
/// that is the path of a link, with more parts after it)? Two links that each stay inside the root when judged alone can resolve above
/// it together (`x/l -> ..` and `y -> x/l/..`), so a target may end at a link but never walk through one.
pub(crate) fn passes_through_link(link: &Path, target: &str, links: &HashSet<PathBuf>) -> bool {
    let mut stack: Vec<PathBuf> = link
        .parent()
        .map(|folder| {
            folder
                .components()
                .map(|c| PathBuf::from(c.as_os_str()))
                .collect()
        })
        .unwrap_or_default();
    let lowered = target.to_lowercase();
    let parts: Vec<Component<'_>> = Path::new(&lowered).components().collect();
    for (index, part) in parts.iter().enumerate() {
        match part {
            Component::Normal(name) => {
                stack.push(PathBuf::from(name));
                let here: PathBuf = stack.iter().collect();
                if index + 1 < parts.len() && links.contains(&here) {
                    return true;
                }
            }
            Component::ParentDir => {
                stack.pop();
            }
            _ => {}
        }
    }
    false
}
