//! Pattern: none (test). The bounds: size, entry count, inflate, the execute bit only, cancel, garbage, a seeded mutation row.

mod common;

use common::{gz_tar, raw_tar, refused, run};
use fs_format_targz::{Kind, Limits, Refusal, read};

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
