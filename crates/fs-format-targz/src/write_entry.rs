//! One entry to write.
//!
//! Pattern: Value Object - the name, the bytes and the execute bit of one entry; nothing else of a tar header is chosen by the caller.

/// One entry of the archive that [`crate::write`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteEntry {
    /// The path inside the archive; a name that ends in `/` is a directory.
    pub name: String,
    /// The content of the file; empty for a directory.
    pub bytes: Vec<u8>,
    /// The file carries the execute bit (a directory always does).
    pub executable: bool,
}
