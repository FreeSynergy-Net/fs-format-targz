//! Pattern: Value Object - the bounds of one archive and the word of a cancelled read.

/// The detail of the refusal when the bytes were withdrawn (the person cancelled).
pub const CANCELLED: &str = "cancelled by the person";

/// Pattern: Value Object - the bounds of one archive. Data, so the host can say its own; the floor in code is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most unpacked bytes of all entries together.
    pub max_unpacked: u64,
    /// The most entries.
    pub max_entries: usize,
    /// The longest path of one entry, in bytes.
    pub max_name_len: usize,
    /// The most bytes the gzip stream may inflate to (headers, padding and content together): the guard against a stream that inflates
    /// far beyond what its tar headers say. The default is the unpacked bound plus room for the headers of every allowed entry.
    pub max_inflated: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_unpacked: 4 * 1024 * 1024 * 1024,
            max_entries: 100_000,
            max_name_len: 4096,
            // 4 GiB of content + 1536 bytes (header and padding) for each of 100 000 entries + 1 MiB of PAX records
            max_inflated: 4 * 1024 * 1024 * 1024 + 100_000 * 1536 + 1024 * 1024,
        }
    }
}
