//! Pattern: none (test). `read_entry` gives the bytes of one named file, and is refused wherever `read` refuses the archive.

mod common;

use std::io::Write;

use common::{gz_tar, raw_tar, refused, run};
use fs_format_targz::{Limits, Refusal, read_entry};

const BIG: u64 = 1 << 20;

fn entry(bytes: &[u8], wanted: &str) -> Result<Option<Vec<u8>>, Refusal> {
    read_entry(bytes, "tasks", Limits::default(), &|| false, wanted, BIG)
}

fn good() -> Vec<u8> {
    raw_tar(&[
        ("tasks-1.0/", tar::EntryType::Directory, "", b""),
        (
            "tasks-1.0/program.toml",
            tar::EntryType::Regular,
            "",
            b"name = 1",
        ),
        ("tasks-1.0/bin/", tar::EntryType::Directory, "", b""),
        ("tasks-1.0/bin/x", tar::EntryType::Regular, "", b"x"),
    ])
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

/// The same hostile archive must give the same refusal text from `read` and from `read_entry`.
fn same_refusal(bytes: &[u8], wanted: &str) {
    let from_read = refused(run(bytes, "tasks", Limits::default()));
    let from_entry = entry(bytes, wanted).expect_err("read_entry refuses");
    assert_eq!(from_read, from_entry.to_string());
}

#[test]
fn the_wanted_file_is_found_below_the_wrapper_folder() {
    assert_eq!(
        entry(&good(), "program.toml").unwrap(),
        Some(b"name = 1".to_vec())
    );
    assert_eq!(entry(&good(), "bin/x").unwrap(), Some(b"x".to_vec()));
}

#[test]
fn a_missing_entry_is_none() {
    assert_eq!(entry(&good(), "nothing.toml").unwrap(), None);
}

#[test]
fn a_folder_is_refused() {
    assert!(entry(&good(), "bin").is_err());
}

#[test]
fn a_link_in_the_archive_is_refused() {
    let bytes = raw_tar(&[
        ("a", tar::EntryType::Regular, "", b"1"),
        ("l", tar::EntryType::Symlink, "a", b""),
    ]);
    assert!(matches!(entry(&bytes, "a"), Err(Refusal::LinkOrSpecial)));
    assert!(matches!(entry(&bytes, "l"), Err(Refusal::LinkOrSpecial)));
}

#[test]
fn an_entry_over_the_bound_is_refused_without_bytes() {
    let r = read_entry(
        &good(),
        "tasks",
        Limits::default(),
        &|| false,
        "program.toml",
        7,
    );
    assert!(matches!(r, Err(Refusal::TooLarge)));
    let r = read_entry(
        &good(),
        "tasks",
        Limits::default(),
        &|| false,
        "program.toml",
        8,
    );
    assert_eq!(r.unwrap(), Some(b"name = 1".to_vec()));
}

#[test]
fn the_bound_never_passes_the_unpacked_limit() {
    let limits = Limits {
        max_unpacked: 7,
        ..Limits::default()
    };
    assert!(
        read_entry(
            &good(),
            "tasks",
            limits,
            &|| false,
            "program.toml",
            u64::MAX
        )
        .is_err()
    );
}

#[test]
fn hostile_archives_are_refused_as_read_refuses_them() {
    let both = [gzip(&inflate(&good())), gzip(&inflate(&good()))].concat();
    same_refusal(&both, "program.toml");
    let twice = raw_tar(&[
        ("p", tar::EntryType::Regular, "", b"1"),
        ("p", tar::EntryType::Regular, "", b"2"),
    ]);
    same_refusal(&twice, "p");
    let raw = inflate(&good());
    same_refusal(&gzip(&raw[..raw.len() - 1024]), "program.toml");
    let marked = raw_tar(&[
        ("p", tar::EntryType::Regular, "", b"1"),
        ("a\u{202e}b", tar::EntryType::Regular, "", b"2"),
    ]);
    same_refusal(&marked, "p");
    let up = gz_tar(|b| {
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        h.as_old_mut().name[..6].copy_from_slice(b"../esc");
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
    });
    same_refusal(&up, "esc");
}

#[test]
fn a_wanted_path_with_a_bad_part_is_refused() {
    for bad in [
        "",
        "..",
        "../x",
        "a/../x",
        "/abs",
        "a//b",
        "a/",
        "./a",
        "a/.",
        "a\\b",
        "a\u{202e}b",
        "a\0b",
        "a\u{200b}b",
    ] {
        assert!(
            matches!(entry(&good(), bad), Err(Refusal::LeavesDirectory)),
            "{bad:?}"
        );
    }
}

#[test]
fn stop_cancels() {
    let r = read_entry(
        &good(),
        "tasks",
        Limits::default(),
        &|| true,
        "program.toml",
        BIG,
    );
    assert!(matches!(r, Err(Refusal::Cancelled)));
}

#[test]
fn the_bytes_equal_the_body_read_hands_the_visitor() {
    let seen = run(&good(), "tasks", Limits::default()).unwrap();
    for (path, _, body) in seen
        .iter()
        .filter(|s| matches!(s.1, fs_format_targz::Kind::File { .. }))
    {
        // The wanted path is written with `/` on every system (a `PathBuf` joins with `\` on Windows).
        let wanted = path
            .components()
            .map(|c| c.as_os_str().to_str().unwrap())
            .collect::<Vec<_>>()
            .join("/");
        let got = entry(&good(), &wanted).unwrap();
        assert_eq!(got.as_deref(), Some(&body[..]));
    }
}
