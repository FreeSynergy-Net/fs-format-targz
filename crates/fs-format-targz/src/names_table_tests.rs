//! Pattern: none (test). Runs every case of the golden table `tests/data/name-rules.toml` against the name rules. The same bytes of the
//! table are in `fs-format-deb`, which runs them against its own copy of the rules: the two stay equal until the rules are shared.

use std::path::Path;

use super::{clean, name_text};
use crate::limits::Limits;

const TABLE: &str = include_str!("../tests/data/name-rules.toml");

/// One case of the table: `key = "value"` or `key = number` lines under each `[[case]]` header.
#[derive(Default)]
struct Case {
    note: String,
    hex: String,
    max: usize,
    expect: String,
    clean: String,
    kind: String,
}

fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for line in TABLE
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line == "[[case]]" {
            out.push(Case::default());
            continue;
        }
        let (key, value) = line.split_once(" = ").expect("a key = value line");
        let value = value.trim_matches('"');
        let case = out.last_mut().expect("a case header first");
        match key {
            "note" => case.note = value.to_string(),
            "hex" => case.hex = value.to_string(),
            "max" => case.max = value.parse().expect("a number"),
            "expect" => case.expect = value.to_string(),
            "clean" => case.clean = value.to_string(),
            "kind" => case.kind = value.to_string(),
            other => panic!("unknown key {other}"),
        }
    }
    out
}

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
        .collect()
}

/// The pipeline of this crate for one name: the text rule, then the path cleaning. This crate has ONE refusal kind for all three
/// table kinds (`LeavesDirectory`), so a refusal is checked as a refusal, and the kind name of the table is only checked to be known.
fn run(bytes: &[u8], limits: Limits) -> Result<Option<String>, ()> {
    let text = name_text(bytes.to_vec()).map_err(|_| ())?;
    let cleaned = clean(Path::new(&text), limits).map_err(|_| ())?;
    Ok(cleaned.map(|path| path.to_string_lossy().replace('\\', "/")))
}

#[test]
fn every_case_of_the_golden_table_holds() {
    let all = cases();
    assert!(
        all.len() >= 30,
        "the table is read whole: {} cases",
        all.len()
    );
    for case in all {
        let limits = Limits {
            max_name_len: case.max,
            ..Limits::default()
        };
        let got = run(&unhex(&case.hex), limits);
        let note = &case.note;
        if case.expect == "accepted" {
            let want = (case.clean != "none").then_some(case.clean.clone());
            assert_eq!(got, Ok(want), "{note}");
        } else {
            assert!(
                ["bad-text", "leaves-directory", "too-long"].contains(&case.kind.as_str()),
                "{note}"
            );
            assert_eq!(got, Err(()), "{note}");
        }
    }
}

/// Pins TODAY's behaviour, which is the known difference to `fs-format-deb`: a NUL at the END of a name is dropped and the name is
/// accepted as `a/b` (the deb reader refuses it). This is a security finding recorded in the CHECKLIST. Turn this row into a refusal
/// together with the shared name rules; until then it stops the difference from widening silently.
#[test]
fn a_nul_at_the_end_of_a_name_is_dropped_today() {
    let got = name_text(b"a/b\0".to_vec());
    assert!(matches!(got.as_deref(), Ok("a/b")), "the NUL is dropped");
}
