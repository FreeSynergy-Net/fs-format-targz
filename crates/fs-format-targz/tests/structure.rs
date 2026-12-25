//! Pattern: none (test). The structural reason that no read of an archive is unbounded: only `decode.rs` names a decoder, and the tar
//! walk, the one reader of tar bytes, takes a `Bounded` and nothing else.

use std::fs;

#[test]
fn only_the_bounded_reader_names_a_decoder_and_the_walk_takes_it() {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut walks = 0;
    for item in fs::read_dir(src).unwrap() {
        let path = item.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for word in ["GzDecoder", "flate2::read", "flate2::bufread"] {
            if name != "decode.rs" {
                assert!(!text.contains(word), "{name} names {word}");
            }
        }
        if name == "walk.rs" {
            assert!(text.contains("Bounded::open("));
            assert!(
                !text.contains("tar::Archive::new(bytes"),
                "the walk must not read the bytes without the bounded reader"
            );
            walks += 1;
        }
    }
    assert_eq!(walks, 1);
}
