//! The header of one entry to write.
//!
//! Pattern: Builder - one tar header from an entry and the options, written raw so that a `./` prefix is kept (the `tar` crate drops it
//! from a path it sets itself); a name or a link target over the 100 bytes of the field goes into a GNU long record before the entry.

use std::io::Write;

use tar::{Builder, EntryType, Header};

use crate::write_entry::WriteEntry;
use crate::write_kind::WriteKind;
use crate::write_options::WriteOptions;
use crate::write_problem::{Stage, WriteProblem};

/// The bytes of the name field and of the link name field of a header.
const FIELD: usize = 100;

/// The made-up name of the header that carries a long name.
const LONG_MARKER: &[u8] = b"././@LongLink";

/// Writes `entry` into `builder`: owner root (user 0, group 0, names `root`), the mtime of the options, the mode of the entry.
pub(crate) fn append<W: Write>(
    builder: &mut Builder<W>,
    entry: &WriteEntry,
    options: WriteOptions,
) -> Result<(), WriteProblem> {
    let name = if options.dot_prefix {
        format!("./{}", entry.name)
    } else {
        entry.name.clone()
    };
    let (entry_type, size, target) = match &entry.kind {
        WriteKind::File(bytes) => (
            EntryType::Regular,
            u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            None,
        ),
        WriteKind::Directory => (EntryType::Directory, 0, None),
        WriteKind::Symlink(target) => (EntryType::Symlink, 0, Some(target.as_str())),
    };
    let mut header = Header::new_gnu();
    header.set_entry_type(entry_type);
    header.set_size(size);
    header.set_mode(entry.mode);
    header.set_mtime(u64::from(options.mtime));
    header.set_uid(0);
    header.set_gid(0);
    header
        .set_username("root")
        .and_then(|()| header.set_groupname("root"))
        .map_err(|_| WriteProblem::Container(Stage::Start))?;
    put(
        builder,
        &mut header.as_old_mut().name,
        name.as_bytes(),
        EntryType::GNULongName,
        options.mtime,
    )?;
    if let Some(target) = target {
        put(
            builder,
            &mut header.as_old_mut().linkname,
            target.as_bytes(),
            EntryType::GNULongLink,
            options.mtime,
        )?;
    }
    header.set_cksum();
    let empty: &[u8] = &[];
    let body = match &entry.kind {
        WriteKind::File(bytes) => bytes.as_slice(),
        _ => empty,
    };
    builder
        .append(&header, body)
        .map_err(|_| WriteProblem::Container(Stage::Bytes))
}

/// Puts `text` into a header field; a text over the field is cut and written whole into a long record of `kind` first.
fn put<W: Write>(
    builder: &mut Builder<W>,
    field: &mut [u8; FIELD],
    text: &[u8],
    kind: EntryType,
    mtime: u32,
) -> Result<(), WriteProblem> {
    let used = text.len().min(FIELD);
    field[..used].copy_from_slice(&text[..used]);
    if text.len() > FIELD {
        long_record(builder, text, kind, mtime)?;
    }
    Ok(())
}

/// The record that holds a whole long name or link target (the text and a closing NUL), as GNU tar writes it.
fn long_record<W: Write>(
    builder: &mut Builder<W>,
    text: &[u8],
    kind: EntryType,
    mtime: u32,
) -> Result<(), WriteProblem> {
    let mut data = text.to_vec();
    data.push(0);
    let mut header = Header::new_gnu();
    header.as_old_mut().name[..LONG_MARKER.len()].copy_from_slice(LONG_MARKER);
    header.set_entry_type(kind);
    header.set_mode(0o644);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(u64::from(mtime));
    header.set_size(u64::try_from(data.len()).unwrap_or(u64::MAX));
    header.set_cksum();
    builder
        .append(&header, data.as_slice())
        .map_err(|_| WriteProblem::Container(Stage::Bytes))
}
