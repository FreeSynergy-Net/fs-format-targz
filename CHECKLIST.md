# fs-format-targz checklist

What is left to complete this repo (English; public, no internal notes).

- [ ] first landing: the branch is reviewed and landed
- [ ] 24.12. K2: Windows-invalid names (`:` `\` reserved names, trailing dot or space, case clash) are for the Windows install kind, not this reader
- [ ] 24.12. The `Format` trait layer (`read` gives a Reading of the entries as a proposal; the family `package` in the format graph, claims Read and Detect)
- [x] 24.12. The inflated-size bound (`Limits::max_inflated`) and a seeded mutation row are done (24.12.); a real fuzz target with a corpus stays a card for the fuzz runner of the tool
- [x] 24.12. A fuzz row for `read`: 3000 seeded mutations of a valid archive, no panic, no path that leaves (`tests/read.rs`)
- [ ] 24.12. A tar.gz WRITER beside the reader (wave plan F2): reproducible bytes from a `PackageSpec`-like description, same rules as `fs-format-deb`'s `tar_parts.rs` (sorted entries, fixed time stamp, root owner); decide whether `fs-format-deb` then uses it instead of its own copy (define once)
- [ ] 24.12. A row that the crate builds for `wasm32-unknown-unknown` (the CI gate row)
- [ ] 24.12. The security entry by NAME in the security list: `fs-format-targz` is a security-class format repo
- [ ] 24.12. Windows separators and reserved names (`:` `\`, CON, NUL ...) are for the Windows install kind, not this reader
- [ ] 24.12. `names::hostile` keeps a shorter list of invisible characters than the Unicode category `Cf` (soft hyphen, Arabic number marks, tag characters and others are missed): replace it with `fs_lib_package_spec::is_format_character` (the ONE complete list, second commit of that crate) once the lib is released and indexed; no second copy of the list is written here
- [x] 24.12. The case folding is documented as simple folding (`str::to_lowercase`), not full Unicode case folding, in `names::fold` (done)
