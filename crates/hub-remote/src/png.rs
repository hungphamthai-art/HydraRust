//! A picture of the screen as a file, with nothing but a compressor.

use std::io::{self, Write};
use std::path::Path;

fn crc(parts: &[&[u8]]) -> u32 {
    let mut all = flate2::Crc::new();
    for part in parts {
        all.update(part);
    }
    all.sum()
}

/// `dots`: blue, green, red and one nobody uses, row by row.
pub fn write(to: &Path, width: u32, height: u32, dots: &[u8]) -> io::Result<()> {
    if dots.len() != (width * height * 4) as usize || dots.is_empty() {
        return Err(io::Error::other("no-picture"));
    }
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for row in dots.chunks_exact(width as usize * 4) {
        let mut line = vec![0u8];
        line.extend(row.chunks_exact(4).flat_map(|d| [d[2], d[1], d[0]]));
        packed.write_all(&line)?;
    }
    let packed = packed.finish()?;
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, body) in [(b"IHDR", &head), (b"IDAT", &packed), (b"IEND", &Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(name);
        out.extend(body);
        out.extend(crc(&[name, body]).to_be_bytes());
    }
    std::fs::write(to, out)
}
