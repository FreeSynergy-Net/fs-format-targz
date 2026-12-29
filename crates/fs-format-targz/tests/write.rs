//! The writing side: what is written reads back entry for entry, the same entries give the same bytes, and every fault is refused with its
//! word before anything is written.

use std::path::PathBuf;

use fs_format_targz::{
    Kind, Limits, Refusal, Stage, WriteEntry, WriteOptions, WriteProblem, read, write,
};

type Seen = Vec<(PathBuf, Kind, Vec<u8>)>;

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

fn entry(name: &str, bytes: &[u8], executable: bool) -> WriteEntry {
    if name.ends_with('/') {
        WriteEntry::directory(name, 0o755)
    } else {
        WriteEntry::file(name, bytes, if executable { 0o755 } else { 0o644 })
    }
}

fn plain(entries: &[WriteEntry], limits: &Limits) -> Result<Vec<u8>, WriteProblem> {
    write(entries, &WriteOptions::default(), limits)
}

fn small() -> Limits {
    Limits {
        max_unpacked: 1000,
        max_entries: 2,
        max_name_len: 64,
        max_inflated: 1024 * 1024,
    }
}

#[test]
fn what_is_written_reads_back_with_names_bytes_and_execute_bit() {
    let entries = vec![
        entry("notes/a.txt", b"first text", false),
        entry("bin/run", b"#!/bin/sh\n", true),
        entry("c.txt", &vec![b'c'; 5000], false),
    ];
    let bytes = plain(&entries, &Limits::default()).expect("a good archive");
    let seen = run(&bytes, "other", Limits::default()).expect("it reads");
    let wanted = [
        ("notes/a.txt", false, b"first text".to_vec()),
        ("bin/run", true, b"#!/bin/sh\n".to_vec()),
        ("c.txt", false, vec![b'c'; 5000]),
    ];
    assert_eq!(seen.len(), wanted.len(), "every entry is read back");
    for ((path, kind, data), (name, runnable, bytes)) in seen.iter().zip(wanted) {
        // The parts of the path, not its text: the separator of a path differs between systems.
        let parts: Vec<&str> = path.iter().filter_map(|part| part.to_str()).collect();
        assert_eq!(parts, name.split('/').collect::<Vec<_>>());
        assert_eq!(*kind, Kind::File { runnable });
        assert_eq!(*data, bytes);
    }
}

#[test]
fn the_same_entries_give_the_same_bytes() {
    let entries = vec![entry("a.txt", b"one", false), entry("b", b"two", true)];
    let first = plain(&entries, &Limits::default()).expect("first");
    let second = plain(&entries, &Limits::default()).expect("second");
    assert_eq!(first, second);
}

#[test]
fn a_directory_entry_is_read_back_as_a_folder() {
    let entries = vec![entry("dir/", b"", false), entry("dir/a.txt", b"hi", false)];
    let bytes = plain(&entries, &Limits::default()).expect("good");
    let seen = run(&bytes, "other", Limits::default()).expect("it reads");
    assert_eq!(seen[0].1, Kind::Folder);
    assert_eq!(seen[1].2, b"hi");
}

#[test]
fn a_duplicate_name_is_refused_with_the_readers_word() {
    let entries = vec![entry("a.txt", b"1", false), entry("a.txt", b"2", false)];
    let problem = plain(&entries, &Limits::default()).expect_err("refused");
    assert!(matches!(problem, WriteProblem::Refused(Refusal::Duplicate)));
    assert_eq!(problem.word(), Refusal::Duplicate.word());
}

#[test]
fn a_name_that_leaves_the_archive_is_refused() {
    for name in ["../outside.txt", "/abs.txt", "a/../../b", "bad\nname"] {
        let problem = plain(&[entry(name, b"x", false)], &Limits::default()).expect_err("refused");
        assert!(
            matches!(problem, WriteProblem::Refused(Refusal::LeavesDirectory)),
            "{name} is refused"
        );
    }
}

#[test]
fn a_name_over_the_length_bound_is_refused() {
    let name = "n".repeat(65);
    let result = plain(&[entry(&name, b"x", false)], &small());
    assert!(matches!(
        result,
        Err(WriteProblem::Refused(Refusal::LeavesDirectory))
    ));
}

#[test]
fn more_entries_than_the_bound_are_refused() {
    let entries = vec![
        entry("a", b"1", false),
        entry("b", b"2", false),
        entry("c", b"3", false),
    ];
    let result = plain(&entries, &small());
    assert!(matches!(
        result,
        Err(WriteProblem::Refused(Refusal::TooLarge))
    ));
}

#[test]
fn entries_over_the_unpacked_bound_are_refused() {
    let entries = vec![
        entry("a", &vec![b'a'; 700], false),
        entry("b", &vec![b'b'; 700], false),
    ];
    let result = plain(&entries, &small());
    assert!(matches!(
        result,
        Err(WriteProblem::Refused(Refusal::TooLarge))
    ));
}

#[test]
fn the_words_of_the_problems_are_stable() {
    assert_eq!(WriteProblem::KindMismatch.word(), "targz-kind-mismatch");
    assert_eq!(
        WriteProblem::ModeNotAllowed.word(),
        "targz-mode-not-allowed"
    );
    assert_eq!(
        WriteProblem::Container(Stage::Start).word(),
        "targz-container-start"
    );
    assert_eq!(
        WriteProblem::Container(Stage::Bytes).word(),
        "targz-container-bytes"
    );
    assert_eq!(
        WriteProblem::Container(Stage::Finish).word(),
        "targz-container-finish"
    );
}

#[test]
fn an_archive_that_would_trip_the_inflated_bound_is_refused_not_altered() {
    let limits = Limits {
        max_inflated: 2048,
        ..Limits::default()
    };
    let result = plain(&[entry("zeros", &vec![0; 100_000], false)], &limits);
    assert!(matches!(
        result,
        Err(WriteProblem::Refused(Refusal::TooLarge))
    ));
}

#[test]
fn an_empty_list_is_a_valid_empty_archive() {
    let bytes = plain(&[], &Limits::default()).expect("empty");
    let seen = run(&bytes, "other", Limits::default()).expect("it reads");
    assert!(seen.is_empty(), "nothing in it");
}
