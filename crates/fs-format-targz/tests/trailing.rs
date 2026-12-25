//! Pattern: none (test). Compressed bytes left after the first gzip member are refused (tools that read concatenated members unpack
//! them); so is data after the end marker of the tar, and a tar without an end marker.

mod common;

use std::io::Write;

use common::{gz_tar, raw_tar, refused, run};
use fs_format_targz::Limits;

fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(raw).unwrap();
    encoder.finish().unwrap()
}

/// The inflated bytes of a tar of one file (with its end marker).
fn tar_of(name: &str) -> Vec<u8> {
    let packed = gz_tar(|b| {
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, name, &b"x"[..]).unwrap();
    });
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&packed[..]), &mut raw).unwrap();
    raw
}

fn check(bytes: &[u8]) -> String {
    refused(run(bytes, "tasks", Limits::default()))
}

const TRAILING: &str = "compressed bytes are left after the end of the gzip member";

#[test]
fn a_normal_archive_still_reads() {
    let seen = run(
        &raw_tar(&[("a", tar::EntryType::Regular, "", b"1")]),
        "tasks",
        Limits::default(),
    )
    .unwrap();
    assert_eq!(seen.len(), 1);
}

#[test]
fn a_second_gzip_member_after_the_first_is_refused() {
    let both = [gzip(&tar_of("a")), gzip(&tar_of("hidden"))].concat();
    assert_eq!(check(&both), TRAILING);
}

#[test]
fn one_garbage_byte_after_the_stream_is_refused() {
    for garbage in [0u8, 0x41] {
        let mut bytes = gzip(&tar_of("a"));
        bytes.push(garbage);
        assert_eq!(check(&bytes), TRAILING, "{garbage}");
    }
}

#[test]
fn a_non_zero_byte_after_the_end_marker_is_refused() {
    let mut raw = tar_of("a");
    raw.extend([0u8; 600]);
    assert!(run(&gzip(&raw), "tasks", Limits::default()).is_ok());
    raw.push(1);
    assert_eq!(check(&gzip(&raw)), "data after the end of the tar");
}

#[test]
fn a_tar_that_ends_at_a_block_edge_without_an_end_marker_is_refused() {
    let raw = tar_of("a");
    let cut = &raw[..raw.len() - 1024];
    assert_eq!(check(&gzip(cut)), "the tar has no end marker");
}
