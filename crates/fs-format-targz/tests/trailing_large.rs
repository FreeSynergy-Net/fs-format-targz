//! Pattern: none (test). A second gzip member whose compressed size is over 64 KiB (more than any read-ahead buffer) after the first
//! is refused with `Refusal::TrailingData`: the decoder does not read ahead into it, so the count of unused bytes sees all of it.

mod common;

use std::io::Write;

use common::{raw_tar, refused, run};
use fs_format_targz::Limits;

const BIG: usize = 96 * 1024;

/// Bytes that do not compress (a seeded xorshift generator), so the packed second member is over 64 KiB.
fn noise() -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..BIG)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[3]
        })
        .collect()
}

#[test]
fn a_large_second_gzip_member_is_refused() {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&noise()).unwrap();
    let tail = encoder.finish().unwrap();
    assert!(tail.len() > 64 * 1024, "the tail is {}", tail.len());
    let mut bytes = raw_tar(&[("a", tar::EntryType::Regular, "", b"1")]);
    bytes.extend(&tail);
    assert!(
        run(
            &bytes[..bytes.len() - tail.len()],
            "tasks",
            Limits::default()
        )
        .is_ok()
    );
    assert_eq!(
        refused(run(&bytes, "tasks", Limits::default())),
        "compressed bytes are left after the end of the gzip member"
    );
}
