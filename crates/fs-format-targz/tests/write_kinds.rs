//! The writing side, part two: the options (time stamp, `./` prefix), the modes, the symbolic links and the owner names, checked on the
//! headers with the `tar` crate and on the bytes with the crate's own reader.

use std::io::Read;

use fs_format_targz::{Kind, Limits, Refusal, WriteEntry, WriteOptions, WriteProblem, read, write};

/// One header as the foreign `tar` crate reads it back.
struct Header {
    path: Vec<u8>,
    kind: tar::EntryType,
    mode: u32,
    mtime: u64,
    user: String,
    group: String,
    link: Option<String>,
}

fn headers(bytes: &[u8]) -> Vec<Header> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    let mut out = Vec::new();
    for entry in archive.entries().expect("entries") {
        let entry = entry.expect("entry");
        let header = entry.header();
        out.push(Header {
            path: entry.path_bytes().into_owned(),
            kind: header.entry_type(),
            mode: header.mode().expect("mode"),
            mtime: header.mtime().expect("mtime"),
            user: header.username().expect("user").unwrap_or("").to_owned(),
            group: header.groupname().expect("group").unwrap_or("").to_owned(),
            link: header
                .link_name()
                .expect("link")
                .map(|path| path.to_string_lossy().into_owned()),
        });
    }
    out
}

fn put(entries: &[WriteEntry]) -> Result<Vec<u8>, WriteProblem> {
    write(entries, &WriteOptions::default(), &Limits::default())
}

fn refused(problem: &WriteProblem) -> &'static str {
    match problem {
        WriteProblem::Refused(refusal) => refusal.word(),
        other => other.word(),
    }
}

#[test]
fn the_mtime_is_written_into_every_header_and_the_gzip_header() {
    let options = WriteOptions {
        mtime: 1_700_000_000,
        ..WriteOptions::default()
    };
    let entries = [
        WriteEntry::directory("d/", 0o755),
        WriteEntry::file("d/a", b"x", 0o644),
    ];
    let bytes = write(&entries, &options, &Limits::default()).expect("good");
    let found = headers(&bytes);
    assert_eq!(found.len(), 2, "both entries");
    assert!(found.iter().all(|header| header.mtime == 1_700_000_000));
    // the gzip header holds the time stamp in bytes 4 to 7, little endian
    assert_eq!(&bytes[4..8], &1_700_000_000_u32.to_le_bytes());
}

#[test]
fn the_default_options_are_time_zero_and_no_prefix() {
    let options = WriteOptions::default();
    assert_eq!(options.mtime, 0);
    assert!(!options.dot_prefix);
}

#[test]
fn a_mode_is_written_and_read_back() {
    let bytes = put(&[WriteEntry::file("run", b"x", 0o750)]).expect("good");
    assert_eq!(headers(&bytes)[0].mode, 0o750);
    let mut seen = Vec::new();
    read(
        &bytes,
        "p",
        Limits::default(),
        &|| false,
        &mut |_, kind, _| {
            seen.push(kind);
            Ok(())
        },
    )
    .expect("it reads");
    assert_eq!(seen, [Kind::File { runnable: true }]);
}

#[test]
fn a_mode_with_a_bit_outside_the_permissions_is_refused() {
    for mode in [0o4755, 0o2755, 0o1755, 0o100_644, 0o40_755, 0o1000] {
        let problem = put(&[WriteEntry::file("a", b"x", mode)]).expect_err("refused");
        assert!(
            matches!(problem, WriteProblem::ModeNotAllowed),
            "{mode:o} is refused"
        );
    }
    let problem = put(&[WriteEntry::directory("d/", 0o1777)]).expect_err("sticky");
    assert_eq!(problem.word(), "targz-mode-not-allowed");
}

#[test]
fn a_symlink_with_a_relative_target_is_written_and_its_bytes_pass_the_walk() {
    let entries = [
        WriteEntry::directory("usr/", 0o755),
        WriteEntry::directory("usr/lib/", 0o755),
        WriteEntry::file("usr/lib/real", b"x", 0o644),
        WriteEntry::symlink("usr/lib/alias", "real"),
        WriteEntry::symlink("usr/up", "lib/../lib/real"),
        WriteEntry::symlink("top", "usr/lib"),
    ];
    let bytes = put(&entries).expect("good");
    let found = headers(&bytes);
    assert_eq!(found.len(), entries.len());
    let alias = &found[3];
    assert_eq!(alias.kind, tar::EntryType::Symlink);
    assert_eq!(alias.link.as_deref(), Some("real"));
    assert_eq!(alias.mode, 0o777);
    // the reader gives no link out: the plain read refuses it, as it always did
    let result = read(
        &bytes,
        "p",
        Limits::default(),
        &|| false,
        &mut |_, _, body| {
            std::io::copy(body, &mut std::io::sink()).map_err(Refusal::from)?;
            Ok(())
        },
    );
    assert!(matches!(result, Err(Refusal::LinkOrSpecial)));
}

#[test]
fn a_long_name_and_a_long_target_are_written_whole() {
    let name = format!("{}/file", "n".repeat(150));
    let target = format!("../{name}");
    let options = WriteOptions {
        dot_prefix: true,
        ..WriteOptions::default()
    };
    let entries = [
        WriteEntry::file(name.clone(), b"x", 0o644),
        WriteEntry::symlink("a/link", target.clone()),
    ];
    let bytes = write(&entries, &options, &Limits::default()).expect("good");
    let found = headers(&bytes);
    assert_eq!(found[0].path, format!("./{name}").into_bytes());
    assert_eq!(found[1].link.as_deref(), Some(target.as_str()));
}

#[test]
fn an_absolute_target_is_refused_before_writing() {
    let problem = put(&[WriteEntry::symlink("a", "/etc/passwd")]).expect_err("refused");
    assert_eq!(refused(&problem), Refusal::LeavesDirectory.word());
}

#[test]
fn a_target_that_leaves_the_root_is_refused_before_writing() {
    for (name, target) in [
        ("a", "../x"),
        ("d/a", "../../x"),
        ("d/a", "x/../../../y"),
        ("a", ""),
        ("a", "bad\nname"),
    ] {
        let problem = put(&[WriteEntry::symlink(name, target)]).expect_err("refused");
        assert!(
            matches!(problem, WriteProblem::Refused(Refusal::LeavesDirectory)),
            "{name} -> {target:?} is refused"
        );
    }
}

#[test]
fn nothing_may_be_written_below_a_symlink_or_a_file() {
    for entries in [
        vec![
            WriteEntry::symlink("link", "x"),
            WriteEntry::file("link/inner", b"x", 0o644),
        ],
        vec![
            WriteEntry::file("inner/deep", b"x", 0o644),
            WriteEntry::file("inner", b"x", 0o644),
        ],
    ] {
        let problem = put(&entries).expect_err("refused");
        assert!(matches!(problem, WriteProblem::Refused(Refusal::Duplicate)));
    }
}

#[test]
fn the_dot_prefix_is_added_by_the_writer_and_read_back_without_it() {
    let options = WriteOptions {
        dot_prefix: true,
        ..WriteOptions::default()
    };
    let entries = [
        WriteEntry::directory("usr/", 0o755),
        WriteEntry::file("usr/x", b"hi", 0o644),
    ];
    let bytes = write(&entries, &options, &Limits::default()).expect("good");
    let found = headers(&bytes);
    assert_eq!(found[0].path, b"./usr/");
    assert_eq!(found[0].kind, tar::EntryType::Directory);
    assert_eq!(found[1].path, b"./usr/x");
    let mut seen = Vec::new();
    read(
        &bytes,
        "p",
        Limits::default(),
        &|| false,
        &mut |path, kind, body| {
            let mut data = Vec::new();
            body.read_to_end(&mut data).map_err(Refusal::from)?;
            seen.push((path.to_string_lossy().replace('\\', "/"), kind, data));
            Ok(())
        },
    )
    .expect("it reads");
    assert_eq!(seen[0], ("usr".to_owned(), Kind::Folder, Vec::new()));
    assert_eq!(seen[1].0, "usr/x");
    assert_eq!(seen[1].2, b"hi");
}

#[test]
fn a_name_of_the_caller_that_starts_with_dot_slash_is_refused() {
    for options in [
        WriteOptions::default(),
        WriteOptions {
            dot_prefix: true,
            ..WriteOptions::default()
        },
    ] {
        for entry in [
            WriteEntry::file("./a", b"x", 0o644),
            WriteEntry::directory("./d/", 0o755),
            WriteEntry::symlink("./l", "a"),
        ] {
            let problem = write(&[entry], &options, &Limits::default()).expect_err("refused");
            assert!(matches!(
                problem,
                WriteProblem::Refused(Refusal::LeavesDirectory)
            ));
        }
    }
}

#[test]
fn a_name_and_a_kind_that_disagree_are_refused() {
    let wrong = [
        WriteEntry::file("dir/", b"", 0o644),
        WriteEntry::file("dir/", b"x", 0o644),
        WriteEntry::directory("dir", 0o755),
        WriteEntry::symlink("dir/", "x"),
    ];
    for entry in wrong {
        let problem = put(&[entry]).expect_err("refused");
        assert!(matches!(problem, WriteProblem::KindMismatch));
    }
}

#[test]
fn the_owner_is_root_by_number_and_by_name() {
    let bytes = put(&[
        WriteEntry::directory("d/", 0o755),
        WriteEntry::file("d/a", b"x", 0o644),
        WriteEntry::symlink("d/l", "a"),
    ])
    .expect("good");
    for header in headers(&bytes) {
        assert_eq!(header.user, "root");
        assert_eq!(header.group, "root");
    }
}

#[test]
fn only_the_bytes_of_files_count_for_the_unpacked_bound() {
    let limits = Limits {
        max_unpacked: 4,
        ..Limits::default()
    };
    let entries = [
        WriteEntry::directory("d/", 0o755),
        WriteEntry::symlink("l", "d"),
        WriteEntry::file("d/a", b"1234", 0o644),
    ];
    write(&entries, &WriteOptions::default(), &limits).expect("4 bytes of files fit");
    let more = [WriteEntry::file("d/a", b"12345", 0o644)];
    let problem = write(&more, &WriteOptions::default(), &limits).expect_err("5 do not");
    assert!(matches!(problem, WriteProblem::Refused(Refusal::TooLarge)));
}
