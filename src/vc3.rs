//! The VC-3 descriptor's table (§4.4) and the packet check that keeps it
//! true (§4.5).
//!
//! The check sits beside the table it guards: the descriptor states the
//! layout, raster, depth, subsampling, transfer, coding equations and CID
//! for every picture, and these checks, with the frame size, prove that a
//! picture's bytes agree with each of them. It reads borrowed bytes and
//! allocates nothing. It is not a decoder: the payload and the end of
//! frame are not read.

/// One of the ten HD 4:2:2 Compression IDs of ST 2019-1 Table C.1 with a
/// full-width raster (§1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Cid {
  /// 1235: 1920 × 1080, 10 bits.
  C1235,
  /// 1237: 1920 × 1080, 8 bits.
  C1237,
  /// 1238: 1920 × 1080, 8 bits.
  C1238,
  /// 1241: 1920 × 1080 interlaced, 10 bits.
  C1241,
  /// 1242: 1920 × 1080 interlaced, 8 bits.
  C1242,
  /// 1243: 1920 × 1080 interlaced, 8 bits.
  C1243,
  /// 1250: 1280 × 720, 10 bits.
  C1250,
  /// 1251: 1280 × 720, 8 bits.
  C1251,
  /// 1252: 1280 × 720, 8 bits.
  C1252,
  /// 1253: 1920 × 1080, 8 bits.
  C1253,
}

/// A row of §4.4's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
  /// The CID's number.
  pub(crate) number: u32,
  /// Byte 14 of the coding label: the CID less 1234.
  pub(crate) cc: u8,
  /// FrameLayout: 0 full frame, 1 separate fields.
  pub(crate) layout: u8,
  /// Stored and sampled width: SPL.
  pub(crate) width: u32,
  /// Stored and sampled height: ALPF, per field where interlaced.
  pub(crate) height: u32,
  /// VideoLineMap.
  pub(crate) lines: [u32; 2],
  /// Component depth.
  pub(crate) depth: u32,
  /// Coding units a picture.
  pub(crate) units: u32,
  /// F, the bytes of a picture.
  pub(crate) frame: u32,
}

impl Cid {
  /// Every CID stage 1 carries.
  pub const ALL: [Cid; 10] = [
    Cid::C1235,
    Cid::C1237,
    Cid::C1238,
    Cid::C1241,
    Cid::C1242,
    Cid::C1243,
    Cid::C1250,
    Cid::C1251,
    Cid::C1252,
    Cid::C1253,
  ];

  /// The CID of a Compression ID number, where stage 1 carries it.
  pub const fn from_number(number: u32) -> Option<Self> {
    Some(match number {
      1235 => Self::C1235,
      1237 => Self::C1237,
      1238 => Self::C1238,
      1241 => Self::C1241,
      1242 => Self::C1242,
      1243 => Self::C1243,
      1250 => Self::C1250,
      1251 => Self::C1251,
      1252 => Self::C1252,
      1253 => Self::C1253,
      _ => return None,
    })
  }

  /// The Compression ID number.
  pub const fn number(self) -> u32 {
    self.row().number
  }

  /// F: the bytes of one picture, every coding unit of it (ST 2019-1
  /// Table C.1).
  pub const fn frame_size(self) -> u32 {
    self.row().frame
  }

  /// Whether the CID codes each field as a coding unit (1241–1243).
  pub const fn interlaced(self) -> bool {
    self.row().units == 2
  }

  /// The component depth: 8 or 10 bits.
  pub const fn depth(self) -> u32 {
    self.row().depth
  }

  /// The full frame's width and height: 1920 × 1080 or 1280 × 720.
  pub const fn raster(self) -> (u32, u32) {
    let r = self.row();
    (r.width, r.height * r.units)
  }

  pub(crate) const fn row(self) -> Row {
    #[allow(clippy::too_many_arguments)]
    const fn r(
      number: u32,
      layout: u8,
      width: u32,
      height: u32,
      lines: [u32; 2],
      depth: u32,
      units: u32,
      frame: u32,
    ) -> Row {
      Row {
        number,
        cc: (number - 1234) as u8,
        layout,
        width,
        height,
        lines,
        depth,
        units,
        frame,
      }
    }
    match self {
      Self::C1235 => r(1235, 0, 1920, 1080, [42, 0], 10, 1, 917_504),
      Self::C1237 => r(1237, 0, 1920, 1080, [42, 0], 8, 1, 606_208),
      Self::C1238 => r(1238, 0, 1920, 1080, [42, 0], 8, 1, 917_504),
      Self::C1241 => r(1241, 1, 1920, 540, [21, 584], 10, 2, 917_504),
      Self::C1242 => r(1242, 1, 1920, 540, [21, 584], 8, 2, 606_208),
      Self::C1243 => r(1243, 1, 1920, 540, [21, 584], 8, 2, 917_504),
      Self::C1250 => r(1250, 0, 1280, 720, [26, 0], 10, 1, 458_752),
      Self::C1251 => r(1251, 0, 1280, 720, [26, 0], 8, 1, 458_752),
      Self::C1252 => r(1252, 0, 1280, 720, [26, 0], 8, 1, 303_104),
      Self::C1253 => r(1253, 0, 1920, 1080, [42, 0], 8, 1, 188_416),
    }
  }
}

/// A header field of §4.5's table, named in [`Vc3Refusal::Header`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
  /// 0x000–0x004: the header prefix and HVN, `00 00 02 80 01`.
  Prefix,
  /// 0x005 bit 4: VBR, 0.
  Vbr,
  /// 0x005 bits 1–0: FFC, 01 progressive, or 10 then 11 by unit.
  Ffc,
  /// 0x006 bit 5: MACF, 0.
  Macf,
  /// 0x007 bits 2–0: PMA, LLA and ALP, 0.
  Alpha,
  /// 0x018–0x019: ALPF, the CID's active lines.
  Alpf,
  /// 0x01A–0x01B: SPL, 1920 or 1280.
  Spl,
  /// 0x01C and 0x01F–0x020: the pixel aspect ratio fields, 0.
  Par,
  /// 0x01D–0x01E: NAL, as ALPF.
  Nal,
  /// 0x021 bits 7–5: SBD, 001 for 8 bits, 010 for 10.
  Sbd,
  /// 0x022 bit 2: SST, 0 progressive, 1 interlaced.
  Sst,
  /// 0x028–0x02B: the CID.
  Cid,
  /// 0x02C bit 7: FFE, 1 progressive, 0 interlaced.
  Ffe,
  /// 0x02C bits 6–5: SSC, 00 (4:2:2).
  Ssc,
  /// 0x02C bits 2–1: CLV, 00 (BT.709).
  Clv,
  /// 0x02C bit 0: CLF, 0 (YCbCr).
  Clf,
  /// 0x16C–0x16D: Ns, the unit's macroblock scans, ⌈ALPF / 16⌉.
  Ns,
  /// 0x170 + 4i: the scan index, rising from 0 in multiples of 4 inside
  /// the payload.
  ScanIndex,
}

/// Why a picture is refused (§4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Vc3Refusal {
  /// The packet is not exactly F bytes (`FrameSize`, judged first).
  FrameSize {
    /// F for the CID.
    expected: u32,
    /// The packet's length.
    found: usize,
  },
  /// A coding unit's header field differs from what the descriptor states.
  Header {
    /// The coding unit, 0 or 1.
    unit: u8,
    /// The first field that differs, in the table's order.
    field: Field,
  },
  /// An interlaced picture whose bottom field is coded first: its first
  /// unit's FFC is 11 and its second's 10, which no conforming file of
  /// this mapping can carry (§4.5).
  BottomFieldFirst,
}

/// One row of §4.5's table: the field, its offset in the unit, its mask
/// and width.
struct Check {
  field: Field,
  at: usize,
  mask: u64,
  width: usize,
}

const ROWS: [Check; 18] = [
  Check {
    field: Field::Prefix,
    at: 0x000,
    mask: 0xFF_FFFF_FFFF,
    width: 5,
  },
  Check {
    field: Field::Vbr,
    at: 0x005,
    mask: 0x10,
    width: 1,
  },
  Check {
    field: Field::Ffc,
    at: 0x005,
    mask: 0x03,
    width: 1,
  },
  Check {
    field: Field::Macf,
    at: 0x006,
    mask: 0x20,
    width: 1,
  },
  Check {
    field: Field::Alpha,
    at: 0x007,
    mask: 0x07,
    width: 1,
  },
  Check {
    field: Field::Alpf,
    at: 0x018,
    mask: 0xFFFF,
    width: 2,
  },
  Check {
    field: Field::Spl,
    at: 0x01A,
    mask: 0xFFFF,
    width: 2,
  },
  Check {
    field: Field::Par,
    at: 0x01C,
    mask: 0xFF,
    width: 1,
  },
  Check {
    field: Field::Nal,
    at: 0x01D,
    mask: 0xFFFF,
    width: 2,
  },
  Check {
    field: Field::Par,
    at: 0x01F,
    mask: 0xFFFF,
    width: 2,
  },
  Check {
    field: Field::Sbd,
    at: 0x021,
    mask: 0xE0,
    width: 1,
  },
  Check {
    field: Field::Sst,
    at: 0x022,
    mask: 0x04,
    width: 1,
  },
  Check {
    field: Field::Cid,
    at: 0x028,
    mask: 0xFFFF_FFFF,
    width: 4,
  },
  Check {
    field: Field::Ffe,
    at: 0x02C,
    mask: 0x80,
    width: 1,
  },
  Check {
    field: Field::Ssc,
    at: 0x02C,
    mask: 0x60,
    width: 1,
  },
  Check {
    field: Field::Clv,
    at: 0x02C,
    mask: 0x06,
    width: 1,
  },
  Check {
    field: Field::Clf,
    at: 0x02C,
    mask: 0x01,
    width: 1,
  },
  Check {
    field: Field::Ns,
    at: 0x16C,
    mask: 0xFFFF,
    width: 2,
  },
];

/// The first scan index's offset, and the payload's start.
const MSI: usize = 0x170;
const PAYLOAD: usize = 0x280;

fn want(cid: Cid, unit: u8, field: Field) -> u64 {
  let row = cid.row();
  let interlaced = row.units == 2;
  match field {
    // The five bytes 00 00 02 80 01.
    Field::Prefix => 0x0000_0002_8001,
    Field::Vbr | Field::Macf | Field::Alpha | Field::Par | Field::Ssc | Field::Clv | Field::Clf => {
      0
    }
    Field::Ffc if interlaced => 2 + unit as u64,
    Field::Ffc => 1,
    Field::Alpf | Field::Nal => row.height as u64,
    Field::Spl => row.width as u64,
    Field::Sbd if row.depth == 10 => 0x40,
    Field::Sbd => 0x20,
    Field::Sst if interlaced => 0x04,
    Field::Sst => 0,
    Field::Cid => row.number as u64,
    Field::Ffe if interlaced => 0,
    Field::Ffe => 0x80,
    Field::Ns => row.height.div_ceil(16) as u64,
    Field::ScanIndex => 0,
  }
}

fn read(bytes: &[u8], at: usize, width: usize) -> u64 {
  bytes[at..at + width]
    .iter()
    .fold(0u64, |acc, b| (acc << 8) | *b as u64)
}

/// Judges one picture of `cid` on its borrowed bytes: the frame size,
/// then each coding unit's header in §4.5's order, unit 0 first. The
/// first difference is the answer.
pub fn check(cid: Cid, packet: &[u8]) -> Result<(), Vc3Refusal> {
  let row = cid.row();
  if packet.len() != row.frame as usize {
    return Err(Vc3Refusal::FrameSize {
      expected: row.frame,
      found: packet.len(),
    });
  }
  let size = (row.frame / row.units) as usize;
  for unit in 0..row.units as u8 {
    let bytes = &packet[unit as usize * size..(unit as usize + 1) * size];
    for c in &ROWS {
      if read(bytes, c.at, c.width) & c.mask != want(cid, unit, c.field) {
        // §4.5: field 2 coded first, field 1 second.
        if c.field == Field::Ffc
          && row.units == 2
          && packet[c.at] & 0x03 == 0x03
          && packet[size + c.at] & 0x03 == 0x02
        {
          return Err(Vc3Refusal::BottomFieldFirst);
        }
        return Err(Vc3Refusal::Header {
          unit,
          field: c.field,
        });
      }
    }
    let scans = want(cid, unit, Field::Ns) as usize;
    let mut last: Option<u32> = None;
    for i in 0..scans {
      let at = MSI + 4 * i;
      let x = read(bytes, at, 4) as u32;
      let rising = match last {
        None => x == 0,
        Some(l) => x > l,
      };
      if !rising || !x.is_multiple_of(4) || x as usize >= size - PAYLOAD - 4 {
        return Err(Vc3Refusal::Header {
          unit,
          field: Field::ScanIndex,
        });
      }
      last = Some(x);
    }
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A picture whose every unit header holds §4.5's values, with
  /// scan indices evenly spread; its payload is zero.
  pub(crate) fn header_only(cid: Cid) -> std::vec::Vec<u8> {
    let row = cid.row();
    let size = (row.frame / row.units) as usize;
    let mut p = std::vec![0u8; row.frame as usize];
    for unit in 0..row.units as u8 {
      let b = &mut p[unit as usize * size..(unit as usize + 1) * size];
      for c in &ROWS {
        let v = want(cid, unit, c.field);
        let cur = read(b, c.at, c.width) & !c.mask;
        let x = cur | v;
        for k in 0..c.width {
          b[c.at + k] = (x >> (8 * (c.width - 1 - k))) as u8;
        }
      }
      let scans = want(cid, unit, Field::Ns) as usize;
      for i in 0..scans {
        let x = (i as u32) * 1024;
        b[MSI + 4 * i..MSI + 4 * i + 4].copy_from_slice(&x.to_be_bytes());
      }
    }
    p
  }

  #[test]
  fn every_cid_takes_its_own_header() {
    for cid in Cid::ALL {
      let p = header_only(cid);
      assert_eq!(check(cid, &p), Ok(()), "{cid:?}");
      assert_eq!(Cid::from_number(cid.number()), Some(cid));
    }
    assert_eq!(Cid::from_number(1236), None);
  }

  #[test]
  fn frame_size_first() {
    let p = header_only(Cid::C1237);
    assert_eq!(
      check(Cid::C1237, &p[..p.len() - 1]),
      Err(Vc3Refusal::FrameSize {
        expected: 606_208,
        found: 606_207
      })
    );
    // Longer is refused as shorter is: two pictures, or one padded.
    let mut long = p.clone();
    long.push(0);
    assert_eq!(
      check(Cid::C1237, &long),
      Err(Vc3Refusal::FrameSize {
        expected: 606_208,
        found: 606_209
      })
    );
    // A 1242 picture is 1237's size but its unit at F/2 is not a header.
    assert_eq!(
      check(Cid::C1242, &p),
      Err(Vc3Refusal::Header {
        unit: 0,
        field: Field::Ffc
      })
    );
  }

  #[test]
  fn each_field_by_name() {
    let cid = Cid::C1242;
    let size = 303_104;
    let base = header_only(cid);
    let cases: &[(usize, u8, u8, Field)] = &[
      (0x000, 0xFF, 0, Field::Prefix),
      (0x004, 0xFF, 0, Field::Prefix),
      (0x005, 0x10, 0, Field::Vbr),
      (0x006, 0x20, 0, Field::Macf),
      (0x007, 0x01, 0, Field::Alpha),
      (0x019, 0x01, 0, Field::Alpf),
      (0x01B, 0x01, 0, Field::Spl),
      (0x01C, 0x01, 0, Field::Par),
      (0x01E, 0x01, 0, Field::Nal),
      (0x020, 0x01, 0, Field::Par),
      (0x021, 0x80, 0, Field::Sbd),
      (0x022, 0x04, 0, Field::Sst),
      (0x02B, 0x01, 0, Field::Cid),
      (0x02C, 0x80, 0, Field::Ffe),
      (0x02C, 0x20, 0, Field::Ssc),
      (0x02C, 0x02, 0, Field::Clv),
      (0x02C, 0x01, 0, Field::Clf),
      (0x16D, 0x01, 0, Field::Ns),
      (0x174, 0x01, 0, Field::ScanIndex),
      (0x170, 0x04, 0, Field::ScanIndex),
    ];
    for &(at, flip, unit, field) in cases {
      for u in [unit, 1] {
        let mut p = base.clone();
        p[u as usize * size + at] ^= flip;
        assert_eq!(
          check(cid, &p),
          Err(Vc3Refusal::Header { unit: u, field }),
          "{at:#x} {u}"
        );
      }
    }
    // Bits the check does not read change nothing: TCP and its timecode,
    // the reserved byte between, and the index entries past Ns.
    let mut p = base.clone();
    p[0x30] ^= 0x80;
    p[0x31] ^= 0x5A;
    p[0x170 + 4 * 34] ^= 0xFF;
    assert_eq!(check(cid, &p), Ok(()));
  }

  #[test]
  fn field_order() {
    let cid = Cid::C1241;
    let size = 458_752;
    let base = header_only(cid);
    // Bottom first: 11 then 10.
    let mut p = base.clone();
    p[0x05] = (p[0x05] & !3) | 3;
    p[size + 0x05] = (p[size + 0x05] & !3) | 2;
    assert_eq!(check(cid, &p), Err(Vc3Refusal::BottomFieldFirst));
    // 01 in both, 10 in both, 11 in both: the old name.
    for (a, b, unit) in [(1, 1, 0), (2, 2, 1), (3, 3, 0)] {
      let mut p = base.clone();
      p[0x05] = (p[0x05] & !3) | a;
      p[size + 0x05] = (p[size + 0x05] & !3) | b;
      assert_eq!(
        check(cid, &p),
        Err(Vc3Refusal::Header {
          unit,
          field: Field::Ffc
        }),
        "{a} {b}"
      );
    }
  }

  // Codex 180's EqualStride: equal steps between scan offsets are legal.
  #[test]
  fn equal_strides_are_taken() {
    let cid = Cid::C1235;
    let mut p = header_only(cid);
    for i in 0..68 {
      let x = i as u32 * 1144;
      p[MSI + 4 * i..MSI + 4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    assert_eq!(check(cid, &p), Ok(()));
    // The last legal offset, and one past it.
    let size = 917_504usize;
    let last = (size - PAYLOAD - 8) as u32;
    p[MSI + 4 * 67..MSI + 4 * 68].copy_from_slice(&last.to_be_bytes());
    assert_eq!(check(cid, &p), Ok(()));
    let over = (size - PAYLOAD - 4) as u32;
    p[MSI + 4 * 67..MSI + 4 * 68].copy_from_slice(&over.to_be_bytes());
    assert_eq!(
      check(cid, &p),
      Err(Vc3Refusal::Header {
        unit: 0,
        field: Field::ScanIndex
      })
    );
  }
}
