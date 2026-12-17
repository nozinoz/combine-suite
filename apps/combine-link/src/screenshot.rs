//! Pure-std RGBA -> PNG encoder for `--screenshot <path>` captures without external crates.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Writes an RGBA pixel buffer (`width * height * 4` bytes) to `path` as a valid PNG image.
pub fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow".to_string())?;
    if rgba.len() != expected {
        return Err(format!(
            "RGBA buffer length mismatch: expected {expected}, got {}",
            rgba.len()
        ));
    }
    if width == 0 || height == 0 {
        return Err("image dimensions must be non-zero".to_string());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    // Build filtered scanlines (filter type 0 = None per row).
    let row_bytes = (width as usize) * 4;
    let raw_len = (row_bytes + 1) * (height as usize);
    let mut raw = Vec::with_capacity(raw_len);
    for y in 0..(height as usize) {
        raw.push(0); // filter byte 0
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap raw scanlines in zlib stream with uncompressed DEFLATE stored blocks (max 65535 bytes/block).
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: no dict, fastest, FCHECK valid ((0x78 * 256 + 0x01) % 31 == 0)

    let chunks = raw.chunks(65_535);
    let total_chunks = chunks.len();
    for (idx, chunk) in chunks.enumerate() {
        let is_last = idx + 1 == total_chunks;
        zlib.push(if is_last { 0x01 } else { 0x00 });
        let len = chunk.len() as u16;
        let nlen = !len;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&nlen.to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    let tmp_path = path.with_extension("png.tmp");
    {
        let f = File::create(&tmp_path).map_err(|e| e.to_string())?;
        let mut w = BufWriter::new(f);
        w.write_all(&[137, 80, 78, 71, 13, 10, 26, 10])
            .map_err(|e| e.to_string())?;

        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&height.to_be_bytes());
        ihdr[8] = 8; // bit depth
        ihdr[9] = 6; // color type RGBA
        ihdr[10] = 0; // compression method
        ihdr[11] = 0; // filter method
        ihdr[12] = 0; // interlace none
        write_png_chunk(&mut w, b"IHDR", &ihdr).map_err(|e| e.to_string())?;
        write_png_chunk(&mut w, b"IDAT", &zlib).map_err(|e| e.to_string())?;
        write_png_chunk(&mut w, b"IEND", &[]).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp_path, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_png_chunk<W: Write>(w: &mut W, tag: &[u8; 4], data: &[u8]) -> std::io::Result<()> {
    let len = data.len() as u32;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(tag)?;
    w.write_all(data)?;
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(tag);
    crc_input.extend_from_slice(data);
    let crc = crc32(&crc_input);
    w.write_all(&crc.to_be_bytes())?;
    Ok(())
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_valid_png_signature_and_chunks() {
        let dir = std::env::temp_dir().join(format!("combine-link-png-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("test.png");
        let rgba = vec![46, 196, 182, 255].repeat(4 * 4);
        write_rgba_png(&out, 4, 4, &rgba).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&bytes[12..16], b"IHDR");
        assert!(bytes.ends_with(b"IEND\xAE\x42\x60\x82"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
