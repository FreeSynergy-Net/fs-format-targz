# fs-format-targz checklist

What is left to complete this repo (English; public, no internal notes).

- [ ] first landing: the branch is reviewed and landed
- [ ] 24.12. K2: Windows-invalid names (`:` `\` reserved names, trailing dot or space, case clash) are for the Windows install kind, not this reader
- [ ] 24.12. The `Format` trait layer (`read` gives a Reading of the entries as a proposal; the family `package` in the format graph, claims Read and Detect)
- [ ] 24.12. A tar.gz WRITER beside the reader (wave plan F2): reproducible bytes from a `PackageSpec`-like description, same rules as `fs-format-deb`'s `tar_parts.rs` (sorted entries, fixed time stamp, root owner); decide whether `fs-format-deb` then uses it instead of its own copy (define once)
- [ ] 24.12. WASM: `cargo check --target wasm32-unknown-unknown` is OK locally (24.12.2026, this head). Left: the gate row, which is the entry of this crate in `data/wasm-crates.toml` of the tool (owner C7), so CI keeps proving it
- [ ] 24.12. The security entry by NAME in the security list: `fs-format-targz` is a security-class format repo
