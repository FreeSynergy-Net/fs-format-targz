//! The reading side of the tar.gz format.
//!
//! Pattern: Adapter (the crates `tar` and `flate2` behind one function, [`read`]: the bytes of an archive in, its entries out one by one)
//! with Guard (every bound is data, [`Limits`]; every entry is judged before the caller sees it). The archive is HOSTILE input: it is read
//! in memory, nothing is written to disk, a link or special entry is refused, a path that leaves the archive is refused, a size that a PAX
//! record hides from the header is counted as the reader takes it. Bytes in, calls out: no file, process or clock, so the crate builds for
//! `wasm32-unknown-unknown`. The writing of files, the permission bits of the target and the list of what was installed are the install
//! kind's (`fs-os-linux`), not here.
//!
//! The writing side ([`write`]) makes reproducible bytes that its own reader accepts.
//!
//! Moved out of `fs-os-targz` (`unpack.rs`); written with AI help (Claude Sonnet 5.5).
#![deny(missing_docs)]

mod decode;
mod depth_one;
mod entry;
mod limits;
mod names;
mod read;
mod refusal;
mod walk;
mod write;
mod write_entry;
mod write_header;
mod write_kind;
mod write_options;
mod write_problem;
mod write_target;

pub use depth_one::{NamedEntry, read_named_at_depth_one};
pub use entry::read_entry;
pub use limits::{CANCELLED, Limits};
pub use read::{Kind, Visit, read};
pub use refusal::Refusal;
pub use write::write;
pub use write_entry::WriteEntry;
pub use write_kind::WriteKind;
pub use write_options::WriteOptions;
pub use write_problem::{Stage, WriteProblem};
