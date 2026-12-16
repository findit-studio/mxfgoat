//! What the integration tests share: specs, synthetic essence, and a sink
//! that writes a whole file the way the adapter will (§3.2).

#![allow(dead_code)]

use mxfgoat::{Colour, Finish, Pattern, Pcm, Piece, Rate, Spec, Timecode, Timestamp, Writer, plan};

/// A test's description of a file, owning what `Spec` borrows.
#[derive(Clone, Debug)]
pub struct Desc {
  pub pattern: Pattern,
  pub rate: (u32, u32),
  pub cid: Option<u32>,
  pub tracks: Vec<Pcm>,
  pub start: Timecode,
  pub colour: Colour,
  pub seed: [u8; 16],
  pub created: Timestamp,
  pub strings: (String, String, String),
  pub window: u64,
}

pub const CREATED: Timestamp = Timestamp {
  year: 2026,
  month: 12,
  day: 10,
  hour: 1,
  minute: 2,
  second: 3,
  quarter_ms: 0,
};

impl Desc {
  pub fn new(pattern: Pattern, rate: (u32, u32), cid: Option<u32>, tracks: &[(u8, u8)]) -> Self {
    Self {
      pattern,
      rate,
      cid,
      tracks: tracks.iter().map(|&(c, b)| Pcm::new(c, b)).collect(),
      start: Timecode::default(),
      colour: Colour::default(),
      seed: core::array::from_fn(|i| i as u8),
      created: CREATED,
      strings: ("findit-studio".into(), "mxfgoat".into(), "0.1.0".into()),
      window: 4,
    }
  }

  pub fn spec(&self) -> Spec<'_> {
    Spec {
      pattern: self.pattern,
      rate: Rate::new(self.rate.0, self.rate.1),
      cid: self.cid,
      sound: &self.tracks,
      colour: self.colour,
      start: self.start,
      seed: self.seed,
      created: self.created,
      company: &self.strings.0,
      product: &self.strings.1,
      version: &self.strings.2,
      window: self.window,
    }
  }

  pub fn writer(&self) -> Writer {
    Writer::open(plan(&self.spec()).expect("plan")).expect("open")
  }
}

/// Picture `n` of a CID's frame size: the VC-3 prefix, then
/// (31 k + 17 n) mod 251 rotated by 17 n, the golden generator's bytes.
pub fn synthetic_picture(frame: usize, n: u64, out: &mut Vec<u8>) {
  let r = ((17 * n) % 251) as usize;
  let start = out.len();
  out.extend((0..frame).map(|k| {
    let idx = (k + r) % 251;
    ((31 * idx as u64 + 17 * n) % 251) as u8
  }));
  out[start..start + 5].copy_from_slice(&[0, 0, 2, 0x80, 1]);
}

/// The ramp of image.py: sample x, channel c of content id j is
/// (x (j + 1) + 1009 c) mod (2^(bits − 1) − 1) + 1, little-endian.
pub fn ramp(p: Pcm, j: u64, from: u64, samples: u64, out: &mut Vec<u8>) {
  let bps = p.bits as u64 / 8;
  let m = (1u64 << (p.bits - 1)) - 1;
  for x in from..from + samples {
    for c in 0..p.channels as u64 {
      let v = (x * (j + 1) + 1009 * c) % m + 1;
      out.extend_from_slice(&v.to_le_bytes()[..bps as usize]);
    }
  }
}

/// Picture `n` of `cid` with a header §4.5 takes in every coding unit
/// (every checked field at its required value, scan indices 0, 16, 32, …)
/// and a payload that differs from picture to picture.
pub fn valid_picture(cid: u32, n: u64, out: &mut Vec<u8>) {
  let c = mxfgoat::Cid::from_number(cid).expect("a stage-1 CID");
  let frame = c.frame_size() as usize;
  let units = if c.interlaced() { 2 } else { 1 };
  let size = frame / units;
  let (width, height) = c.raster();
  let height = if c.interlaced() { height / 2 } else { height };
  let start = out.len();
  synthetic_picture(frame, n + 1000, out);
  for u in 0..units {
    let h = &mut out[start + u * size..start + (u + 1) * size];
    h[..0x280].fill(0);
    h[..5].copy_from_slice(&[0, 0, 2, 0x80, 1]);
    h[5] = if units == 1 { 1 } else { 2 + u as u8 };
    h[0x18..0x1A].copy_from_slice(&(height as u16).to_be_bytes());
    h[0x1A..0x1C].copy_from_slice(&(width as u16).to_be_bytes());
    h[0x1D..0x1F].copy_from_slice(&(height as u16).to_be_bytes());
    h[0x21] = if c.depth() == 8 { 0x20 } else { 0x40 };
    h[0x22] = if units == 2 { 0x04 } else { 0 };
    h[0x28..0x2C].copy_from_slice(&cid.to_be_bytes());
    h[0x2C] = if units == 1 { 0x80 } else { 0 };
    let ns = height.div_ceil(16);
    h[0x16C..0x16E].copy_from_slice(&(ns as u16).to_be_bytes());
    for i in 0..ns as usize {
      h[0x170 + 4 * i..0x174 + 4 * i].copy_from_slice(&(16 * i as u32).to_be_bytes());
    }
    // The timecode and user data bytes are payload: vary them too.
    h[0x31] = n as u8;
  }
}

/// Where a session's pictures come from.
pub enum Pictures<'a> {
  /// The golden generator's synthetic pictures.
  Synthetic,
  /// Pictures whose headers pass §4.5.
  Valid,
  /// Real coding units, cycled.
  Real(&'a [u8]),
}

impl Pictures<'_> {
  pub fn picture(&self, cid: u32, n: u64, out: &mut Vec<u8>) {
    let f = mxfgoat::Cid::from_number(cid).unwrap().frame_size() as usize;
    match self {
      Pictures::Synthetic => synthetic_picture(f, n, out),
      Pictures::Valid => valid_picture(cid, n, out),
      Pictures::Real(all) => {
        let count = all.len() / f;
        let k = (n as usize) % count;
        out.extend_from_slice(&all[k * f..(k + 1) * f]);
      }
    }
  }
}

/// Writes a whole file through the core as the adapter will: the head,
/// every package or the clip, then the tail at Z and the two runs. In
/// OP1a, track i's samples end `short[i]` before C(N); the drain pads them
/// with silence. Sound comes from the ramp (or `pcm[i]` where given).
pub fn write_file(
  d: &Desc,
  units: u64,
  short: &[u64],
  pictures: &Pictures<'_>,
  pcm: Option<&[Vec<u8>]>,
) -> (Vec<u8>, Writer) {
  let (file, _, w) = write_session(d, units, short, pictures, pcm);
  (file, w)
}

/// As [`write_file`], also returning what the sink held when finish was
/// called: the open head and, in OP1a, the packages written before the
/// drain (§3.2), w = min(u, minᵢ max{n : C(n) ≤ aᵢ}).
pub fn write_session(
  d: &Desc,
  units: u64,
  short: &[u64],
  pictures: &Pictures<'_>,
  pcm: Option<&[Vec<u8>]>,
) -> (Vec<u8>, Vec<u8>, Writer) {
  let mut w = d.writer();
  let mut file = w.head().to_vec();
  let shape = *w.shape();
  let f = shape.picture_bytes().unwrap_or(0) as usize;
  let cid = d.cid.unwrap_or(0);
  let picture = |n: u64, out: &mut Vec<u8>| {
    if f > 0 {
      pictures.picture(cid, n, out)
    }
  };
  let sound = |i: usize, from: u64, k: u64, out: &mut Vec<u8>| match pcm {
    Some(p) => {
      let ba = d.tracks[i].block_align() as usize;
      out.extend_from_slice(&p[i][from as usize * ba..(from + k) as usize * ba]);
    }
    None => ramp(d.tracks[i], i as u64, from, k, out),
  };
  match d.pattern {
    Pattern::Op1a => {
      let total = shape.samples_before(units) as u64;
      let ends: Vec<u64> = (0..d.tracks.len())
        .map(|i| total - short.get(i).copied().unwrap_or(0))
        .collect();
      let mut supplied = vec![0u32; d.tracks.len()];
      for n in 0..units {
        w.admit_picture().expect("admit");
        let c = shape.samples_before(n) as u64;
        let s = shape.samples_in(n) as u64;
        for (k, end) in supplied.iter_mut().zip(&ends) {
          *k = end.saturating_sub(c).min(s) as u32;
        }
        let pieces = w.unit(&supplied).expect("unit");
        for p in pieces {
          match p {
            Piece::Own(b) => file.extend_from_slice(b),
            Piece::Picture => picture(n, &mut file),
            Piece::Sound { track, samples } => sound(track as usize, c, samples as u64, &mut file),
            Piece::Silence { track, samples } => {
              let ba = d.tracks[track as usize].block_align() as usize;
              file.resize(file.len() + samples as usize * ba, 0);
            }
          }
        }
      }
    }
    Pattern::Vc3Atom => {
      for n in 0..units {
        picture(n, &mut file);
        w.append(f as u64).expect("append");
      }
    }
    Pattern::SoundAtom => {
      sound(0, 0, units, &mut file);
      w.append(units * d.tracks[0].block_align() as u64)
        .expect("append");
    }
  }
  let before = match d.pattern {
    Pattern::Op1a => {
      let total = shape.samples_before(units) as u64;
      let written = (0..d.tracks.len())
        .map(|i| {
          let a = total - short.get(i).copied().unwrap_or(0);
          (0..=units)
            .rev()
            .find(|&n| shape.samples_before(n) as u64 <= a)
            .unwrap_or(0)
        })
        .fold(units, u64::min);
      file[..(shape.head_len() + written * shape.unit_bytes()) as usize].to_vec()
    }
    _ => file.clone(),
  };
  let done = w.finish().expect("finish");
  apply(&mut file, &done);
  (file, before, w)
}

/// The strict reader's expectation of a test's file.
pub fn expect<'a>(d: &'a Desc, sound: &'a [(u8, u8)], units: u64) -> mxfgoat_check::Expect<'a> {
  mxfgoat_check::Expect {
    pattern: match d.pattern {
      Pattern::Op1a => mxfgoat_check::Pattern::Op1a,
      Pattern::Vc3Atom => mxfgoat_check::Pattern::Vc3Atom,
      Pattern::SoundAtom => mxfgoat_check::Pattern::SoundAtom,
    },
    rate: d.rate,
    cid: d.cid,
    sound,
    start: mxfgoat_check::Label {
      hours: d.start.hours,
      minutes: d.start.minutes,
      seconds: d.start.seconds,
      frames: d.start.frames,
      drop: d.start.drop,
    },
    colour: (d.colour.primaries, d.colour.range, d.colour.siting),
    seed: d.seed,
    created: mxfgoat_check::Created {
      year: d.created.year,
      month: d.created.month,
      day: d.created.day,
      hour: d.created.hour,
      minute: d.created.minute,
      second: d.created.second,
      quarter_ms: d.created.quarter_ms,
    },
    strings: (&d.strings.0, &d.strings.1, &d.strings.2),
    units,
  }
}

/// The inputs of a session written by [`write_session`]: its pictures and
/// the ramp, silent past each track's end.
pub struct Given<'a> {
  pub desc: &'a Desc,
  pub pictures: &'a Pictures<'a>,
  pub ends: Vec<u64>,
}

impl mxfgoat_check::Inputs for Given<'_> {
  fn picture(&self, n: u64) -> Vec<u8> {
    let mut v = Vec::new();
    self.pictures.picture(self.desc.cid.unwrap(), n, &mut v);
    v
  }
  fn sound(&self, track: usize, from: u64, count: u64) -> Vec<u8> {
    let p = self.desc.tracks[track];
    let end = self.ends[track];
    let mut v = Vec::new();
    let real = end.saturating_sub(from).min(count);
    ramp(p, track as u64, from, real, &mut v);
    v.resize((count * p.block_align() as u64) as usize, 0);
    v
  }
}

/// The adapter's finish: the tail at Z (the cursor), then run 2 at H and
/// run 1 at 0.
pub fn apply(file: &mut Vec<u8>, done: &Finish<'_>) {
  file.extend_from_slice(done.tail);
  for (at, run) in done.runs {
    let at = at as usize;
    file[at..at + run.len()].copy_from_slice(run);
  }
}

pub fn hex_sha1(bytes: &[u8]) -> String {
  mxfgoat_check::digest::hex(&mxfgoat_check::digest::sha1(bytes))
}
