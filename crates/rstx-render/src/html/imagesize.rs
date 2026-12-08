// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The size of a raster image, read from its header as the Python Imaging
//! Library (Pillow) reads it, which docutils' HTML writer asks for images
//! it scales without a width or height: PNG, GIF (the logical screen),
//! JPEG, BMP, WebP, TIFF, the portable anymap formats and ICO (its largest
//! image). Other formats, which Pillow may know, are not identified.

/// The width and height of the image `data`, or `None` if its format is
/// not identified or its header is broken.
pub(crate) fn size(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return png(data);
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Some((u16_le(data, 6)?.into(), u16_le(data, 8)?.into()));
    }
    if data.starts_with(b"\xff\xd8") {
        return jpeg(data);
    }
    if data.starts_with(b"BM") {
        return bmp(data);
    }
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        return webp(data);
    }
    if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        return tiff(data);
    }
    if data.starts_with(b"\0\0\x01\0") {
        return ico(data);
    }
    if data.first() == Some(&b'P') && data.get(1).is_some_and(|b| (b'1'..=b'6').contains(b)) {
        return pnm(data);
    }
    None
}

fn u16_le(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u16_be(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u32_be(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The size of the `IHDR` chunk, which comes first.
fn png(data: &[u8]) -> Option<(u32, u32)> {
    if data.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((u32_be(data, 16)?, u32_be(data, 20)?))
}

/// The size of the first start-of-frame segment.
fn jpeg(data: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        // Fill bytes may come before a marker.
        while data.get(at) == Some(&0xff) && data.get(at + 1) == Some(&0xff) {
            at += 1;
        }
        if data.get(at) != Some(&0xff) {
            return None;
        }
        let marker = *data.get(at + 1)?;
        match marker {
            // Markers without a segment.
            0x01 | 0xd0..=0xd7 => at += 2,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                let height = u16_be(data, at + 5)?;
                let width = u16_be(data, at + 7)?;
                return Some((width.into(), height.into()));
            }
            // The start of scan or the end of the image: no frame.
            0xd9 | 0xda => return None,
            _ => at += 2 + usize::from(u16_be(data, at + 2)?),
        }
    }
}

/// The size in the DIB header: the core header's 16-bit fields, or the
/// later headers' 32-bit ones (a negative height is a top-down image).
fn bmp(data: &[u8]) -> Option<(u32, u32)> {
    let header = u32_le(data, 14)?;
    if header == 12 {
        return Some((u16_le(data, 18)?.into(), u16_le(data, 20)?.into()));
    }
    if header < 40 {
        return None;
    }
    let width = u32_le(data, 18)?;
    let height = i32::from_le_bytes(data.get(22..26)?.try_into().ok()?);
    Some((width, height.unsigned_abs()))
}

/// The size of the first chunk: lossy (`VP8 `), lossless (`VP8L`) or
/// extended (`VP8X`, the canvas).
fn webp(data: &[u8]) -> Option<(u32, u32)> {
    match data.get(12..16)? {
        b"VP8 " => {
            if data.get(23..26)? != b"\x9d\x01\x2a" {
                return None;
            }
            let width = u16_le(data, 26)? & 0x3fff;
            let height = u16_le(data, 28)? & 0x3fff;
            Some((width.into(), height.into()))
        }
        b"VP8L" => {
            if data.get(20) != Some(&0x2f) {
                return None;
            }
            let bits = u32_le(data, 21)?;
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => {
            let u24 = |at: usize| -> Option<u32> {
                let &[a, b, c] = data.get(at..at + 3)? else {
                    return None;
                };
                Some(u32::from(a) | u32::from(b) << 8 | u32::from(c) << 16)
            };
            Some((u24(24)? + 1, u24(27)? + 1))
        }
        _ => None,
    }
}

/// The `ImageWidth` and `ImageLength` tags of the first image file
/// directory.
fn tiff(data: &[u8]) -> Option<(u32, u32)> {
    let little = data.starts_with(b"II");
    let u16_at = |at| {
        if little {
            u16_le(data, at)
        } else {
            u16_be(data, at)
        }
    };
    let u32_at = |at| {
        if little {
            u32_le(data, at)
        } else {
            u32_be(data, at)
        }
    };
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let count = usize::from(u16_at(ifd)?);
    let (mut width, mut height) = (None, None);
    for i in 0..count {
        let entry = ifd + 2 + 12 * i;
        let tag = u16_at(entry)?;
        if tag != 256 && tag != 257 {
            continue;
        }
        let value = match u16_at(entry + 2)? {
            // SHORT
            3 => u32::from(u16_at(entry + 8)?),
            // LONG
            4 => u32_at(entry + 8)?,
            _ => return None,
        };
        if tag == 256 {
            width = Some(value);
        } else {
            height = Some(value);
        }
    }
    Some((width?, height?))
}

/// The size of the largest image of an icon (the last of those of equal
/// area); 0 stands for 256.
fn ico(data: &[u8]) -> Option<(u32, u32)> {
    let count = usize::from(u16_le(data, 4)?);
    let mut best: Option<(u32, u32)> = None;
    for i in 0..count {
        let &[width, height] = data.get(6 + 16 * i..8 + 16 * i)? else {
            return None;
        };
        let dim = |b: u8| if b == 0 { 256 } else { u32::from(b) };
        let size = (dim(width), dim(height));
        if best.is_none_or(|(w, h)| size.0 * size.1 >= w * h) {
            best = Some(size);
        }
    }
    best
}

/// The width and height after the magic number of a portable anymap,
/// separated by whitespace and comments.
fn pnm(data: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    let mut number = || -> Option<u32> {
        loop {
            match data.get(at)? {
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c' => at += 1,
                b'#' => {
                    while !matches!(data.get(at)?, b'\n' | b'\r') {
                        at += 1;
                    }
                }
                _ => break,
            }
        }
        let start = at;
        while data.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        std::str::from_utf8(data.get(start..at)?).ok()?.parse().ok()
    };
    Some((number()?, number()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes Pillow reads from the headers of images it wrote (3 by 2
    /// pixels unless said otherwise).
    #[test]
    fn reads_sizes_as_pillow() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0";
        assert_eq!(size(png), Some((3, 2)));
        assert_eq!(size(b"GIF89a\x03\0\x02\0\xf7\0\0"), Some((3, 2)));
        // JFIF, then a quantization table, then the frame.
        let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\
            \xff\xdb\0\x04\0\0\xff\xc2\0\x11\x08\0\xc8\x01\x2c\x03\x01\x22\0\x02\x11\x01\x03\x11\x01";
        assert_eq!(size(jpeg), Some((300, 200)));
        let bmp = b"BM\x4e\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x03\0\0\0\x02\0\0\0\x01\0\x18\0";
        assert_eq!(size(bmp), Some((3, 2)));
        let top_down = b"BM\x4e\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x03\0\0\0\xfe\xff\xff\xff";
        assert_eq!(size(top_down), Some((3, 2)));
        let lossy = b"RIFF\x24\0\0\0WEBPVP8 \x18\0\0\0\x30\x01\0\x9d\x01\x2a\x03\0\x02\0";
        assert_eq!(size(lossy), Some((3, 2)));
        let lossless = b"RIFF\x20\0\0\0WEBPVP8L\x14\0\0\0\x2f\x02\x40\0\0";
        assert_eq!(size(lossless), Some((3, 2)));
        let extended = b"RIFF\x50\0\0\0WEBPVP8X\x0a\0\0\0\x18\0\0\0\x2b\x01\0\xc7\0\0";
        assert_eq!(size(extended), Some((300, 200)));
        // Little-endian, with the width as SHORT and the height as LONG.
        let tiff = b"II*\0\x08\0\0\0\x02\0\0\x01\x03\0\x01\0\0\0\x03\0\0\0\x01\x01\x04\0\x01\0\0\0\x02\0\0\0";
        assert_eq!(size(tiff), Some((3, 2)));
        let tiff = b"MM\0*\0\0\0\x08\0\x02\x01\0\0\x03\0\0\0\x01\0\x03\0\0\x01\x01\0\x04\0\0\0\x01\0\0\0\x02";
        assert_eq!(size(tiff), Some((3, 2)));
        assert_eq!(size(b"P6\n3 2\n255\n\x01\x02\x03"), Some((3, 2)));
        assert_eq!(size(b"P2\n# comment\n5 7\n255\n"), Some((5, 7)));
        assert_eq!(size(b"P4\n9 4\n\xff"), Some((9, 4)));
        // Two images: 16 by 16, and 0 (256) by 32.
        let ico = b"\0\0\x01\0\x02\0\x10\x10\0\0\x01\0\x20\0\0\0\0\0\0\0\0\0\0\x20\0\0\x01\0\x20\0\0\0\0\0\0\0\0\0";
        assert_eq!(size(ico), Some((256, 32)));
    }

    #[test]
    fn broken_or_unknown_images_have_no_size() {
        for data in [
            &b""[..],
            b"<svg/>",
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0",
            b"\xff\xd8\xff\xda",
            b"\xff\xd8\xff\xe0\xff\xff",
            b"BM\0\0\0\0\0\0\0\0\0\0\0\0\x10\0\0\0",
            b"RIFF\0\0\0\0WEBPVP8 ",
            b"II*\0\xff\xff\xff\xff",
            b"P6\n3",
        ] {
            assert_eq!(size(data), None, "{data:?}");
        }
    }
}
