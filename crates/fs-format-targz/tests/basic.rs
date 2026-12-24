//! Pattern: none (test). What a good archive gives: order, content, the wrapper folder, the case rule.

mod common;

use common::{raw_tar, refused, run};
use fs_format_targz::{Kind, Limits};
use std::path::PathBuf;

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
