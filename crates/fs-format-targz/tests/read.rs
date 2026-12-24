//! Pattern: none (test). The reader of a tar.gz is the first line against a hostile archive: every refusal has a row, and nothing is
//! written anywhere (the visitor only collects what it was given).

use std::path::PathBuf;

use fs_format_targz::{Kind, Limits, Refusal, read};

type Seen = Vec<(PathBuf, Kind, Vec<u8>)>;

fn gz_tar(
    build: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<&mut Vec<u8>>>),
) -> Vec<u8> {
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    build(&mut b);
    b.into_inner().unwrap().finish().unwrap();
    raw
}

fn raw_tar(entries: &[(&str, tar::EntryType, &str, &[u8])]) -> Vec<u8> {
    gz_tar(|b| {
        for (name, kind, link, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(*kind);
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            if !link.is_empty() {
                h.set_link_name(link).unwrap();
            }
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
    })
}

fn run(bytes: &[u8], name: &str, limits: Limits) -> Result<Seen, Refusal> {
    let mut seen = Vec::new();
    read(bytes, name, limits, &|| false, &mut |path, kind, body| {
        let mut data = Vec::new();
        std::io::Read::read_to_end(body, &mut data).map_err(Refusal::from)?;
        seen.push((path.to_owned(), kind, data));
        Ok(())
    })?;
    Ok(seen)
}

fn refused(result: Result<Seen, Refusal>) -> String {
    result.expect_err("the archive is refused").to_string()
}

#[test]
fn files_and_folders_are_given_in_order_with_their_content() {
    let bytes = raw_tar(&[
        ("bin/", tar::EntryType::Directory, "", b""),
        ("bin/x", tar::EntryType::Regular, "", b"hello"),
    ]);
    let seen = run(&bytes, "tasks", Limits::default()).unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, PathBuf::from("bin"));
    assert_eq!(seen[0].1, Kind::Folder);
    assert_eq!(seen[1].0, PathBuf::from("bin/x"));
    assert_eq!(seen[1].1, Kind::File { runnable: true });
    assert_eq!(seen[1].2, b"hello");
}

#[test]
fn the_wrapper_folder_named_after_the_package_is_taken_off() {
    let bytes = raw_tar(&[
        ("tasks-1.0/", tar::EntryType::Directory, "", b""),
        ("tasks-1.0/bin/x", tar::EntryType::Regular, "", b"x"),
    ]);
    let seen = run(&bytes, "tasks", Limits::default()).unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, PathBuf::from("bin/x"));
    // a folder that is not named after the package is content, not a wrapper
    let other = raw_tar(&[("share/y", tar::EntryType::Regular, "", b"y")]);
    assert_eq!(
        run(&other, "tasks", Limits::default()).unwrap()[0].0,
        PathBuf::from("share/y")
    );
}

#[test]
fn archive_made_with_tar_dot_is_accepted() {
    let bytes = raw_tar(&[
        ("./", tar::EntryType::Directory, "", b""),
        ("./bin/x", tar::EntryType::Regular, "", b"x"),
    ]);
    let seen = run(&bytes, "tasks", Limits::default()).unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, PathBuf::from("bin/x"));
}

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

/// An archive whose entry says `size` in a PAX record, with a header field of 0 and no data behind.
fn pax_sized(size: u64) -> Vec<u8> {
    gz_tar(|b| {
        let text = size.to_string();
        b.append_pax_extensions([("size", text.as_bytes())])
            .unwrap();
        let mut h = tar::Header::new_ustar();
        h.set_size(0);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, "big", std::io::empty()).unwrap();
    })
}

#[test]
fn a_pax_record_cannot_hide_the_size_from_the_limit() {
    // 5 GiB claimed only in the PAX record: refused by the limit before anything is read for it
    assert!(
        refused(run(&pax_sized(5 << 30), "tasks", Limits::default()))
            .contains("larger than allowed")
    );
}

#[test]
fn more_entries_than_allowed_are_refused() {
    let many = vec![("d", tar::EntryType::Directory, "", &b""[..]); 11];
    let limits = Limits {
        max_entries: 10,
        ..Limits::default()
    };
    assert!(refused(run(&raw_tar(&many), "tasks", limits)).contains("larger than allowed"));
}

#[test]
fn the_unpacked_bytes_are_counted_from_the_real_sizes() {
    let bytes = raw_tar(&[
        ("a", tar::EntryType::Regular, "", &[0u8; 600][..]),
        ("b", tar::EntryType::Regular, "", &[0u8; 600][..]),
    ]);
    let limits = Limits {
        max_unpacked: 1000,
        ..Limits::default()
    };
    assert!(refused(run(&bytes, "tasks", limits)).contains("larger than allowed"));
}

#[test]
fn only_the_execute_bit_is_carried_never_setuid_or_the_other_bits() {
    let bytes = gz_tar(|b| {
        for (name, mode) in [("run", 0o4755), ("plain", 0o600)] {
            let mut h = tar::Header::new_gnu();
            h.set_size(1);
            h.set_mode(mode);
            h.set_cksum();
            b.append_data(&mut h, name, &b"x"[..]).unwrap();
        }
    });
    let seen = run(&bytes, "tasks", Limits::default()).unwrap();
    // the reader gives out only `runnable`: there is no field that could carry a setuid bit
    assert_eq!(seen[0].1, Kind::File { runnable: true });
    assert_eq!(seen[1].1, Kind::File { runnable: false });
}

#[test]
fn an_offer_taken_back_stops_the_read_between_entries() {
    let bytes = raw_tar(&[
        ("a", tar::EntryType::Regular, "", b"x"),
        ("b", tar::EntryType::Regular, "", b"y"),
    ]);
    let calls = std::cell::Cell::new(0);
    let mut seen = 0;
    let result = read(
        &bytes,
        "tasks",
        Limits::default(),
        &|| {
            calls.set(calls.get() + 1);
            calls.get() > 2
        },
        &mut |_, _, _| {
            seen += 1;
            Ok(())
        },
    );
    assert!(matches!(result, Err(Refusal::Cancelled)));
    assert!(seen < 2);
}

#[test]
fn bytes_that_are_not_a_gzip_tar_are_broken_not_a_panic() {
    for bytes in [&b""[..], b"not gzip at all", &[0x1f, 0x8b, 0x08, 0x00][..]] {
        let result = run(bytes, "tasks", Limits::default());
        assert!(result.is_err() || result.unwrap().is_empty());
    }
}

#[test]
fn a_stream_that_inflates_past_its_bound_is_refused_whatever_its_headers_say() {
    // two small files; the whole inflated stream (headers, padding, content) is larger than the bound given
    let bytes = raw_tar(&[
        ("a", tar::EntryType::Regular, "", &[0u8; 600][..]),
        ("b", tar::EntryType::Regular, "", &[0u8; 600][..]),
    ]);
    let tight = Limits {
        max_inflated: 1500,
        ..Limits::default()
    };
    assert!(refused(run(&bytes, "tasks", tight)).contains("larger than allowed"));
    assert!(run(&bytes, "tasks", Limits::default()).is_ok());
}

/// A seeded generator: the fuzz row is the same on every run.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn mutated_archives_never_panic_and_never_give_a_path_that_leaves() {
    let base = raw_tar(&[
        ("pkg/", tar::EntryType::Directory, "", b""),
        ("pkg/bin/x", tar::EntryType::Regular, "", b"hello"),
        ("pkg/share/y", tar::EntryType::Regular, "", &[7u8; 700][..]),
    ]);
    let small = Limits {
        max_unpacked: 1 << 20,
        max_entries: 100,
        max_name_len: 200,
        max_inflated: 1 << 21,
    };
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let (mut accepted, mut refused_count) = (0, 0);
    for _ in 0..3000 {
        let mut bytes = base.clone();
        for _ in 0..=(next(&mut state) % 4) {
            let at = usize::try_from(next(&mut state) % bytes.len() as u64).unwrap();
            bytes[at] ^= 1 << (next(&mut state) % 8);
        }
        if next(&mut state).is_multiple_of(5) {
            let keep = usize::try_from(next(&mut state) % bytes.len() as u64).unwrap();
            bytes.truncate(keep);
        }
        match run(&bytes, "pkg", small) {
            Ok(seen) => {
                accepted += 1;
                for (path, _, _) in seen {
                    assert!(path.is_relative(), "{path:?}");
                    assert!(
                        path.components()
                            .all(|c| matches!(c, std::path::Component::Normal(_))),
                        "{path:?}"
                    );
                }
            }
            Err(_) => refused_count += 1,
        }
    }
    assert_eq!(accepted + refused_count, 3000);
    assert!(refused_count > 0, "the mutations must hit something");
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
fn names_that_differ_only_in_case_are_the_same_place() {
    let bytes = raw_tar(&[
        ("a/Readme", tar::EntryType::Regular, "", b"1"),
        ("a/README", tar::EntryType::Regular, "", b"2"),
    ]);
    assert!(refused(run(&bytes, "tasks", Limits::default())).contains("twice"));
    let folder_over = raw_tar(&[
        ("a/Docs/", tar::EntryType::Directory, "", b""),
        ("a/docs", tar::EntryType::Regular, "", b"x"),
    ]);
    assert!(refused(run(&folder_over, "tasks", Limits::default())).contains("twice"));
}

#[test]
fn only_a_folder_named_exactly_after_the_package_is_a_wrapper() {
    for (folder, wrapped) in [
        ("tasks", true),
        ("tasks-1.0.3", true),
        ("tasksevil", false),
        ("tasks-evil", false),
        ("tasks-", false),
        ("task", false),
    ] {
        let bytes = raw_tar(&[
            (&format!("{folder}/"), tar::EntryType::Directory, "", b""),
            (&format!("{folder}/bin"), tar::EntryType::Regular, "", b"x"),
        ]);
        let seen = run(&bytes, "tasks", Limits::default()).unwrap();
        let first = &seen.last().unwrap().0;
        if wrapped {
            assert_eq!(first, &PathBuf::from("bin"), "{folder}");
        } else {
            assert_eq!(first, &PathBuf::from(format!("{folder}/bin")), "{folder}");
        }
    }
}

#[test]
fn a_name_with_a_control_or_bidirectional_character_is_refused() {
    for name in [
        "a\nb",
        "a\x1bb",
        "a\u{202E}b",
        "a\u{2066}b",
        "a\u{200B}b",
        "a\u{FEFF}b",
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
