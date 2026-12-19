//! How far phase A is: it takes long enough on the real dumps that the
//! caller wants to show it.

use std::cell::Cell;
use std::io::Read;
use std::rc::Rc;

/// What phase A is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Checking the dumps against the checksum file.
    Checksum,
    Artists,
    Masters,
    Releases,
}

/// One progress report. Bytes are bytes of the gzipped dump files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done_bytes: u64,
    pub total_bytes: u64,
    /// Records read so far in this stage (artists, masters or releases).
    pub records: u64,
}

/// A reader that counts the bytes read through it.
pub(crate) struct CountingReader<R> {
    inner: R,
    count: Rc<Cell<u64>>,
}

impl<R> CountingReader<R> {
    /// The reader, and a handle to the number of bytes read so far.
    pub fn new(inner: R) -> (Self, Rc<Cell<u64>>) {
        let count = Rc::new(Cell::new(0));
        let reader = CountingReader {
            inner,
            count: Rc::clone(&count),
        };
        (reader, count)
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.set(self.count.get() + n as u64);
        Ok(n)
    }
}
