# Changelog

Version = tag.

## 0.0.1

- Working version, only lightly tested, may change. Written with AI help (Claude Sonnet 5.5).
- First slice (AI-written, Claude Sonnet 5.5, C15; Added): `read(bytes, name, limits, stop, visit)`, `Limits` (data), `Kind`, `Refusal`, moved from `fs-os-targz` (`unpack.rs`). In memory instead of onto disk: the visitor gets each folder and file, so the install decides what to write. Tests: files and folders in order, the wrapper folder taken off, `./` archives, `..` escape, name length, symlink and hard link and device/fifo entries refused, a PAX-hidden size counted, entry count, unpacked bytes, only the execute bit is carried, cancel between entries, garbage bytes.
