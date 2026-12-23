# fs-format-targz checklist

What is left to complete this repo (English; public, no internal notes).

- [ ] first landing: the branch is reviewed and landed
- [ ] 24.12. The `Format` trait layer (`read` gives a Reading of the entries as a proposal; the family `package` in the format graph, claims Read and Detect)
- [ ] 24.12. A decompression RATIO bound as data (the size bound counts the sizes the tar headers say; a gzip stream that inflates far beyond its size is stopped only by that sum): add `max_ratio` to `Limits` and a row
- [ ] 24.12. A fuzz row for `read` (hostile input)
- [ ] 24.12. A tar.gz WRITER beside the reader (wave plan F2): reproducible bytes from a `PackageSpec`-like description, same rules as `fs-format-deb`'s `tar_parts.rs` (sorted entries, fixed time stamp, root owner); decide whether `fs-format-deb` then uses it instead of its own copy (define once)
- [ ] 24.12. A row that the crate builds for `wasm32-unknown-unknown` (C7's gate row)
- [ ] 24.12. The security entry by NAME in the security list (C12): `fs-format-targz` is a security-class format repo
