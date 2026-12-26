//! Pattern: none (test). `read_named_at_depth_one` is refused wherever `read` refuses the archive, and for a wrong wrapper.

mod common;

use std::io::Write;

use common::{gz_tar, raw_tar, refused, run};
use fs_format_targz::{Limits, Refusal, read_named_at_depth_one};

const BIG: u64 = 1 << 20;
const REG: tar::EntryType = tar::EntryType::Regular;

fn find(bytes: &[u8]) -> Result<Vec<fs_format_targz::NamedEntry>, Refusal> {
    read_named_at_depth_one(
        bytes,
        "tasks",
        Limits::default(),
        &|| false,
        "program.toml",
        BIG,
        100,
    )
}

fn good() -> Vec<u8> {
    raw_tar(&[
        ("tasks-1.0/a/program.toml", REG, "", b"1"),
        ("tasks-1.0/b/program.toml", REG, "", b"2"),
    ])
}

fn one(name: &str, data: &[u8]) -> Vec<u8> {
    raw_tar(&[(name, REG, "", data)])
}

fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(raw).unwrap();
    e.finish().unwrap()
}

fn inflate(packed: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(packed), &mut raw).unwrap();
    raw
}

#[test]
fn every_hostile_archive_is_refused_as_read_refuses_it() {
    let same = |bytes: &[u8]| {
        let from_read = refused(run(bytes, "tasks", Limits::default()));
        assert_eq!(from_read, find(bytes).expect_err("refused").to_string());
    };
    let raw = inflate(&good());
    same(&[gzip(&raw), gzip(&raw)].concat());
    same(&gzip(&raw[..raw.len() - 1024]));
    same(&raw_tar(&[
        ("tasks-1.0/a/program.toml", REG, "", b"1"),
        ("tasks-1.0/a/program.toml", REG, "", b"2"),
    ]));
    same(&raw_tar(&[
        ("tasks-1.0/a/program.toml", REG, "", b"1"),
        ("tasks-1.0/a\u{202e}/x", REG, "", b"2"),
    ]));
    same(&raw_tar(&[
        ("tasks-1.0/a/program.toml", REG, "", b"1"),
        ("tasks-1.0/l", tar::EntryType::Symlink, "a", b""),
    ]));
    same(&gz_tar(|b| {
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        h.as_old_mut().name[..6].copy_from_slice(b"../esc");
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
    }));
}

#[test]
fn a_second_top_level_entry_or_no_wrapper_is_refused() {
    let second = raw_tar(&[
        ("tasks-1.0/a/program.toml", REG, "", b"1"),
        ("other/a/program.toml", REG, "", b"2"),
    ]);
    assert!(matches!(find(&second), Err(Refusal::Broken(_))));
    let bare = one("a/program.toml", b"1");
    assert!(matches!(find(&bare), Err(Refusal::Broken(_))));
    let wrong = one("evil-1.0/a/program.toml", b"1");
    assert!(matches!(find(&wrong), Err(Refusal::Broken(_))));
}
