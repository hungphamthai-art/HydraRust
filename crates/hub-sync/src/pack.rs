//! A save's files, compressed: some are 30 MB of nothing with a few KB in
//! them, and sending those took most of a sync.

use std::fs::File;
use std::io::{BufReader, BufWriter, Error, Read, Result, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};

const PART: usize = 256 * 1024;

/// Compresses `from` into `to`; the hash of what was read.
pub fn pack(from: &Path, to: &Path) -> Result<String> {
    let mut from = File::open(from)?;
    let mut out = GzEncoder::new(BufWriter::new(File::create(to)?), Compression::new(3));
    let mut hash = Sha256::new();
    let mut part = vec![0; PART];
    loop {
        let read = from.read(&mut part)?;
        if read == 0 {
            break;
        }
        hash.update(&part[..read]);
        out.write_all(&part[..read])?;
    }
    out.finish()?.flush()?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The file again, which has to have `size` bytes: a small file that would
/// fill the disk is refused.
pub fn unpack(from: &Path, to: &Path, size: u64) -> Result<()> {
    let from = GzDecoder::new(BufReader::new(File::open(from)?));
    let mut out = BufWriter::new(File::create(to)?);
    let written = std::io::copy(&mut from.take(size.saturating_add(1)), &mut out)?;
    out.flush()?;
    if written != size {
        return Err(Error::other("another size than it should have"));
    }
    Ok(())
}
