//! Builders for test comics. Shared by the integration tests and the crate's own tests.
#![allow(dead_code)]

use std::io::{Cursor, Write};
use std::path::Path;

use image::{ImageFormat, Rgb, RgbImage};

pub fn picture(format: ImageFormat, w: u32, h: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |x, y| Rgb([(x % 251) as u8, (y % 241) as u8, ((x * y) % 239) as u8]));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

pub fn jpg(w: u32, h: u32) -> Vec<u8> {
    picture(ImageFormat::Jpeg, w, h)
}

pub fn png(w: u32, h: u32) -> Vec<u8> {
    picture(ImageFormat::Png, w, h)
}

pub fn zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        w.start_file(*name, options).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap();
}

pub fn sevenz(path: &Path, entries: &[(&str, &[u8])]) {
    let mut w = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    // One solid block, like real .cb7 files.
    let files = entries
        .iter()
        .map(|(name, _)| sevenz_rust2::ArchiveEntry::new_file(name))
        .collect();
    let data: Vec<sevenz_rust2::SourceReader<&[u8]>> = entries.iter().map(|(_, d)| (*d).into()).collect();
    w.push_archive_entries(files, data).unwrap();
    w.finish().unwrap();
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, &b| {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg());
        }
        c
    })
}

/// A hand-built, uncompressed ("store" method) RAR 4 file, since no RAR packer is
/// available.
pub fn rar_stored(path: &Path, entries: &[(&str, &[u8])]) {
    fn block(out: &mut Vec<u8>, kind: u8, flags: u16, body: &[u8]) {
        let mut head = vec![kind];
        head.extend(flags.to_le_bytes());
        head.extend((7 + body.len() as u16).to_le_bytes());
        head.extend(body);
        out.extend((crc32(&head) as u16).to_le_bytes());
        out.extend(head);
    }
    let mut out = b"Rar!\x1a\x07\x00".to_vec();
    block(&mut out, 0x73, 0, &[0; 6]);
    for (name, data) in entries {
        let size = (data.len() as u32).to_le_bytes();
        let mut body = Vec::new();
        body.extend(size);
        body.extend(size);
        body.push(2); // Windows
        body.extend(crc32(data).to_le_bytes());
        body.extend(0x5821_0000u32.to_le_bytes()); // date
        body.extend([20, 0x30]); // version, store
        body.extend((name.len() as u16).to_le_bytes());
        body.extend(0x20u32.to_le_bytes());
        body.extend(name.bytes());
        block(&mut out, 0x74, 0x8000, &body);
        out.extend_from_slice(data);
    }
    block(&mut out, 0x7b, 0x4000, &[]);
    std::fs::write(path, out).unwrap();
}
