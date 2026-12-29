//! The links of one archive judged together: a target may end at another link but never walk through one, because two links that each
//! stay inside the root alone can climb above it together.

use fs_format_targz::{Limits, Refusal, WriteEntry, WriteOptions, WriteProblem, write};

fn put(entries: &[WriteEntry]) -> Result<Vec<u8>, WriteProblem> {
    write(entries, &WriteOptions::default(), &Limits::default())
}

fn word(problem: &WriteProblem) -> &'static str {
    match problem {
        WriteProblem::Refused(refusal) => refusal.word(),
        other => other.word(),
    }
}

#[test]
fn two_links_that_climb_above_the_root_together_are_refused() {
    let entries = [
        WriteEntry::directory("x/", 0o755),
        WriteEntry::symlink("x/l", ".."),
        WriteEntry::symlink("y", "x/l/.."),
    ];
    let problem = put(&entries).expect_err("refused");
    assert_eq!(word(&problem), Refusal::LeavesDirectory.word());
}

#[test]
fn the_pair_is_refused_in_either_order() {
    let entries = [
        WriteEntry::symlink("y", "x/l/.."),
        WriteEntry::directory("x/", 0o755),
        WriteEntry::symlink("x/l", ".."),
    ];
    let problem = put(&entries).expect_err("refused");
    assert_eq!(word(&problem), Refusal::LeavesDirectory.word());
}

#[test]
fn a_target_that_walks_through_a_link_is_refused_even_when_it_stays_inside() {
    let entries = [
        WriteEntry::directory("d/", 0o755),
        WriteEntry::file("d/file", b"x", 0o644),
        WriteEntry::symlink("d/l", "."),
        WriteEntry::symlink("y", "d/l/file"),
    ];
    let problem = put(&entries).expect_err("refused");
    assert_eq!(word(&problem), Refusal::LeavesDirectory.word());
}

#[test]
fn a_chain_of_links_that_each_end_at_a_link_is_accepted() {
    let entries = [
        WriteEntry::file("real", b"x", 0o644),
        WriteEntry::symlink("b", "real"),
        WriteEntry::symlink("a", "b"),
        WriteEntry::symlink("c", "./a"),
    ];
    put(&entries).expect("a chain that only ends at links");
}

#[test]
fn a_link_whose_target_walks_through_itself_is_refused() {
    let problem = put(&[WriteEntry::symlink("a", "a/b")]).expect_err("refused");
    assert_eq!(word(&problem), Refusal::LeavesDirectory.word());
}
