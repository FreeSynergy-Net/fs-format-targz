//! Why a tar.gz cannot be written.
//!
//! Pattern: Value Object - a closed list of faults with a stable kebab word each; the reader's own refusals are carried, not renamed.

use std::fmt;

use crate::refusal::Refusal;

/// The stage of the container writer that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Stage {
    /// Making the header of an entry.
    Start,
    /// Writing an entry (its name and bytes).
    Bytes,
    /// Closing the tar and the gzip stream.
    Finish,
}

/// Why [`crate::write`] refuses.
#[derive(Debug)]
#[non_exhaustive]
pub enum WriteProblem {
    /// The reader's own refusal, before or after the container was made (the same words the reader gives).
    Refused(Refusal),
    /// The name and the kind disagree: a name ending in `/` that is not a directory, or a directory whose name does not end in `/`.
    KindMismatch,
    /// A mode with a bit outside `0o777` (setuid, setgid, sticky, file-type bits).
    ModeNotAllowed,
    /// The foreign tar or gzip writer failed at this stage.
    Container(Stage),
}

impl WriteProblem {
    /// The stable word of the fault.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Refused(refusal) => refusal.word(),
            Self::KindMismatch => "targz-kind-mismatch",
            Self::ModeNotAllowed => "targz-mode-not-allowed",
            Self::Container(Stage::Start) => "targz-container-start",
            Self::Container(Stage::Bytes) => "targz-container-bytes",
            Self::Container(Stage::Finish) => "targz-container-finish",
        }
    }
}

impl fmt::Display for WriteProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

impl std::error::Error for WriteProblem {}
