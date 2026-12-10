// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A writer of zip archives whose files are stored without compression,
//! as `OpenDocument` packages may be (their `mimetype` must be).

/// The CRC-32 of zip (IEEE 802.3, reflected).
fn crc32(data: &[u8]) -> u32 {
    const fn table() -> [u32; 256] {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            #[allow(clippy::cast_possible_truncation)]
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 0 {
                    c >> 1
                } else {
                    0xEDB8_8320 ^ (c >> 1)
                };
                k += 1;
            }
            // `i < 256`: in bounds; const functions cannot use `get_mut`.
            #[allow(clippy::indexing_slicing)]
            {
                table[i] = c;
            }
            i += 1;
        }
        table
    }
    const TABLE: [u32; 256] = table();
    let mut crc = !0u32;
    for &byte in data {
        let index = usize::from((crc as u8) ^ byte);
        crc = TABLE.get(index).copied().unwrap_or(0) ^ (crc >> 8);
    }
    !crc
}

/// A zip archive being written.
pub(super) struct Zip {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
    /// The MS-DOS date and time of the files.
    dos_time: (u16, u16),
}

impl Zip {
    /// An archive whose files have the time `seconds` after the Unix epoch
    /// (UTC; 1980-01-01 if none or earlier, as MS-DOS times start then).
    pub(super) fn new(seconds: Option<i64>) -> Self {
        Zip {
            out: Vec::new(),
            central: Vec::new(),
            count: 0,
            dos_time: dos_time(seconds.unwrap_or(0)),
        }
    }

    /// Adds the file `name` with `data`. Archives of more than 65,535
    /// files or 4 GiB are not supported; further files are dropped.
    pub(super) fn add(&mut self, name: &str, data: &[u8]) {
        let (Ok(size), Ok(offset), Ok(name_len)) = (
            u32::try_from(data.len()),
            u32::try_from(self.out.len()),
            u16::try_from(name.len()),
        ) else {
            return;
        };
        if self.count == u16::MAX {
            return;
        }
        let crc = crc32(data);
        let (dos_date, dos_time) = self.dos_time;
        // The local file header.
        put32(&mut self.out, 0x0403_4b50);
        put16(&mut self.out, 20); // version needed
        put16(&mut self.out, 0x0800); // flags: UTF-8 names
        put16(&mut self.out, 0); // stored
        put16(&mut self.out, dos_time);
        put16(&mut self.out, dos_date);
        put32(&mut self.out, crc);
        put32(&mut self.out, size);
        put32(&mut self.out, size);
        put16(&mut self.out, name_len);
        put16(&mut self.out, 0);
        self.out.extend_from_slice(name.as_bytes());
        self.out.extend_from_slice(data);
        // Its entry of the central directory.
        put32(&mut self.central, 0x0201_4b50);
        put16(&mut self.central, 0x0314); // made by: Unix, 2.0
        put16(&mut self.central, 20);
        put16(&mut self.central, 0x0800);
        put16(&mut self.central, 0);
        put16(&mut self.central, dos_time);
        put16(&mut self.central, dos_date);
        put32(&mut self.central, crc);
        put32(&mut self.central, size);
        put32(&mut self.central, size);
        put16(&mut self.central, name_len);
        put16(&mut self.central, 0); // extra
        put16(&mut self.central, 0); // comment
        put16(&mut self.central, 0); // disk
        put16(&mut self.central, 0); // internal attributes
        put32(&mut self.central, 0o100_644 << 16); // -rw-r--r--
        put32(&mut self.central, offset);
        self.central.extend_from_slice(name.as_bytes());
        self.count += 1;
    }

    /// The archive's bytes.
    pub(super) fn finish(mut self) -> Vec<u8> {
        let offset = u32::try_from(self.out.len()).unwrap_or(u32::MAX);
        let size = u32::try_from(self.central.len()).unwrap_or(u32::MAX);
        self.out.append(&mut self.central);
        put32(&mut self.out, 0x0605_4b50);
        put16(&mut self.out, 0);
        put16(&mut self.out, 0);
        put16(&mut self.out, self.count);
        put16(&mut self.out, self.count);
        put32(&mut self.out, size);
        put32(&mut self.out, offset);
        put16(&mut self.out, 0);
        self.out
    }
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// The MS-DOS date and time of `seconds` after the Unix epoch (UTC).
fn dos_time(seconds: i64) -> (u16, u16) {
    let days = seconds.div_euclid(86_400);
    let secs = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    if !(1980..=2107).contains(&year) {
        return (0x21, 0); // 1980-01-01 00:00
    }
    let date = ((year - 1980) << 9) | (month << 5) | day;
    let time = ((secs / 3600) << 11) | ((secs % 3600 / 60) << 5) | (secs % 60 / 2);
    (
        u16::try_from(date).unwrap_or(0x21),
        u16::try_from(time).unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_of_check_string() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn dates() {
        assert_eq!(dos_time(0), (0x21, 0));
        // 2026-12-10 13:14:16 UTC
        let (date, time) = dos_time(1_796_908_456);
        assert_eq!((date >> 9) + 1980, 2026);
        assert_eq!((date >> 5) & 0xF, 12);
        assert_eq!(date & 0x1F, 10);
        assert_eq!(
            (time >> 11, (time >> 5) & 0x3F, (time & 0x1F) * 2),
            (13, 14, 16)
        );
    }

    #[test]
    fn archives_have_their_files() {
        let mut zip = Zip::new(None);
        zip.add("mimetype", b"application/vnd.oasis.opendocument.text");
        zip.add("a/b.xml", b"<x/>");
        let bytes = zip.finish();
        assert!(bytes.starts_with(b"PK\x03\x04"));
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..77], b"application/vnd.oasis.opendocument.text");
        let end = &bytes[bytes.len() - 22..];
        assert_eq!(&end[..4], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([end[10], end[11]]), 2);
    }
}
