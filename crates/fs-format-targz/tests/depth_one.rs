//! Pattern: none (test). `read_named_at_depth_one` finds one file name in the folders below the wrapper, refused wherever `read` refuses.

mod common;

use common::{raw_tar, refused, run};
use fs_format_targz::{Limits, NamedEntry, Refusal, read_named_at_depth_one};

const BIG: u64 = 1 << 20;
const F: &str = "program.toml";
const REG: tar::EntryType = tar::EntryType::Regular;
const DIR: tar::EntryType = tar::EntryType::Directory;

fn at(bytes: &[u8], file: &str, bound: u64, most: usize) -> Result<Vec<NamedEntry>, Refusal> {
    read_named_at_depth_one(
        bytes,
        "tasks",
        Limits::default(),
        &|| false,
        file,
        bound,
        most,
    )
}

fn find(bytes: &[u8]) -> Result<Vec<NamedEntry>, Refusal> {
    at(bytes, F, BIG, 100)
}

fn good() -> Vec<u8> {
    raw_tar(&[
        ("tasks-1.0/", DIR, "", b""),
        ("tasks-1.0/program.toml", REG, "", b"top"),
        ("tasks-1.0/b/", DIR, "", b""),
        ("tasks-1.0/b/program.toml", REG, "", b"second\r\n\t"),
        ("tasks-1.0/a/program.toml", REG, "", b"first"),
        ("tasks-1.0/a/deep/program.toml", REG, "", b"deep"),
        ("tasks-1.0/a/other.toml", REG, "", b"o"),
    ])
}

fn one(name: &str, data: &[u8]) -> Vec<u8> {
    raw_tar(&[(name, REG, "", data)])
}

fn named(folder: &str, bytes: &[u8]) -> NamedEntry {
    NamedEntry {
        folder: folder.into(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn two_programs_come_back_in_archive_order_and_other_depths_are_ignored() {
    let got = find(&good()).unwrap();
    assert_eq!(got, vec![named("b", b"second\r\n\t"), named("a", b"first")]);
}

#[test]
fn none_found_is_an_empty_list() {
    assert_eq!(at(&good(), "nothing.toml", BIG, 5).unwrap(), vec![]);
    assert_eq!(at(&one("tasks-1.0/a/x", b"1"), F, BIG, 0).unwrap(), vec![]);
}

#[test]
fn only_depth_one_and_three_exist_so_nothing_matches() {
    let bytes = raw_tar(&[
        ("tasks-1.0/program.toml", REG, "", b"1"),
        ("tasks-1.0/a/b/program.toml", REG, "", b"2"),
    ]);
    assert_eq!(find(&bytes).unwrap(), vec![]);
}

#[test]
fn more_than_max_entries_is_refused_and_exactly_max_is_accepted() {
    assert_eq!(at(&good(), F, BIG, 2).unwrap().len(), 2);
    assert!(matches!(at(&good(), F, BIG, 1), Err(Refusal::TooLarge)));
    assert!(matches!(at(&good(), F, BIG, 0), Err(Refusal::TooLarge)));
}

#[test]
fn an_entry_over_the_bound_is_refused_without_bytes() {
    let bytes = one("tasks-1.0/a/program.toml", b"name = 1");
    assert!(matches!(at(&bytes, F, 7, 5), Err(Refusal::TooLarge)));
    assert_eq!(at(&bytes, F, 8, 5).unwrap(), vec![named("a", b"name = 1")]);
    let limits = Limits {
        max_unpacked: 7,
        ..Limits::default()
    };
    let r = read_named_at_depth_one(&bytes, "tasks", limits, &|| false, F, u64::MAX, 5);
    assert!(r.is_err());
}

#[test]
fn content_that_is_not_text_is_refused() {
    for bad in [
        &b"\xff\xfe"[..],
        b"a\0b",
        b"a\x1bb",
        b"a\x7fb",
        b"a\x08b",
        "a\u{85}b".as_bytes(),
    ] {
        let r = find(&one("tasks-1.0/a/program.toml", bad));
        assert!(matches!(r, Err(Refusal::NotText)), "{bad:?}");
    }
    let ok = one("tasks-1.0/a/program.toml", "l1\nl2\r\n\tä".as_bytes());
    assert_eq!(find(&ok).unwrap().len(), 1);
}

#[test]
fn a_link_named_like_the_file_is_refused_as_read_refuses_it() {
    let bytes = raw_tar(&[
        ("tasks-1.0/a/x", REG, "", b"1"),
        (
            "tasks-1.0/a/program.toml",
            tar::EntryType::Symlink,
            "x",
            b"",
        ),
    ]);
    let from_read = refused(run(&bytes, "tasks", Limits::default()));
    assert_eq!(from_read, find(&bytes).expect_err("refused").to_string());
    assert!(matches!(find(&bytes), Err(Refusal::LinkOrSpecial)));
}

#[test]
fn a_folder_named_like_the_file_is_refused() {
    let bytes = raw_tar(&[("tasks-1.0/a/program.toml/", DIR, "", b"")]);
    assert!(matches!(find(&bytes), Err(Refusal::Broken(_))));
}

#[test]
fn a_bad_file_name_is_refused() {
    for bad in [
        "",
        ".",
        "..",
        "a/b",
        "/a",
        "a/",
        "a\\b",
        "a\u{202e}b",
        "a\0b",
        "a\nb",
        "a\u{200b}b",
    ] {
        let r = at(&good(), bad, BIG, 5);
        assert!(matches!(r, Err(Refusal::LeavesDirectory)), "{bad:?}");
    }
}

#[test]
fn stop_cancels() {
    let r = read_named_at_depth_one(&good(), "tasks", Limits::default(), &|| true, F, BIG, 5);
    assert!(matches!(r, Err(Refusal::Cancelled)));
}

#[test]
fn the_bytes_equal_the_body_read_hands_the_visitor() {
    let seen = run(&good(), "tasks", Limits::default()).unwrap();
    for entry in find(&good()).unwrap() {
        let wanted = format!("{}/{F}", entry.folder);
        let body = seen.iter().find(|s| {
            let joined: Vec<_> =
                s.0.components()
                    .map(|c| c.as_os_str().to_str().unwrap())
                    .collect();
            joined.join("/") == wanted
        });
        assert_eq!(Some(&entry.bytes), body.map(|s| &s.2));
    }
}
