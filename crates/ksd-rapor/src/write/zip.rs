//! A ZIP archive, which is what an `.xlsx` file is.

use std::io::Write;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

/// 1 January 1980, the first day the format knows. The time of the report is
/// in the report.
const DAY: u16 = 1 << 5 | 1;

#[derive(Default)]
pub(super) struct Zip {
    out: Vec<u8>,
    list: Vec<u8>,
    files: u16,
}

impl Zip {
    pub fn add(&mut self, name: &str, text: &str) {
        let mut crc = Crc::new();
        crc.update(text.as_bytes());
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
        // Writing to memory cannot fail.
        let _ = packed.write_all(text.as_bytes());
        let packed = packed.finish().unwrap_or_default();

        let mut head = Vec::new();
        for v in [20u16, 0, 8, 0, DAY] {
            head.extend(v.to_le_bytes());
        }
        for v in [crc.sum(), packed.len() as u32, text.len() as u32] {
            head.extend(v.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        head.extend(0u16.to_le_bytes());

        self.list.extend(b"PK\x01\x02\x14\x00");
        self.list.extend(&head);
        // Comment, disk, two sets of attributes: none of them is used.
        self.list.extend([0; 10]);
        self.list.extend((self.out.len() as u32).to_le_bytes());
        self.list.extend(name.as_bytes());

        self.out.extend(b"PK\x03\x04");
        self.out.extend(&head);
        self.out.extend(name.as_bytes());
        self.out.extend(packed);
        self.files += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        self.out.extend(&self.list);
        self.out.extend(b"PK\x05\x06\0\0\0\0");
        for v in [self.files, self.files] {
            self.out.extend(v.to_le_bytes());
        }
        self.out.extend((self.list.len() as u32).to_le_bytes());
        self.out.extend(at.to_le_bytes());
        self.out.extend([0; 2]);
        self.out
    }
}
