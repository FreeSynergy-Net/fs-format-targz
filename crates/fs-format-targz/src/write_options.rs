//! The choices of one write that are the same for every entry.
//!
//! Pattern: Value Object - the time stamp and the name prefix of the whole archive; nothing else of a tar header is chosen by the caller.

/// What [`crate::write`] does the same for every entry of the archive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteOptions {
    /// The modification time (seconds since 1970) written into every entry header and into the gzip header; the same value for every
    /// entry, so the same entries and options give the same bytes. The default is 0.
    pub mtime: u32,
    /// The writer puts `./` in front of every entry name (a directory `usr/` becomes `./usr/`). The names of the caller never carry the
    /// prefix themselves: a name that starts with `./` is refused. The default is `false`.
    pub dot_prefix: bool,
}
