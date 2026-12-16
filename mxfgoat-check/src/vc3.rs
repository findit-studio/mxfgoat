//! The ten VC-3 CIDs of stage 1 (ST 2019-1 Table C.1, ST 2019-4 Tables
//! 3–6; design §4.4) and the header check of design §4.5, typed again for
//! the reader. Used by L3's picture-descriptor clause and L5's headers
//! clause.

/// One CID's row.
#[derive(Clone, Copy, Debug)]
pub struct Cid {
  /// The CID.
  pub cid: u32,
  /// The coding label's byte 14 (ST 2019-4 Table 3).
  pub cc: u8,
  /// FrameLayout: 0 full frame, 1 separate fields.
  pub layout: u8,
  /// Stored and sampled width.
  pub width: u32,
  /// Stored and sampled height: per field where interlaced.
  pub height: u32,
  /// VideoLineMap.
  pub lines: [i32; 2],
  /// Component depth.
  pub depth: u32,
  /// Coding units per picture.
  pub units: u32,
  /// F, the picture's bytes.
  pub frame: u32,
}

/// The table (design §4.4).
pub const CIDS: [Cid; 10] = [
  row(1235, 0x01, 0, 1920, 1080, [42, 0], 10, 1, 917_504),
  row(1237, 0x03, 0, 1920, 1080, [42, 0], 8, 1, 606_208),
  row(1238, 0x04, 0, 1920, 1080, [42, 0], 8, 1, 917_504),
  row(1241, 0x07, 1, 1920, 540, [21, 584], 10, 2, 917_504),
  row(1242, 0x08, 1, 1920, 540, [21, 584], 8, 2, 606_208),
  row(1243, 0x09, 1, 1920, 540, [21, 584], 8, 2, 917_504),
  row(1250, 0x10, 0, 1280, 720, [26, 0], 10, 1, 458_752),
  row(1251, 0x11, 0, 1280, 720, [26, 0], 8, 1, 458_752),
  row(1252, 0x12, 0, 1280, 720, [26, 0], 8, 1, 303_104),
  row(1253, 0x13, 0, 1920, 1080, [42, 0], 8, 1, 188_416),
];

#[allow(clippy::too_many_arguments)]
const fn row(
  cid: u32,
  cc: u8,
  layout: u8,
  width: u32,
  height: u32,
  lines: [i32; 2],
  depth: u32,
  units: u32,
  frame: u32,
) -> Cid {
  Cid {
    cid,
    cc,
    layout,
    width,
    height,
    lines,
    depth,
    units,
    frame,
  }
}

/// The row of a CID.
pub fn lookup(cid: u32) -> Option<Cid> {
  CIDS.iter().copied().find(|c| c.cid == cid)
}

fn be16(b: &[u8], at: usize) -> u32 {
  u32::from_be_bytes([0, 0, b[at], b[at + 1]])
}

/// Design §4.5: every coding unit of a picture of `cid`, judged in order;
/// the error names the unit and the first field that differs.
pub fn check(cid: u32, picture: &[u8]) -> Result<(), String> {
  let c = lookup(cid).ok_or_else(|| format!("CID {cid} is not one of stage 1's ten"))?;
  if picture.len() != c.frame as usize {
    return Err(format!(
      "the picture is {} bytes, CID {cid}'s is {}",
      picture.len(),
      c.frame
    ));
  }
  let size = (c.frame / c.units) as usize;
  let interlaced = c.units == 2;
  for unit in 0..c.units as usize {
    let u = &picture[unit * size..(unit + 1) * size];
    let bad = |field: &str| Err(format!("unit {unit}: {field}"));
    if u[..5] != [0x00, 0x00, 0x02, 0x80, 0x01] {
      return bad("header prefix");
    }
    if u[5] & 0x10 != 0 {
      return bad("VBR");
    }
    let ffc = u[5] & 0x03;
    let want = if !interlaced {
      1
    } else if unit == 0 {
      2
    } else {
      3
    };
    if ffc != want {
      return bad("FFC");
    }
    if u[6] & 0x20 != 0 {
      return bad("MACF");
    }
    if u[7] & 0x07 != 0 {
      return bad("alpha");
    }
    if be16(u, 0x18) != c.height {
      return bad("ALPF");
    }
    if be16(u, 0x1A) != c.width {
      return bad("SPL");
    }
    if u[0x1C] != 0 {
      return bad("PAR");
    }
    if be16(u, 0x1D) != c.height {
      return bad("NAL");
    }
    if u[0x1F] != 0 || u[0x20] != 0 {
      return bad("PAR");
    }
    let sbd = match c.depth {
      8 => 0x20,
      _ => 0x40,
    };
    if u[0x21] & 0xE0 != sbd {
      return bad("SBD");
    }
    if (u[0x22] & 0x04 != 0) != interlaced {
      return bad("SST");
    }
    if u32::from_be_bytes([u[0x28], u[0x29], u[0x2A], u[0x2B]]) != cid {
      return bad("CID");
    }
    if (u[0x2C] & 0x80 != 0) == interlaced {
      return bad("FFE");
    }
    if u[0x2C] & 0x60 != 0 {
      return bad("SSC");
    }
    if u[0x2C] & 0x06 != 0 {
      return bad("CLV");
    }
    if u[0x2C] & 0x01 != 0 {
      return bad("CLF");
    }
    let ns = be16(u, 0x16C);
    if ns != c.height.div_ceil(16) {
      return bad("Ns");
    }
    let mut last = None::<u32>;
    for i in 0..ns as usize {
      let at = 0x170 + 4 * i;
      let v = u32::from_be_bytes([u[at], u[at + 1], u[at + 2], u[at + 3]]);
      let ok = match last {
        None => v == 0,
        Some(p) => v > p && v.is_multiple_of(4) && (v as usize) < size - 0x280 - 4,
      };
      if !ok {
        return bad("scan index");
      }
      last = Some(v);
    }
  }
  Ok(())
}
