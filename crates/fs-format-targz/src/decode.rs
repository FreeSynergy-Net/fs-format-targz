//! Pattern: Guard - the ONE place that opens a decoder. Every byte of the tar of an archive comes out of a [`Bounded`], which counts the
//! inflated bytes while they are read and refuses past the bound; no other file of this crate names a decoder (a test reads the source
//! files to prove it). The tar walk takes only a `Bounded`, so an unbounded read has no way in.

use std::cell::Cell;
use std::io::{self, BufRead, Read};
use std::rc::Rc;

use flate2::bufread::GzDecoder;

use crate::refusal::{InflatedTooMuch, Refusal};

/// The compressed bytes handed to the decoder; it counts what is left, so that after the decoder has ended the caller can see whether
/// the decoder used the input up. The count is only as exact as the decoder's reading: a decoder that read ahead past the end of its
/// first member would hide trailing bytes from it. gzip (`flate2` bufread) consumes exactly what it used (read in the source of the
/// version pinned in `Cargo.lock`); the rows of `tests/trailing_large.rs` prove it for a second member whose compressed size is over
/// 64 KiB, but do not replace a re-check of the sources whenever the lock moves `flate2`.
struct Tracked<'a> {
    bytes: &'a [u8],
    left: Rc<Cell<usize>>,
}

impl Read for Tracked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.bytes.read(buf)?;
        self.left.set(self.bytes.len());
        Ok(n)
    }
}

impl BufRead for Tracked<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        Ok(self.bytes)
    }

    fn consume(&mut self, amount: usize) {
        self.bytes = &self.bytes[amount.min(self.bytes.len())..];
        self.left.set(self.bytes.len());
    }
}

/// A reader that counts what comes out of the gzip decoder and stops with a refusal once more than the bound has come out.
pub(crate) struct Bounded<'a> {
    inner: GzDecoder<Tracked<'a>>,
    left_to_inflate: u64,
    left: Rc<Cell<usize>>,
    reached_end: bool,
}

impl<'a> Bounded<'a> {
    /// Opens the decoder over `bytes`; at most `max_inflated` bytes come out.
    pub(crate) fn open(bytes: &'a [u8], max_inflated: u64) -> Self {
        let left = Rc::new(Cell::new(bytes.len()));
        let source = Tracked {
            bytes,
            left: Rc::clone(&left),
        };
        Self {
            inner: GzDecoder::new(source),
            left_to_inflate: max_inflated,
            left,
            reached_end: false,
        }
    }

    /// Ends the stream after the tar walk saw its end marker: refuses a stream that ended before any marker, reads what is left of the
    /// decoder (still within the bound), refuses any byte other than zero after the end marker, and refuses any compressed byte the
    /// decoder did not use (a second gzip member, or plain garbage): tools that read concatenated members would unpack more entries
    /// than this reader shows.
    pub(crate) fn finish(&mut self) -> Result<(), Refusal> {
        if self.reached_end {
            return Err(Refusal::Broken("the tar has no end marker".into()));
        }
        let mut buf = [0u8; 4096];
        loop {
            match self.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if buf[..n].iter().any(|&b| b != 0) {
                        return Err(Refusal::Broken("data after the end of the tar".into()));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(Refusal::from(e)),
            }
        }
        if self.left.get() == 0 {
            Ok(())
        } else {
            Err(Refusal::TrailingData)
        }
    }
}

impl Read for Bounded<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 && !buf.is_empty() {
            self.reached_end = true;
        }
        match self.left_to_inflate.checked_sub(n as u64) {
            Some(rest) => {
                self.left_to_inflate = rest;
                Ok(n)
            }
            None => Err(io::Error::other(InflatedTooMuch)),
        }
    }
}
