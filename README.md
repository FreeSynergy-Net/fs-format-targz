# fs-format-targz

The reading side of the tar.gz format of FreeSynergy: the bytes of an archive in, its entries out one by one (path, kind, content), in memory. The archive is hostile input: the bounds are data (size, entry count, name length), a link or special entry is refused, a path that leaves the archive is refused, and a size hidden in a PAX record is counted as the reader takes it. Nothing is written to disk; no file, process or clock, so it builds for `wasm32-unknown-unknown`.

`read_entry(bytes, name, limits, stop, wanted, max_bytes)` returns the bytes of one regular file (a path relative to the wrapper folder) in memory, for reading a package declaration without unpacking: same walk and refusals as `read`, always to the end of the archive.

`read_named_at_depth_one(bytes, name, limits, stop, file_name, max_entry_bytes, max_entries)` returns, in archive order, every regular file named exactly `file_name` directly in a folder directly below the wrapper (`<name>/<folder>/<file_name>`) as `NamedEntry { folder, bytes }`, for reading the program files of a package without unpacking. Same walk and refusals as `read`, always to the end of the archive; the archive must have exactly one wrapper folder named after the package. More than `max_entries` matches, a match over the bound, or a match that is not text (UTF-8, no NUL or control character except LF, TAB, CR) refuses the whole call. The content is not parsed.

**State: first slice (local).** The unpacker moved out of `fs-os-targz`. The install of a tar.gz package (writing the files below the user's own tree, the list of what was put there, the way back, removing) is a kind of the package system in `fs-os-linux`, not here; it reads the archive through this crate. The writer `write` makes reproducible tar.gz bytes (fixed time stamp, root owner, the order given) and checks them with this crate's own reader before returning them.

Written with the help of an AI assistant (Claude).

Dual licensed `MIT OR Apache-2.0`.
