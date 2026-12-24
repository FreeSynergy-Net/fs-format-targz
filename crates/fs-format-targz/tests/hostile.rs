//! Pattern: none (test). What a hostile archive may not do: escape, link, hide a record, repeat a path, carry a hostile name.

mod common;

use common::{gz_tar, raw_tar, refused, run};
use fs_format_targz::{Limits, read};
use std::path::PathBuf;

#[test]
fn archive_cannot_escape_its_directory() {
    let bytes = gz_tar(|b| {
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        // write the name bytes directly, the builder API refuses `..`
        h.as_old_mut().name[..11].copy_from_slice(b"../escaped\0");
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
    });
    assert!(refused(run(&bytes, "tasks", Limits::default())).contains("leaves its directory"));
}

#[test]
fn a_name_longer_than_the_bound_is_refused() {
    let long = "a/".repeat(100) + "x";
    let bytes = raw_tar(&[(long.as_str(), tar::EntryType::Regular, "", b"x")]);
    let small = Limits {
        max_name_len: 50,
        ..Limits::default()
    };
    // a name that needs a long-name record is refused by the size of that record, before it is read
    assert!(refused(run(&bytes, "tasks", small)).contains("larger than allowed"));
    // a name that fits the header but is longer than the bound is refused by the path rule
    let mid = "d/".repeat(30) + "x";
    let bytes = raw_tar(&[(mid.as_str(), tar::EntryType::Regular, "", b"x")]);
    assert!(refused(run(&bytes, "tasks", small)).contains("leaves its directory"));
    assert!(run(&bytes, "tasks", Limits::default()).is_ok());
}

#[test]
fn symlink_and_hard_link_entries_are_refused_and_nothing_after_them_is_given() {
    for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
        let bytes = raw_tar(&[
            ("lnk", kind, "/etc", b""),
            ("lnk/pwned", tar::EntryType::Regular, "", b"x"),
        ]);
        let mut seen = Vec::new();
        let result = read(
            &bytes,
            "tasks",
            Limits::default(),
            &|| false,
            &mut |p, _, _| {
                seen.push(p.to_owned());
                Ok(())
            },
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("link or special entry")
        );
        assert!(seen.is_empty(), "{seen:?}");
    }
}

#[test]
fn special_entries_are_refused() {
    for kind in [
        tar::EntryType::Char,
        tar::EntryType::Block,
        tar::EntryType::Fifo,
    ] {
        let bytes = raw_tar(&[("dev", kind, "", b"")]);
        assert!(refused(run(&bytes, "tasks", Limits::default())).contains("link or special entry"));
    }
}

/// A record header of type `kind` (`L` long name, `x` PAX) that CLAIMS `size` bytes, with nothing behind it: the claim is what is tested.
fn claiming(kind: tar::EntryType, size: u64) -> Vec<u8> {
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(kind);
    h.set_size(size);
    h.set_cksum();
    b.append_data(&mut h, "././@LongLink", std::io::empty())
        .unwrap();
    b.into_inner().unwrap().finish().unwrap();
    raw
}

#[test]
fn a_gigabyte_long_name_or_pax_record_is_refused_before_it_is_read() {
    for kind in [
        tar::EntryType::GNULongName,
        tar::EntryType::GNULongLink,
        tar::EntryType::XHeader,
        tar::EntryType::XGlobalHeader,
    ] {
        let bytes = claiming(kind, 1 << 30);
        assert!(
            refused(run(&bytes, "tasks", Limits::default())).contains("larger than allowed"),
            "{kind:?}"
        );
    }
}

#[test]
fn a_path_given_twice_or_below_a_file_or_a_file_over_a_folder_is_refused() {
    let twice = raw_tar(&[
        ("a/x", tar::EntryType::Regular, "", b"1"),
        ("a/x", tar::EntryType::Regular, "", b"2"),
    ]);
    assert!(refused(run(&twice, "tasks", Limits::default())).contains("twice"));
    let below = raw_tar(&[
        ("a/x", tar::EntryType::Regular, "", b"1"),
        ("a/x/y", tar::EntryType::Regular, "", b"2"),
    ]);
    assert!(refused(run(&below, "tasks", Limits::default())).contains("twice"));
    let over = raw_tar(&[
        ("a/", tar::EntryType::Directory, "", b""),
        ("a", tar::EntryType::Regular, "", b"2"),
    ]);
    assert!(refused(run(&over, "tasks", Limits::default())).contains("twice"));
    // the same folder twice is harmless
    let folders = raw_tar(&[
        ("a/", tar::EntryType::Directory, "", b""),
        ("a/", tar::EntryType::Directory, "", b""),
    ]);
    assert!(run(&folders, "tasks", Limits::default()).is_ok());
}

#[test]
fn a_long_name_record_within_its_bound_is_applied() {
    let long = "d/".repeat(70) + "x";
    let bytes = raw_tar(&[(long.as_str(), tar::EntryType::Regular, "", b"x")]);
    let seen = run(&bytes, "tasks", Limits::default()).unwrap();
    assert_eq!(seen[0].0, PathBuf::from(long));
}

#[test]
fn a_name_with_a_control_or_invisible_format_character_is_refused() {
    for name in [
        "a\nb",
        "a\x1bb",
        "a\u{202E}b",
        "a\u{2066}b",
        "a\u{200B}b",
        "a\u{FEFF}b",
        "a\u{00AD}b",
        "a\u{2028}b",
        "a\u{E0041}b",
        "a\u{180E}b",
    ] {
        let bytes = raw_tar(&[(name, tar::EntryType::Regular, "", b"x")]);
        assert!(
            refused(run(&bytes, "tasks", Limits::default())).contains("leaves its directory"),
            "{name:?}"
        );
    }
    // a plain non-ASCII letter in a name is fine
    let bytes = raw_tar(&[("für/x", tar::EntryType::Regular, "", b"x")]);
    assert!(run(&bytes, "tasks", Limits::default()).is_ok());
}
