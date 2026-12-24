# Changelog

Version = tag.

## 0.0.1

- Working version, only lightly tested, may change. Written with AI help (Claude Sonnet 5.5).
- First slice (AI-written, Claude Sonnet 5.5; Added): `read(bytes, name, limits, stop, visit)`, `Limits` (data), `Kind`, `Refusal`, moved from `fs-os-targz` (`unpack.rs`). In memory instead of onto disk: the visitor gets each folder and file, so the install decides what to write. Tests: files and folders in order, the wrapper folder taken off, `./` archives, `..` escape, name length, symlink and hard link and device/fifo entries refused, a PAX-hidden size counted, entry count, unpacked bytes, only the execute bit is carried, cancel between entries, garbage bytes.
- (24.12.) The walk no longer lets the `tar` crate resolve long-name and PAX records (it reads such a record whole into memory before any bound applies): `entries().raw(true)`, the record is refused by its HEADER size before one byte is read (`max_name_len` for a GNU long name or link, a fixed 64 KiB for PAX), then applied to the entry after it (path, size). A PAX size that differs from the header's is refused. The whole inflated stream is bounded (`Limits::max_inflated`). A path given twice, below a file, or a file over a folder is refused (`Refusal::Duplicate`). Rows: a 1 GiB long-name, long-link, PAX and global-PAX record is refused, a stream past the bound stops, duplicates, a seeded mutation row (3000 runs).
- (24.12.) Names that differ only in case are the same place (a duplicate, as on Windows and macOS); the wrapper folder must be named exactly after the package (`tasks`, or `tasks-` and a version that starts with a digit), no longer anything that only starts with the name.
- (24.12.) A name with a control character (a line break, an escape, NUL) or an invisible format character (bidirectional marks and overrides, zero-width marks, line and paragraph separators, the byte order mark) is refused; the case folding is simple (`to_lowercase`), not full Unicode case folding, and says so.
- (24.12.) Split into modules and test files (a file of at most 300 lines, `lib.rs` only modules and re-exports: the rule `rust-rules` of the gates); moves only, no change of behaviour, the same rows.
