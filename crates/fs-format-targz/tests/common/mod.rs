//! The helpers of the reader rows: small tar.gz archives built by hand, and one run that only collects what the visitor was given.

use std::path::PathBuf;

use fs_format_targz::{Kind, Limits, Refusal, read};

pub type Seen = Vec<(PathBuf, Kind, Vec<u8>)>;

pub fn gz_tar(
    build: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<&mut Vec<u8>>>),
) -> Vec<u8> {
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    build(&mut b);
    b.into_inner().unwrap().finish().unwrap();
    raw
}

pub fn raw_tar(entries: &[(&str, tar::EntryType, &str, &[u8])]) -> Vec<u8> {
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

pub fn run(bytes: &[u8], name: &str, limits: Limits) -> Result<Seen, Refusal> {
    let mut seen = Vec::new();
    read(bytes, name, limits, &|| false, &mut |path, kind, body| {
        let mut data = Vec::new();
        std::io::Read::read_to_end(body, &mut data).map_err(Refusal::from)?;
        seen.push((path.to_owned(), kind, data));
        Ok(())
    })?;
    Ok(seen)
}

pub fn refused(result: Result<Seen, Refusal>) -> String {
    result.expect_err("the archive is refused").to_string()
}
