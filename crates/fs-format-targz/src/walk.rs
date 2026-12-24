//! Pattern: Guard - the walk over the entries without letting the tar crate resolve the long-name and PAX records.

use std::io::Read;

use flate2::read::GzDecoder;

use crate::limits::Limits;
use crate::names::name_text;
use crate::refusal::{Bounded, Refusal};

/// What one pass over the archive has seen so far.
#[derive(Default)]
pub(crate) struct Seen {
    pub(crate) entries: usize,
    bytes: u64,
}

impl Seen {
    /// `size` is the size the reader really takes (a PAX record overrides the header field).
    pub(crate) fn take(&mut self, size: u64, limits: Limits) -> Result<(), Refusal> {
        self.entries += 1;
        self.bytes = self.bytes.saturating_add(size);
        if self.entries > limits.max_entries || self.bytes > limits.max_unpacked {
            return Err(Refusal::TooLarge);
        }
        Ok(())
    }
}

pub(crate) fn open(bytes: &[u8], limits: Limits) -> tar::Archive<Bounded<GzDecoder<&[u8]>>> {
    tar::Archive::new(Bounded {
        inner: GzDecoder::new(bytes),
        left: limits.max_inflated,
    })
}

pub(crate) fn stopped(stop: &dyn Fn() -> bool) -> Result<(), Refusal> {
    if stop() {
        Err(Refusal::Cancelled)
    } else {
        Ok(())
    }
}

/// The most bytes of one PAX record (the key-value text of an extension): a path, a size and a few more. A bound as a data floor.
const PAX_MAX: u64 = 64 * 1024;

/// One entry of the archive with the name and size of the records before it already applied.
pub(crate) struct Logical {
    pub(crate) path: String,
    pub(crate) kind: tar::EntryType,
    pub(crate) mode: u32,
}

/// Reads one record that is only text (a long name, a PAX record) into memory, but only if its HEADER size is within `bound`: a record
/// that claims gigabytes is refused before one byte of it is read (the tar crate itself would read the whole record into a vector).
pub(crate) fn record(entry: &mut dyn Read, size: u64, bound: u64) -> Result<Vec<u8>, Refusal> {
    if size > bound {
        return Err(Refusal::TooLarge);
    }
    let mut data = Vec::new();
    entry.take(size).read_to_end(&mut data)?;
    Ok(data)
}

/// Walks the entries in the order of the archive WITHOUT letting the tar crate resolve the long-name and PAX records (it reads those whole
/// into memory before any bound can apply): they are read here, within their own bounds, and applied to the entry that follows.
pub(crate) fn walk(
    bytes: &[u8],
    limits: Limits,
    stop: &dyn Fn() -> bool,
    each: &mut dyn FnMut(&Logical, &mut dyn Read) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let mut archive = open(bytes, limits);
    let mut seen = Seen::default();
    let mut long_path: Option<String> = None;
    let mut pax_size: Option<u64> = None;
    let name_bound = u64::try_from(limits.max_name_len)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    for entry in archive.entries()?.raw(true) {
        stopped(stop)?;
        let mut entry = entry?;
        let header_size = entry.header().size()?;
        let kind = entry.header().entry_type();
        if kind.is_gnu_longname() {
            seen.take(0, limits)?;
            long_path = Some(name_text(record(&mut entry, header_size, name_bound)?)?);
            continue;
        }
        if kind.is_gnu_longlink() || kind.is_pax_global_extensions() {
            seen.take(0, limits)?;
            let bound = if kind.is_gnu_longlink() {
                name_bound
            } else {
                PAX_MAX
            };
            record(&mut entry, header_size, bound)?;
            continue;
        }
        if kind.is_pax_local_extensions() {
            seen.take(0, limits)?;
            let data = record(&mut entry, header_size, PAX_MAX)?;
            for extension in tar::PaxExtensions::new(&data) {
                let extension = extension.map_err(|e| Refusal::Broken(e.to_string()))?;
                match extension.key() {
                    Ok("path") => {
                        let value = extension
                            .value()
                            .map_err(|e| Refusal::Broken(e.to_string()))?;
                        long_path = Some(name_text(value.as_bytes().to_vec())?);
                    }
                    Ok("size") => {
                        let value = extension
                            .value()
                            .map_err(|e| Refusal::Broken(e.to_string()))?;
                        pax_size = Some(
                            value
                                .parse::<u64>()
                                .map_err(|e| Refusal::Broken(e.to_string()))?,
                        );
                    }
                    _ => {}
                }
            }
            continue;
        }
        // a size in a PAX record must be the size of the header: the walk goes by the header, so a different one is a hidden size
        let size = match pax_size.take() {
            Some(pax) if pax != header_size => {
                return Err(if pax > limits.max_unpacked {
                    Refusal::TooLarge
                } else {
                    Refusal::Broken("a PAX size differs from the size of the header".into())
                });
            }
            _ => header_size,
        };
        seen.take(size, limits)?;
        let path = match long_path.take() {
            Some(path) => path,
            None => name_text(entry.header().path_bytes().into_owned())?,
        };
        let logical = Logical {
            path,
            kind,
            mode: entry.header().mode()?,
        };
        each(&logical, &mut entry)?;
    }
    Ok(())
}
