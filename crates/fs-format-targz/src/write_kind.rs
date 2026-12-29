//! What one entry to write is.
//!
//! Pattern: Value Object - the three kinds of entry the writer can make; hard links, devices and fifos have no kind here, so they cannot
//! be written.

/// The kind of one [`crate::WriteEntry`], with what belongs to it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteKind {
    /// A regular file with its content.
    File(Vec<u8>),
    /// A directory; its name ends in `/`.
    Directory,
    /// A symbolic link to this target: a relative path that stays inside the archive root (no absolute target, no `..` that leaves it).
    Symlink(String),
}
