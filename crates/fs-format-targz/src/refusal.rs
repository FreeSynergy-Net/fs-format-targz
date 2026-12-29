//! Pattern: Value Object - why an archive was refused, and the guard that stops an inflate past its bound.

use std::fmt;

use crate::limits::CANCELLED;

/// Why an archive was refused. The text of each is the word the install gives the person.
#[derive(Debug)]
#[non_exhaustive]
pub enum Refusal {
    /// An entry leaves its directory (`..`, an absolute path), or a name is too long.
    LeavesDirectory,
    /// An entry is a link or a special entry (device, fifo).
    LinkOrSpecial,
    /// A bound of [`Limits`] was reached.
    TooLarge,
    /// The offer was taken back between two entries.
    Cancelled,
    /// A path is given twice, or lies below a file, or a file takes the place of a folder.
    Duplicate,
    /// Compressed bytes are left after the end of the first gzip member (a second member, or plain bytes): tools that read concatenated
    /// members would unpack entries this reader never shows.
    TrailingData,
    /// The content of a file that had to be text is not: not valid UTF-8, or a NUL or a control character other than a line feed, a tab
    /// or a carriage return.
    NotText,
    /// The bytes are not a gzip tar, or the visitor failed.
    Broken(String),
}

impl Refusal {
    /// The stable kebab word of the refusal (the text of [`Refusal::Broken`] is a detail and is not part of the word).
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self {
            Self::LeavesDirectory => "targz-leaves-directory",
            Self::LinkOrSpecial => "targz-link-or-special",
            Self::TooLarge => "targz-too-large",
            Self::Cancelled => "targz-cancelled",
            Self::Duplicate => "targz-duplicate",
            Self::TrailingData => "targz-trailing-data",
            Self::NotText => "targz-not-text",
            Self::Broken(_) => "targz-broken",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LeavesDirectory => f.write_str("archive entry leaves its directory"),
            Self::LinkOrSpecial => f.write_str("archive has a link or special entry"),
            Self::TooLarge => f.write_str("archive is larger than allowed"),
            Self::Duplicate => f.write_str("archive names a path twice or below a file"),
            Self::TrailingData => {
                f.write_str("compressed bytes are left after the end of the gzip member")
            }
            Self::NotText => f.write_str("file content is not plain text"),
            Self::Cancelled => f.write_str(CANCELLED),
            Self::Broken(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Self {
        if error
            .get_ref()
            .is_some_and(<dyn std::error::Error + Send + Sync>::is::<InflatedTooMuch>)
        {
            Self::TooLarge
        } else {
            Self::Broken(error.to_string())
        }
    }
}

/// The marker error of [`Bounded`]: the stream inflated past [`Limits::max_inflated`].
#[derive(Debug)]
pub(crate) struct InflatedTooMuch;

impl fmt::Display for InflatedTooMuch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("archive is larger than allowed")
    }
}

impl std::error::Error for InflatedTooMuch {}
