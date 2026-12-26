# fs-format-targz

The reading side of the tar.gz format of FreeSynergy: the bytes of an archive in, its entries out one by one (path, kind, content), in memory. The archive is hostile input: the bounds are data (size, entry count, name length), a link or special entry is refused, a path that leaves the archive is refused, and a size hidden in a PAX record is counted as the reader takes it. Nothing is written to disk; no file, process or clock, so it builds for `wasm32-unknown-unknown`.

`read_entry(bytes, name, limits, stop, wanted, max_bytes)` returns the bytes of one regular file (a path relative to the wrapper folder) in memory, for reading a package declaration without unpacking: same walk and refusals as `read`, always to the end of the archive.

**State: first slice (local).** The unpacker moved out of `fs-os-targz`. The install of a tar.gz package (writing the files below the user's own tree, the list of what was put there, the way back, removing) is a kind of the package system in `fs-os-linux`, not here; it reads the archive through this crate. A writer for tar.gz is not here yet.

Written with the help of an AI assistant (Claude).

Dual licensed `MIT OR Apache-2.0`.
