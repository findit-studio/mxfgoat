//! L3's closed world (design §10.4): an independent prediction of every
//! byte a stage-1 file holds outside the essence payload, typed again from
//! §§3–7 and the expectation. The file must have the model's length and
//! every predicted byte; a failure names the class of the first byte that
//! differs. It builds the header as a list of sets of items and then
//! serialises it, which is not how the writer builds it.

use crate::{
  Expect, Pattern, digest, timecode,
  ul::{self, Ul},
};

/// What a predicted byte is, for a failure's message (design §10.4, L3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
  /// A key: a pack's, the primer's, a set's, an element's, a fill's.
  Key,
  /// A BER length, or a local item's tag and length.
  Length,
  /// A fixed value of §4: a label, a constant, a name, a rate.
  Constant,
  /// An Instance UID, uuid(01, k).
  Uid,
  /// A reference: the UID of the set it names.
  Ref,
  /// ThisGenerationUID, uuid(02, 0).
  Gen,
  /// A UMID.
  Umid,
  /// A Timestamp: `created`.
  Created,
  /// A pack offset, a byte count, a RIP offset, the clip length, the
  /// index's EditUnitByteCount and its delta entries.
  Offset,
  /// A delta entry's PosTableIndex and Slice.
  Selector,
  /// A Duration, ContainerDuration or IndexDuration.
  Count,
  /// The start timecode.
  Timecode,
  /// A fill's value.
  Fill,
  /// The Identification strings and track names.
  String,
}

/// Bytes with each span's class.
#[derive(Default, Clone, Debug)]
pub struct Bytes {
  /// The predicted bytes.
  pub bytes: Vec<u8>,
  spans: Vec<(usize, usize, Class)>,
}

impl Bytes {
  fn put(&mut self, b: &[u8], c: Class) {
    let s = self.bytes.len();
    self.bytes.extend_from_slice(b);
    self.spans.push((s, self.bytes.len(), c));
  }

  fn extend(&mut self, other: &Bytes) {
    let base = self.bytes.len();
    self.bytes.extend_from_slice(&other.bytes);
    self
      .spans
      .extend(other.spans.iter().map(|&(a, b, c)| (a + base, b + base, c)));
  }

  /// The class of byte `i`.
  pub fn class(&self, i: usize) -> Class {
    self
      .spans
      .iter()
      .find(|&&(a, b, _)| a <= i && i < b)
      .map_or(Class::Constant, |s| s.2)
  }

  fn len(&self) -> u64 {
    self.bytes.len() as u64
  }
}

/// A part of the predicted file.
#[derive(Clone, Debug)]
pub enum Part {
  /// Bytes the model predicts.
  Bytes(Bytes),
  /// Essence payload: a picture, a sound element's samples, or the clip.
  Payload(u64),
}

/// The predicted file.
#[derive(Clone, Debug)]
pub struct Prediction {
  /// The parts, in file order, tiling the file.
  pub parts: Vec<Part>,
  /// H, the header partition's length.
  pub header: u64,
  /// The first essence byte.
  pub start: u64,
  /// Z, the footer pack's offset.
  pub footer: u64,
  /// L, the file's length.
  pub len: u64,
  /// The edit unit's bytes as the index states it.
  pub eubc: u64,
}

// ---- the arithmetic of §§5–7, typed again ----

/// C(n), the samples before edit unit n (design §5.1).
pub fn before(rate: (u32, u32), n: u64) -> u64 {
  let (num, den) = (rate.0 as u128, rate.1 as u128);
  ((n as u128 * 48_000 * den + num / 2) / num) as u64
}

/// s(n).
pub fn samples(rate: (u32, u32), n: u64) -> u64 {
  before(rate, n + 1) - before(rate, n)
}

/// Whether s(n) varies with n.
pub fn varies(rate: (u32, u32)) -> bool {
  !(48_000 * rate.1 as u64).is_multiple_of(rate.0 as u64)
}

/// m, the most samples an edit unit carries.
pub fn most(rate: (u32, u32)) -> u64 {
  (48_000 * rate.1 as u64).div_ceil(rate.0 as u64)
}

fn block_align((channels, bits): (u8, u8)) -> u64 {
  channels as u64 * (bits as u64).div_ceil(8)
}

/// The essence element key of `item` (ST 379-2 §10.1).
pub fn element(item: [u8; 4]) -> Ul {
  let mut k = [0u8; 16];
  k[..12].copy_from_slice(&ul::ELEMENT_PREFIX);
  k[12..].copy_from_slice(&item);
  k
}

/// E(spec), design §4.3.
pub fn encoding(e: &Expect<'_>) -> Vec<u8> {
  let mut out = vec![match e.pattern {
    Pattern::Op1a => 1,
    Pattern::Vc3Atom => 2,
    Pattern::SoundAtom => 3,
  }];
  out.extend_from_slice(&e.rate.0.to_be_bytes());
  out.extend_from_slice(&e.rate.1.to_be_bytes());
  out.extend_from_slice(&e.cid.unwrap_or(0).to_be_bytes());
  out.push(e.sound.len() as u8);
  for &(c, b) in e.sound {
    out.extend_from_slice(&[c, b]);
  }
  let start = timecode::count(e.rate, e.start).unwrap_or(u64::MAX) as u32;
  out.extend_from_slice(&start.to_be_bytes());
  out.push(e.start.drop as u8);
  out.extend_from_slice(&[e.colour.0 as u8, e.colour.1 as u8, e.colour.2 as u8]);
  for s in [e.strings.0, e.strings.1, e.strings.2] {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
  }
  out
}

/// uuid(domain, k), design §4.3.
pub fn identity(e: &Expect<'_>, domain: u8, k: u16) -> [u8; 16] {
  let d = digest::sha1(&encoding(e));
  digest::uuid5(
    &ul::NS,
    &[
      b"mxfgoat-id-2",
      &[domain],
      &e.seed,
      &e.created.bytes(),
      &d,
      &k.to_be_bytes(),
    ],
  )
}

/// A basic UMID (ST 330 §6; design §4.3).
pub fn umid(e: &Expect<'_>, material: u16) -> [u8; 32] {
  let tt = match e.pattern {
    Pattern::Op1a => 0x0D,
    Pattern::Vc3Atom => 0x06,
    Pattern::SoundAtom => 0x08,
  };
  let mut u = [0u8; 32];
  u[..12].copy_from_slice(&[
    0x06, 0x0A, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x05, 0x01, 0x01, tt, 0x20,
  ]);
  u[12] = 0x13;
  u[16..].copy_from_slice(&identity(e, 0x03, material));
  u
}

fn utf16(s: &str) -> Vec<u8> {
  s.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

fn rational(r: (u32, u32)) -> Vec<u8> {
  let mut v = r.0.to_be_bytes().to_vec();
  v.extend_from_slice(&r.1.to_be_bytes());
  v
}

fn batch(items: &[&[u8]], size: u32) -> Vec<u8> {
  let mut v = (items.len() as u32).to_be_bytes().to_vec();
  v.extend_from_slice(&size.to_be_bytes());
  for i in items {
    v.extend_from_slice(i);
  }
  v
}

struct Set {
  class: [u8; 2],
  items: Vec<(u16, Vec<u8>, Class)>,
}

impl Set {
  fn new(class: [u8; 2], uid: [u8; 16]) -> Self {
    Self {
      class,
      items: vec![(0x3C0A, uid.to_vec(), Class::Uid)],
    }
  }
  fn add(&mut self, tag: u16, v: impl Into<Vec<u8>>, c: Class) -> &mut Self {
    self.items.push((tag, v.into(), c));
    self
  }
}

fn local_set(key: &Ul, items: &[(u16, Vec<u8>, Class)]) -> Bytes {
  let mut b = Bytes::default();
  let n: usize = items.iter().map(|i| 4 + i.1.len()).sum();
  b.put(key, Class::Key);
  b.put(&[0x83], Class::Length);
  b.put(&(n as u32).to_be_bytes()[1..], Class::Length);
  for (tag, v, c) in items {
    b.put(&tag.to_be_bytes(), Class::Length);
    b.put(&(v.len() as u16).to_be_bytes(), Class::Length);
    b.put(v, *c);
  }
  b
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Track {
  Picture,
  Sound(usize),
  Timecode,
}

/// Predicts the whole file (design §§3–7).
pub fn predict(e: &Expect<'_>) -> Prediction {
  build(e, true)
}

/// Predicts the head (in OP-Atom with the clip's KL) and the tail alone,
/// with no part per edit unit: for files too long to hold, at the limits
/// of §1. The parts are the head, then the tail.
pub fn predict_ends(e: &Expect<'_>) -> Prediction {
  build(e, false)
}

fn build(e: &Expect<'_>, units: bool) -> Prediction {
  let op1a = e.pattern == Pattern::Op1a;
  let t = e.sound.len();
  let one = e.pattern == Pattern::Vc3Atom && e.units == 1;
  let frame = e
    .cid
    .and_then(crate::vc3::lookup)
    .map_or(0, |c| c.frame as u64);
  let ecs: Vec<Ul> = match e.pattern {
    Pattern::Op1a => vec![ul::VC3_FRAME, ul::WAVE_FRAME, ul::MULTIPLE],
    Pattern::Vc3Atom if one => vec![ul::VC3_FRAME],
    Pattern::Vc3Atom => vec![ul::VC3_CLIP],
    Pattern::SoundAtom => vec![ul::WAVE_CLIP],
  };
  let op = if op1a { ul::OP1A } else { ul::OP_ATOM };
  let created = e.created.bytes();
  let n = e.units;
  let tc_rate = e.rate;
  let essence_duration = n;
  let tc_duration = match e.pattern {
    Pattern::SoundAtom => {
      let (num, den) = (e.rate.0 as u128, e.rate.1 as u128);
      (n as u128 * num).div_ceil(48_000 * den) as u64
    }
    _ => n,
  };
  let m = most(e.rate);
  let fills = op1a && varies(e.rate);

  // Element items (ST 379-2 §10.1, ST 2019-4 Table 1, ST 382 Table 1).
  let item = |k: Track| -> [u8; 4] {
    match (e.pattern, k) {
      (Pattern::Op1a, Track::Picture) => [0x15, 0x01, 0x0C, 0x01],
      (_, Track::Picture) if one => [0x15, 0x01, 0x0C, 0x01],
      (_, Track::Picture) => [0x15, 0x01, 0x0D, 0x01],
      (Pattern::Op1a, Track::Sound(i)) => [0x16, t as u8, 0x01, i as u8 + 1],
      _ => [0x16, 0x01, 0x02, 0x01],
    }
  };
  let essence: Vec<Track> = match e.pattern {
    Pattern::Op1a => std::iter::once(Track::Picture)
      .chain((0..t).map(Track::Sound))
      .collect(),
    Pattern::Vc3Atom => vec![Track::Picture],
    Pattern::SoundAtom => vec![Track::Sound(0)],
  };
  let id_of = |k: Track| -> u32 {
    match k {
      Track::Picture => 1,
      Track::Sound(i) if op1a => 2 + i as u32,
      Track::Sound(_) => 1,
      Track::Timecode => essence.len() as u32 + 1,
    }
  };
  let mp_tracks: Vec<Track> = essence.iter().copied().chain([Track::Timecode]).collect();
  let fp_tracks: Vec<Track> = if op1a {
    mp_tracks.clone()
  } else {
    essence.clone()
  };

  // The sets, in §4.1's order; a set's ordinal is its place.
  let uid = |k: usize| identity(e, 0x01, k as u16);
  let k_mp = 4;
  let k_fp = k_mp + 1 + 3 * mp_tracks.len();
  let k_desc = k_fp + 1 + 3 * fp_tracks.len();
  let descriptors = if op1a { 2 + t } else { 1 };
  let k_index = k_desc + descriptors;
  let mp_umid = umid(e, 0);
  let fp_umid = umid(e, 1);

  let mut sets: Vec<Set> = Vec::new();
  let mut preface = Set::new(ul::class::PREFACE, uid(0));
  preface
    .add(0x3B02, created, Class::Created)
    .add(0x3B05, 259u16.to_be_bytes(), Class::Constant)
    .add(0x3B06, batch(&[&uid(1)], 16), Class::Ref)
    .add(0x3B03, uid(2), Class::Ref);
  if !op1a {
    preface.add(0x3B08, uid(k_fp), Class::Ref);
  }
  let ec_refs: Vec<&[u8]> = ecs.iter().map(|u| &u[..]).collect();
  preface
    .add(0x3B09, op, Class::Constant)
    .add(0x3B0A, batch(&ec_refs, 16), Class::Constant)
    .add(0x3B0B, batch(&[], 16), Class::Constant);
  sets.push(preface);

  let mut ident = Set::new(ul::class::IDENTIFICATION, uid(1));
  ident
    .add(0x3C09, identity(e, 0x02, 0), Class::Gen)
    .add(0x3C01, utf16(e.strings.0), Class::String)
    .add(0x3C02, utf16(e.strings.1), Class::String)
    .add(0x3C04, utf16(e.strings.2), Class::String)
    .add(0x3C05, ul::PRODUCT_UID, Class::Constant)
    .add(0x3C06, created, Class::Created);
  sets.push(ident);

  let mut storage = Set::new(ul::class::CONTENT_STORAGE, uid(2));
  storage
    .add(0x1901, batch(&[&uid(k_mp), &uid(k_fp)], 16), Class::Ref)
    .add(0x1902, batch(&[&uid(3)], 16), Class::Ref);
  sets.push(storage);

  let mut ecd = Set::new(ul::class::ECD, uid(3));
  ecd
    .add(0x2701, fp_umid, Class::Umid)
    .add(0x3F06, 2u32.to_be_bytes(), Class::Constant)
    .add(0x3F07, 1u32.to_be_bytes(), Class::Constant);
  sets.push(ecd);

  for (file, k_pkg, tracks) in [(false, k_mp, &mp_tracks), (true, k_fp, &fp_tracks)] {
    let refs: Vec<[u8; 16]> = (0..tracks.len()).map(|j| uid(k_pkg + 1 + 3 * j)).collect();
    let refs: Vec<&[u8]> = refs.iter().map(|r| &r[..]).collect();
    let mut pkg = Set::new(
      if file {
        ul::class::SOURCE
      } else {
        ul::class::MATERIAL
      },
      uid(k_pkg),
    );
    pkg
      .add(0x4401, if file { fp_umid } else { mp_umid }, Class::Umid)
      .add(0x4405, created, Class::Created)
      .add(0x4404, created, Class::Created)
      .add(0x4403, batch(&refs, 16), Class::Ref);
    if file {
      pkg.add(0x4701, uid(k_desc), Class::Ref);
    }
    sets.push(pkg);
    for (j, &k) in tracks.iter().enumerate() {
      let kt = k_pkg + 1 + 3 * j;
      let number: [u8; 4] = match (file, k) {
        (_, Track::Timecode) => 1u32.to_be_bytes(),
        (false, _) => [0; 4],
        (true, k) => item(k),
      };
      let name = match k {
        Track::Picture => "V1".to_string(),
        Track::Sound(i) => format!("A{}", i + 1),
        Track::Timecode => "TC1".to_string(),
      };
      let rate = match (e.pattern, k) {
        (Pattern::SoundAtom, Track::Sound(_)) => (48_000, 1),
        _ => e.rate,
      };
      let mut track = Set::new(ul::class::TRACK, uid(kt));
      track
        .add(0x4801, id_of(k).to_be_bytes(), Class::Constant)
        .add(0x4804, number, Class::Constant)
        .add(0x4802, utf16(&name), Class::String)
        .add(0x4B01, rational(rate), Class::Constant)
        .add(0x4B02, 0u64.to_be_bytes(), Class::Constant)
        .add(0x4803, uid(kt + 1), Class::Ref);
      sets.push(track);
      let dd = match k {
        Track::Picture => ul::DD_PICTURE,
        Track::Sound(_) => ul::DD_SOUND,
        Track::Timecode => ul::DD_TIMECODE,
      };
      let duration = if k == Track::Timecode {
        tc_duration
      } else {
        essence_duration
      };
      let mut seq = Set::new(ul::class::SEQUENCE, uid(kt + 1));
      seq
        .add(0x0201, dd, Class::Constant)
        .add(0x0202, duration.to_be_bytes(), Class::Count)
        .add(0x1001, batch(&[&uid(kt + 2)], 16), Class::Ref);
      sets.push(seq);
      if k == Track::Timecode {
        let start = timecode::count(tc_rate, e.start).unwrap_or(0);
        let mut tc = Set::new(ul::class::TIMECODE, uid(kt + 2));
        tc.add(0x0201, dd, Class::Constant)
          .add(0x0202, duration.to_be_bytes(), Class::Count)
          .add(0x1501, start.to_be_bytes(), Class::Timecode)
          .add(
            0x1502,
            (timecode::base(tc_rate) as u16).to_be_bytes(),
            Class::Timecode,
          )
          .add(0x1503, [e.start.drop as u8], Class::Timecode);
        sets.push(tc);
      } else {
        let (source, source_track) = if file {
          ([0u8; 32], 0u32)
        } else {
          (fp_umid, id_of(k))
        };
        let mut clip = Set::new(ul::class::SOURCE_CLIP, uid(kt + 2));
        clip
          .add(0x0201, dd, Class::Constant)
          .add(0x0202, duration.to_be_bytes(), Class::Count)
          .add(0x1201, 0u64.to_be_bytes(), Class::Constant)
          .add(0x1101, source, Class::Umid)
          .add(0x1102, source_track.to_be_bytes(), Class::Constant);
        sets.push(clip);
      }
    }
  }

  // The descriptors.
  let cdci = |k: usize, sets: &mut Vec<Set>| {
    let Some(c) = e.cid.and_then(crate::vc3::lookup) else {
      return;
    };
    let mut d = Set::new(ul::class::CDCI, uid(k));
    let lines: Vec<[u8; 4]> = c.lines.iter().map(|l| l.to_be_bytes()).collect();
    let lines: Vec<&[u8]> = lines.iter().map(|l| &l[..]).collect();
    d.add(0x3006, 1u32.to_be_bytes(), Class::Constant)
      .add(0x3001, rational(e.rate), Class::Constant)
      .add(0x3002, n.to_be_bytes(), Class::Count)
      .add(0x3004, ecs[0], Class::Constant)
      .add(0x3201, ul::vc3_coding(c.cid), Class::Constant)
      .add(0x320C, [c.layout], Class::Constant)
      .add(0x3203, c.width.to_be_bytes(), Class::Constant)
      .add(0x3202, c.height.to_be_bytes(), Class::Constant)
      .add(0x3205, c.width.to_be_bytes(), Class::Constant)
      .add(0x3204, c.height.to_be_bytes(), Class::Constant)
      .add(0x320E, rational((16, 9)), Class::Constant)
      .add(0x320D, batch(&lines, 4), Class::Constant)
      .add(0x3210, ul::TRANSFER_709, Class::Constant);
    if e.colour.0 {
      d.add(0x3219, ul::PRIMARIES_709, Class::Constant);
    }
    d.add(0x321A, ul::CODING_709, Class::Constant)
      .add(0x3301, c.depth.to_be_bytes(), Class::Constant)
      .add(0x3302, 2u32.to_be_bytes(), Class::Constant);
    if e.colour.2 {
      d.add(0x3303, [0x00], Class::Constant);
    }
    if e.colour.1 {
      // Limited range at depth d: black 16, white 235, range 225 at 8
      // bits, scaled by 2^(d − 8).
      let scale = 1u32 << (c.depth - 8);
      d.add(0x3304, (16 * scale).to_be_bytes(), Class::Constant)
        .add(0x3305, (235 * scale).to_be_bytes(), Class::Constant)
        .add(0x3306, (224 * scale + 1).to_be_bytes(), Class::Constant);
    }
    d.add(0x3308, 1u32.to_be_bytes(), Class::Constant);
    sets.push(d);
  };
  let wave = |k: usize, i: usize, sets: &mut Vec<Set>| {
    let p = e.sound[i];
    let ba = block_align(p) as u32;
    let mut w = Set::new(ul::class::WAVE, uid(k));
    w.add(
      0x3006,
      (if op1a { 2 + i as u32 } else { 1 }).to_be_bytes(),
      Class::Constant,
    )
    .add(
      0x3001,
      rational(if op1a { e.rate } else { (48_000, 1) }),
      Class::Constant,
    )
    .add(0x3002, n.to_be_bytes(), Class::Count)
    .add(
      0x3004,
      if op1a { ul::WAVE_FRAME } else { ul::WAVE_CLIP },
      Class::Constant,
    )
    .add(0x3D03, rational((48_000, 1)), Class::Constant);
    if op1a {
      w.add(0x3D02, [1], Class::Constant);
    }
    w.add(0x3D07, (p.0 as u32).to_be_bytes(), Class::Constant)
      .add(0x3D01, (p.1 as u32).to_be_bytes(), Class::Constant)
      .add(0x3D0A, (ba as u16).to_be_bytes(), Class::Constant)
      .add(0x3D09, (48_000 * ba).to_be_bytes(), Class::Constant);
    if fills {
      w.add(0x3D0B, [0], Class::Constant);
    }
    sets.push(w);
  };
  match e.pattern {
    Pattern::Op1a => {
      let subs: Vec<[u8; 16]> = (0..=t).map(|i| uid(k_desc + 1 + i)).collect();
      let subs: Vec<&[u8]> = subs.iter().map(|s| &s[..]).collect();
      let mut mult = Set::new(ul::class::MULTIPLE, uid(k_desc));
      mult
        .add(0x3001, rational(e.rate), Class::Constant)
        .add(0x3002, n.to_be_bytes(), Class::Count)
        .add(0x3004, ul::MULTIPLE, Class::Constant)
        .add(0x3F01, batch(&subs, 16), Class::Ref);
      sets.push(mult);
      cdci(k_desc + 1, &mut sets);
      for i in 0..t {
        wave(k_desc + 2 + i, i, &mut sets);
      }
    }
    Pattern::Vc3Atom => cdci(k_desc, &mut sets),
    Pattern::SoundAtom => wave(k_desc, 0, &mut sets),
  }
  debug_assert_eq!(sets.len(), k_index);

  // The primer: every tag the sets use, once, ascending, with the reader's
  // own ULs (ST 377-1 Annex H).
  let mut tags: Vec<u16> = sets
    .iter()
    .flat_map(|s| s.items.iter().map(|i| i.0))
    .collect();
  tags.sort_unstable();
  tags.dedup();
  let mut metadata = Bytes::default();
  let mut primer_value = Bytes::default();
  primer_value.put(&(tags.len() as u32).to_be_bytes(), Class::Length);
  primer_value.put(&18u32.to_be_bytes(), Class::Length);
  for tag in &tags {
    primer_value.put(&tag.to_be_bytes(), Class::Constant);
    let (u, _) = crate::tags::row(*tag).expect("a stage-1 tag");
    primer_value.put(&u, Class::Constant);
  }
  metadata.put(&ul::PRIMER, Class::Key);
  metadata.put(&[0x83], Class::Length);
  metadata.put(
    &(primer_value.len() as u32).to_be_bytes()[1..],
    Class::Length,
  );
  metadata.extend(&primer_value);
  for s in &sets {
    let mut key = [0u8; 16];
    key[..13].copy_from_slice(&ul::SET_PREFIX);
    key[13..15].copy_from_slice(&s.class);
    metadata.extend(&local_set(&key, &s.items));
  }

  // Sizes (design §3).
  let pack_len = 20 + 88 + 16 * ecs.len() as u64;
  let header = pack_len + metadata.len();
  let clip_kl = if op1a { 0 } else { 24 };
  let start = header + pack_len + clip_kl;
  let slots: Vec<u64> = e
    .sound
    .iter()
    .map(|&p| 20 + m * block_align(p) + if fills { 17 } else { 0 })
    .collect();
  let (unit, eubc) = match e.pattern {
    Pattern::Op1a => {
      let u = 20 + frame + slots.iter().sum::<u64>();
      (u, u)
    }
    Pattern::Vc3Atom => (frame, if one { 24 + frame } else { frame }),
    Pattern::SoundAtom => {
      let ba = block_align(e.sound[0]);
      (ba, ba)
    }
  };
  let footer = start + n * unit;

  // The index segment (design §6; ST 377-1 Table 26).
  let mut ix: Vec<(u16, Vec<u8>, Class)> = vec![
    (0x3C0A, uid(k_index).to_vec(), Class::Uid),
    (
      0x3F0B,
      rational(if e.pattern == Pattern::SoundAtom {
        (48_000, 1)
      } else {
        e.rate
      }),
      Class::Constant,
    ),
    (0x3F0C, 0u64.to_be_bytes().to_vec(), Class::Constant),
    (0x3F0D, n.to_be_bytes().to_vec(), Class::Count),
    (0x3F05, (eubc as u32).to_be_bytes().to_vec(), Class::Offset),
    (0x3F06, 2u32.to_be_bytes().to_vec(), Class::Constant),
    (0x3F07, 1u32.to_be_bytes().to_vec(), Class::Constant),
  ];
  let mut deltas = Bytes::default();
  if op1a {
    deltas.put(&(1 + t as u32).to_be_bytes(), Class::Offset);
    deltas.put(&6u32.to_be_bytes(), Class::Offset);
    let mut d = 0u64;
    for i in 0..=t {
      deltas.put(&[0, 0], Class::Selector);
      deltas.put(&(d as u32).to_be_bytes(), Class::Offset);
      d += if i == 0 { 20 + frame } else { slots[i - 1] };
    }
  }
  let mut index = local_set(&ul::INDEX, &ix);
  if op1a {
    // 3F09 last, its value with its own classes.
    let total = index.bytes.len() - 20 + 4 + deltas.bytes.len();
    index = Bytes::default();
    ix.push((0x3F09, Vec::new(), Class::Offset));
    index.put(&ul::INDEX, Class::Key);
    index.put(&[0x83], Class::Length);
    index.put(&(total as u32).to_be_bytes()[1..], Class::Length);
    for (tag, v, c) in &ix {
      index.put(&tag.to_be_bytes(), Class::Length);
      let len = if *tag == 0x3F09 {
        deltas.bytes.len()
      } else {
        v.len()
      };
      index.put(&(len as u16).to_be_bytes(), Class::Length);
      if *tag == 0x3F09 {
        index.extend(&deltas);
      } else {
        index.put(v, *c);
      }
    }
  }

  let pack = |kind: u8,
              this: u64,
              previous: u64,
              hbc: u64,
              ibc: u64,
              index_sid: u32,
              body_sid: u32|
   -> Bytes {
    let mut b = Bytes::default();
    let mut key = [0u8; 16];
    key[..13].copy_from_slice(&ul::PACK_PREFIX);
    key[13] = kind;
    key[14] = 0x04;
    b.put(&key, Class::Key);
    b.put(&[0x83], Class::Length);
    b.put(
      &((88 + 16 * ecs.len()) as u32).to_be_bytes()[1..],
      Class::Length,
    );
    b.put(&1u16.to_be_bytes(), Class::Constant);
    b.put(&3u16.to_be_bytes(), Class::Constant);
    b.put(&1u32.to_be_bytes(), Class::Constant);
    b.put(&this.to_be_bytes(), Class::Offset);
    b.put(&previous.to_be_bytes(), Class::Offset);
    b.put(&footer.to_be_bytes(), Class::Offset);
    b.put(&hbc.to_be_bytes(), Class::Offset);
    b.put(&ibc.to_be_bytes(), Class::Offset);
    b.put(&index_sid.to_be_bytes(), Class::Constant);
    b.put(&0u64.to_be_bytes(), Class::Offset);
    b.put(&body_sid.to_be_bytes(), Class::Constant);
    b.put(&op, Class::Constant);
    b.put(&(ecs.len() as u32).to_be_bytes(), Class::Constant);
    b.put(&16u32.to_be_bytes(), Class::Constant);
    for u in &ecs {
      b.put(u, Class::Constant);
    }
    b
  };

  let mut head = pack(0x02, 0, 0, metadata.len(), 0, 0, 0);
  head.extend(&metadata);
  head.extend(&pack(0x03, header, 0, 0, 0, 0, 1));
  let mut parts = Vec::new();
  match e.pattern {
    Pattern::Op1a => {
      parts.push(Part::Bytes(head));
      // The ends alone (`units` false) skip the units: n may be past 2⁴⁰.
      for u in 0..if units { n } else { 0 } {
        let s = samples(e.rate, u);
        let mut kl = Bytes::default();
        kl.put(&element(item(Track::Picture)), Class::Key);
        kl.put(&[0x83], Class::Length);
        kl.put(&(frame as u32).to_be_bytes()[1..], Class::Length);
        parts.push(Part::Bytes(kl));
        parts.push(Part::Payload(frame));
        for (i, &p) in e.sound.iter().enumerate() {
          let ba = block_align(p);
          let mut kl = Bytes::default();
          kl.put(&element(item(Track::Sound(i))), Class::Key);
          kl.put(&[0x83], Class::Length);
          kl.put(&((s * ba) as u32).to_be_bytes()[1..], Class::Length);
          parts.push(Part::Bytes(kl));
          parts.push(Part::Payload(s * ba));
          if fills {
            let mut f = Bytes::default();
            f.put(&ul::FILL, Class::Key);
            if s == m {
              f.put(&[0], Class::Length);
            } else {
              f.put(&[((m - s) * ba) as u8], Class::Length);
              f.put(&vec![0; ((m - s) * ba) as usize], Class::Fill);
            }
            parts.push(Part::Bytes(f));
          }
        }
      }
    }
    _ => {
      let value = n * unit;
      head.put(&element(item(essence[0])), Class::Key);
      head.put(&[0x87], Class::Length);
      head.put(&value.to_be_bytes()[1..], Class::Offset);
      parts.push(Part::Bytes(head));
      if units {
        parts.push(Part::Payload(value));
      }
    }
  }
  let mut tail = pack(0x04, footer, header, 0, index.len(), 2, 0);
  tail.extend(&index);
  tail.put(&ul::RIP, Class::Key);
  tail.put(&[0x83, 0, 0, 40], Class::Length);
  for (sid, at) in [(0u32, 0u64), (1, header), (0, footer)] {
    tail.put(&sid.to_be_bytes(), Class::Constant);
    tail.put(&at.to_be_bytes(), Class::Offset);
  }
  tail.put(&60u32.to_be_bytes(), Class::Offset);
  let len = footer + tail.len();
  parts.push(Part::Bytes(tail));
  Prediction {
    parts,
    header,
    start,
    footer,
    len,
    eubc,
  }
}

/// Compares a file with the prediction: its length and every predicted
/// byte. The error names the first differing byte's offset and class.
pub fn compare(p: &Prediction, file: &[u8]) -> Result<(), String> {
  if file.len() as u64 != p.len {
    return Err(format!(
      "the file is {} bytes; the model predicts {}",
      file.len(),
      p.len
    ));
  }
  let mut at = 0u64;
  for part in &p.parts {
    match part {
      Part::Payload(n) => at += n,
      Part::Bytes(b) => {
        let got = &file[at as usize..at as usize + b.bytes.len()];
        if let Some(i) = got.iter().zip(&b.bytes).position(|(x, y)| x != y) {
          return Err(format!(
            "byte {} ({:?}) holds {:02x}; the model predicts {:02x}",
            at + i as u64,
            b.class(i),
            got[i],
            b.bytes[i]
          ));
        }
        at += b.len();
      }
    }
  }
  Ok(())
}
