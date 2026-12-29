//! One entry to write.
//!
//! Pattern: Value Object - the name, the kind and the permission bits of one entry; nothing else of a tar header is chosen by the caller.

use crate::write_kind::WriteKind;

/// One entry of the archive that [`crate::write`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteEntry {
    /// The path inside the archive. A name ends in `/` exactly when the kind is [`WriteKind::Directory`]; it never starts with `./`
    /// (the writer adds that itself when [`crate::WriteOptions::dot_prefix`] is set).
    pub name: String,
    /// What the entry is: a file with its bytes, a directory or a symbolic link with its target.
    pub kind: WriteKind,
    /// The permission bits. Only the bits in `0o777` are allowed: setuid, setgid, sticky and file-type bits are refused.
    pub mode: u32,
}

impl WriteEntry {
    /// A regular file with `bytes` and the permission bits `mode` (for example `0o644`, or `0o755` for an executable).
    #[must_use]
    pub fn file(name: impl Into<String>, bytes: impl Into<Vec<u8>>, mode: u32) -> Self {
        Self {
            name: name.into(),
            kind: WriteKind::File(bytes.into()),
            mode,
        }
    }

    /// A directory with the permission bits `mode`; `name` must end in `/`.
    #[must_use]
    pub fn directory(name: impl Into<String>, mode: u32) -> Self {
        Self {
            name: name.into(),
            kind: WriteKind::Directory,
            mode,
        }
    }

    /// A symbolic link at `name` that points to `target` (a relative path inside the archive root); its mode is `0o777`.
    #[must_use]
    pub fn symlink(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: WriteKind::Symlink(target.into()),
            mode: 0o777,
        }
    }
}
