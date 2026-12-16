//! The file laws (design §10.4): L1 KLV, L2 partitions, L3 sets (with the
//! closed world), L4 labels, L5 essence and index, L6 durations, L7
//! identity, L10 timecode; and L9, finish's rewrites.

use std::collections::{HashMap, HashSet};

use crate::{
  Expect, Failure, Inputs, Law, Pattern, fail,
  klv::{self, Item, Klv},
  model, tags,
  tags::Type,
  timecode,
  ul::{self, Ul, class, dotted, same_but_version},
  vc3,
};

/// What a passing file holds, for the tests' own sums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
  /// H.
  pub header: u64,
  /// The first essence byte.
  pub start: u64,
  /// Z.
  pub footer: u64,
  /// The index's EditUnitByteCount.
  pub eubc: u64,
  /// The index's IndexDuration: N or S.
  pub duration: u64,
  /// The primer's tag count.
  pub tags: usize,
  /// The header metadata's sets.
  pub sets: usize,
}

/// A partition pack as read.
#[derive(Clone, Debug)]
struct Pack {
  at: u64,
  kind: u8,
  status: u8,
  major: u16,
  minor: u16,
  kag: u32,
  this: u64,
  previous: u64,
  footer: u64,
  hbc: u64,
  ibc: u64,
  index_sid: u32,
  body_offset: u64,
  body_sid: u32,
  op: Ul,
  ecs: Vec<Ul>,
  /// The KLVs of its partition, after the pack, as indices.
  first: usize,
  end: usize,
}

/// A header metadata set as read.
#[derive(Clone, Debug)]
pub(crate) struct Set<'f> {
  at: u64,
  class: [u8; 2],
  items: Vec<Item<'f>>,
}

impl<'f> Set<'f> {
  fn get(&self, tag: u16) -> Option<&'f [u8]> {
    self.items.iter().find(|i| i.tag == tag).map(|i| i.value)
  }
  fn item(&self, tag: u16) -> Option<&Item<'f>> {
    self.items.iter().find(|i| i.tag == tag)
  }
  fn uid(&self) -> [u8; 16] {
    self
      .get(0x3C0A)
      .and_then(|v| v.try_into().ok())
      .unwrap_or([0; 16])
  }
  fn u32(&self, tag: u16) -> Option<u32> {
    self
      .get(tag)
      .and_then(|v| v.try_into().ok())
      .map(u32::from_be_bytes)
  }
  fn i64(&self, tag: u16) -> Option<i64> {
    self
      .get(tag)
      .and_then(|v| v.try_into().ok())
      .map(i64::from_be_bytes)
  }
  fn rational(&self, tag: u16) -> Option<(u32, u32)> {
    let v = self.get(tag)?;
    (v.len() == 8).then(|| {
      (
        u32::from_be_bytes(v[..4].try_into().unwrap()),
        u32::from_be_bytes(v[4..].try_into().unwrap()),
      )
    })
  }
  fn refs(&self, tag: u16) -> Vec<[u8; 16]> {
    match self.get(tag) {
      Some(v) if v.len() >= 8 => v[8..]
        .chunks_exact(16)
        .map(|c| c.try_into().unwrap())
        .collect(),
      _ => Vec::new(),
    }
  }
  fn one_ref(&self, tag: u16) -> Option<[u8; 16]> {
    self.get(tag).and_then(|v| v.try_into().ok())
  }
}

/// The file as parsed by L1–L3's walks.
struct Parsed<'f> {
  file: &'f [u8],
  klvs: Vec<Klv>,
  packs: Vec<Pack>,
  primer: Vec<(u16, Ul)>,
  primer_at: Option<usize>,
  sets: Vec<Set<'f>>,
  index: Vec<Set<'f>>,
  essence: Vec<usize>,
  rip: usize,
}

fn u16_at(v: &[u8], at: usize) -> u16 {
  u16::from_be_bytes([v[at], v[at + 1]])
}
fn u32_at(v: &[u8], at: usize) -> u32 {
  u32::from_be_bytes(v[at..at + 4].try_into().unwrap())
}
fn u64_at(v: &[u8], at: usize) -> u64 {
  u64::from_be_bytes(v[at..at + 8].try_into().unwrap())
}

fn is_pack(k: &Ul) -> bool {
  k[..13] == ul::PACK_PREFIX && matches!(k[13], 0x02..=0x04) && k[15] == 0
}
fn is_fill(k: &Ul) -> bool {
  same_but_version(k, &ul::FILL)
}
fn is_set(k: &Ul) -> bool {
  k[..13] == ul::SET_PREFIX && k[15] == 0
}
fn is_element(k: &Ul) -> bool {
  k[..12] == ul::ELEMENT_PREFIX
}
fn is_local(k: &Ul) -> bool {
  k[4] == 0x02 && k[5] == 0x53
}

fn parse(file: &[u8]) -> Result<Parsed<'_>, Failure> {
  let klvs = klv::walk(file).map_err(|w| Failure {
    law: Law::L1,
    what: w,
  })?;
  // L1, local items: every local set's items tile its value.
  for k in &klvs {
    if is_local(&k.key) {
      klv::items(file, k).map_err(|w| Failure {
        law: Law::L1,
        what: w,
      })?;
    }
  }
  let Some(rip) = klvs.iter().rposition(|k| k.key == ul::RIP) else {
    return fail(Law::L2, "no random index pack");
  };
  if rip != klvs.len() - 1 {
    return fail(Law::L2, "the RIP is not the last KLV");
  }
  let mut packs = Vec::new();
  let pack_at: Vec<usize> = (0..klvs.len()).filter(|&i| is_pack(&klvs[i].key)).collect();
  for (j, &i) in pack_at.iter().enumerate() {
    let k = &klvs[i];
    let v = k.value(file);
    if v.len() < 88 {
      return fail(
        Law::L2,
        format!("the pack at {} is {} bytes", k.at, v.len()),
      );
    }
    let count = u32_at(v, 80) as usize;
    let size = u32_at(v, 84);
    if size != 16 || v.len() != 88 + 16 * count {
      return fail(
        Law::L2,
        format!("the pack at {}'s batch does not fill its value", k.at),
      );
    }
    packs.push(Pack {
      at: k.at,
      kind: k.key[13],
      status: k.key[14],
      major: u16_at(v, 0),
      minor: u16_at(v, 2),
      kag: u32_at(v, 4),
      this: u64_at(v, 8),
      previous: u64_at(v, 16),
      footer: u64_at(v, 24),
      hbc: u64_at(v, 32),
      ibc: u64_at(v, 40),
      index_sid: u32_at(v, 48),
      body_offset: u64_at(v, 52),
      body_sid: u32_at(v, 60),
      op: v[64..80].try_into().unwrap(),
      ecs: v[88..]
        .chunks_exact(16)
        .map(|c| c.try_into().unwrap())
        .collect(),
      first: i + 1,
      end: pack_at.get(j + 1).copied().unwrap_or(rip),
    });
  }
  if packs.is_empty() || packs[0].at != 0 {
    return fail(Law::L2, "the file does not start with a partition pack");
  }
  // The header metadata: the header partition's primer and sets.
  let h = &packs[0];
  let mut primer = Vec::new();
  let mut primer_at = None;
  let mut sets = Vec::new();
  let mut index = Vec::new();
  let mut essence = Vec::new();
  for (i, k) in klvs.iter().enumerate() {
    if k.key == ul::PRIMER {
      if primer_at.is_some() {
        return fail(Law::L3, "two primer packs");
      }
      primer_at = Some(i);
      let v = k.value(file);
      if v.len() < 8 || u32_at(v, 4) != 18 || v.len() != 8 + 18 * u32_at(v, 0) as usize {
        return fail(Law::L3, "the primer is not 8 + 18 × count bytes");
      }
      primer = v[8..]
        .chunks_exact(18)
        .map(|c| (u16_at(c, 0), c[2..].try_into().unwrap()))
        .collect();
    } else if k.key == ul::INDEX {
      index.push(Set {
        at: k.at,
        class: [0x10, 0x01],
        items: klv::items(file, k).expect("tiled"),
      });
    } else if is_set(&k.key) {
      if i < h.first || i >= h.end {
        return fail(
          Law::L3,
          format!("a header set at {} outside the header partition", k.at),
        );
      }
      sets.push(Set {
        at: k.at,
        class: [k.key[13], k.key[14]],
        items: klv::items(file, k).expect("tiled"),
      });
    } else if is_element(&k.key) {
      essence.push(i);
    }
  }
  Ok(Parsed {
    file,
    klvs,
    packs,
    primer,
    primer_at,
    sets,
    index,
    essence,
    rip,
  })
}

// ---- L2 ----

fn l2(p: &Parsed<'_>) -> Result<(), Failure> {
  let file = p.file;
  let footer = p.packs.iter().find(|k| k.kind == 0x04);
  let z = footer.map_or(0, |k| k.at);
  let ecd: Vec<&Set<'_>> = p.sets.iter().filter(|s| s.class == class::ECD).collect();
  let mut essence_before: HashMap<u32, u64> = HashMap::new();
  for (j, k) in p.packs.iter().enumerate() {
    let name = format!("the pack at {}", k.at);
    if !(0x01..=0x04).contains(&k.status) {
      return fail(Law::L2, format!("{name} has status {:02x}", k.status));
    }
    if k.kind == 0x04 && !matches!(k.status, 0x02 | 0x04) {
      return fail(
        Law::L2,
        format!("the footer pack has status {:02x}", k.status),
      );
    }
    if (k.major, k.minor, k.kag) != (1, 3, 1) {
      return fail(
        Law::L2,
        format!(
          "{name}: Major, Minor, KAG {}, {}, {}",
          k.major, k.minor, k.kag
        ),
      );
    }
    if k.this != k.at {
      return fail(Law::L2, format!("{name} states ThisPartition {}", k.this));
    }
    let previous = if j == 0 { 0 } else { p.packs[j - 1].at };
    if k.previous != previous {
      return fail(
        Law::L2,
        format!(
          "{name} states PreviousPartition {}, not {previous}",
          k.previous
        ),
      );
    }
    if k.footer != z {
      return fail(
        Law::L2,
        format!(
          "{name} states FooterPartition {}, the footer is at {z}",
          k.footer
        ),
      );
    }
    if matches!(k.status, 0x02 | 0x04) && k.footer == 0 {
      return fail(Law::L2, format!("{name} is closed with FooterPartition 0"));
    }
    // What the partition holds.
    let range = &p.klvs[k.first..k.end];
    let first_ix = range.iter().position(|x| x.key == ul::INDEX);
    let last_ix = range.iter().rposition(|x| x.key == ul::INDEX);
    let first_ess = range.iter().position(|x| is_element(&x.key));
    let has_primer = range.first().is_some_and(|x| x.key == ul::PRIMER);
    let hbc = if has_primer {
      let stop = [first_ix, first_ess]
        .into_iter()
        .flatten()
        .min()
        .map_or_else(|| p.klvs[k.end].at, |i| range[i].at);
      stop - range[0].at
    } else {
      0
    };
    if k.hbc != hbc {
      return fail(
        Law::L2,
        format!("{name} states HeaderByteCount {}, measured {hbc}", k.hbc),
      );
    }
    let ibc = match (first_ix, last_ix) {
      (Some(a), Some(b)) => {
        let mut end = range[b].end();
        if let Some(f) = range.get(b + 1)
          && is_fill(&f.key)
        {
          end = f.end();
        }
        end - range[a].at
      }
      _ => 0,
    };
    if k.ibc != ibc {
      return fail(
        Law::L2,
        format!("{name} states IndexByteCount {}, measured {ibc}", k.ibc),
      );
    }
    if (k.index_sid != 0) != first_ix.is_some() {
      return fail(
        Law::L2,
        format!(
          "{name}: IndexSID {} against its index segments",
          k.index_sid
        ),
      );
    }
    if (k.body_sid != 0) != first_ess.is_some() {
      return fail(
        Law::L2,
        format!("{name}: BodySID {} against its essence", k.body_sid),
      );
    }
    for s in range.iter().filter(|x| x.key == ul::INDEX) {
      let seg = p.index.iter().find(|i| i.at == s.at).expect("parsed");
      let pair = (seg.u32(0x3F06), seg.u32(0x3F07));
      if pair.0 != Some(k.index_sid) {
        return fail(
          Law::L2,
          format!("the index segment at {} states IndexSID {:?}", s.at, pair.0),
        );
      }
      if !ecd.iter().any(|e| (e.u32(0x3F06), e.u32(0x3F07)) == pair) {
        return fail(
          Law::L2,
          format!(
            "the index segment at {}'s SIDs name no EssenceContainerData",
            s.at
          ),
        );
      }
    }
    if k.index_sid != 0 && !ecd.iter().any(|e| e.u32(0x3F06) == Some(k.index_sid)) {
      return fail(
        Law::L2,
        format!("{name}'s IndexSID names no EssenceContainerData"),
      );
    }
    if k.body_sid != 0 && !ecd.iter().any(|e| e.u32(0x3F07) == Some(k.body_sid)) {
      return fail(
        Law::L2,
        format!("{name}'s BodySID names no EssenceContainerData"),
      );
    }
    let before = essence_before.entry(k.body_sid).or_insert(0);
    if k.body_sid != 0 && k.body_offset != *before {
      return fail(
        Law::L2,
        format!(
          "{name} states BodyOffset {}, {before} bytes precede it",
          k.body_offset
        ),
      );
    }
    if k.body_sid != 0 {
      let first = first_ess.map(|i| range[i].at).unwrap_or(0);
      let last = range
        .iter()
        .rposition(|x| is_element(&x.key) || is_fill(&x.key));
      *before += last.map_or(0, |l| range[l].end() - first);
    }
  }
  // The RIP: the packs and their BodySIDs; its length.
  let rip = &p.klvs[p.rip];
  let v = rip.value(file);
  if v.len() < 4 || !(v.len() - 4).is_multiple_of(12) {
    return fail(Law::L2, "the RIP's value is not 12 × entries + 4");
  }
  let entries: Vec<(u32, u64)> = v[..v.len() - 4]
    .chunks_exact(12)
    .map(|c| (u32_at(c, 0), u64_at(c, 4)))
    .collect();
  let want: Vec<(u32, u64)> = p.packs.iter().map(|k| (k.body_sid, k.at)).collect();
  if entries != want {
    return fail(
      Law::L2,
      format!("the RIP lists {entries:?}; the packs are {want:?}"),
    );
  }
  let length = u32_at(v, v.len() - 4) as u64;
  if length != file.len() as u64 - rip.at || length != rip.end() - rip.at {
    return fail(Law::L2, format!("the RIP states its length {length}"));
  }
  // Stage 1: §3's three packs exactly, closed and complete.
  let kinds: Vec<(u8, u8, u32, u32)> = p
    .packs
    .iter()
    .map(|k| (k.kind, k.status, k.index_sid, k.body_sid))
    .collect();
  if kinds != [(0x02, 0x04, 0, 0), (0x03, 0x04, 0, 1), (0x04, 0x04, 2, 0)] {
    return fail(
      Law::L2,
      format!("the packs (kind, status, IndexSID, BodySID) are {kinds:x?}"),
    );
  }
  if ecd.len() != 1 || (ecd[0].u32(0x3F06), ecd[0].u32(0x3F07)) != (Some(2), Some(1)) {
    return fail(Law::L2, "the file has no one EssenceContainerData (2, 1)");
  }
  Ok(())
}

// ---- L3 ----

fn width_ok(t: Type, v: &[u8]) -> bool {
  let array = |size: usize| {
    v.len() >= 8 && {
      let n = u32_at(v, 0) as usize;
      let s = u32_at(v, 4) as usize;
      (n == 0 && v.len() == 8) || (s == size && v.len() == 8 + n * size)
    }
  };
  match t {
    Type::Uuid | Type::Ul | Type::Ref | Type::WeakRef => v.len() == 16,
    Type::Umid => v.len() == 32,
    Type::Timestamp | Type::Position | Type::Length | Type::Rational => v.len() == 8,
    Type::U32 => v.len() == 4,
    Type::U16 => v.len() == 2,
    Type::U8 | Type::Bool => v.len() == 1,
    Type::RefArray | Type::RefBatch | Type::UlBatch => array(16),
    Type::I32Array => array(4),
    Type::Utf16 => v.len().is_multiple_of(2),
  }
}

fn index_width(tag: u16, v: &[u8]) -> bool {
  match tag {
    0x3C0A => v.len() == 16,
    0x3F0B..=0x3F0D => v.len() == 8,
    0x3F05..=0x3F07 => v.len() == 4,
    0x3F08 | 0x3F0E => v.len() == 1,
    0x3F09 => v.len() >= 8 && u32_at(v, 4) == 6 && v.len() == 8 + 6 * u32_at(v, 0) as usize,
    _ => false,
  }
}

fn utf16(s: &str) -> Vec<u8> {
  s.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

/// A strong reference: the class that holds it, its tag, the classes it
/// may name.
type Strong = ([u8; 2], u16, &'static [[u8; 2]]);

/// The strong references of §4.1.
const STRONG: &[Strong] = &[
  (class::PREFACE, 0x3B06, &[class::IDENTIFICATION]),
  (class::PREFACE, 0x3B03, &[class::CONTENT_STORAGE]),
  (
    class::CONTENT_STORAGE,
    0x1901,
    &[class::MATERIAL, class::SOURCE],
  ),
  (class::CONTENT_STORAGE, 0x1902, &[class::ECD]),
  (class::MATERIAL, 0x4403, &[class::TRACK]),
  (class::SOURCE, 0x4403, &[class::TRACK]),
  (
    class::SOURCE,
    0x4701,
    &[class::MULTIPLE, class::CDCI, class::WAVE],
  ),
  (class::TRACK, 0x4803, &[class::SEQUENCE]),
  (
    class::SEQUENCE,
    0x1001,
    &[class::SOURCE_CLIP, class::TIMECODE],
  ),
  (class::MULTIPLE, 0x3F01, &[class::CDCI, class::WAVE]),
];

/// The package structure, resolved by reference.
struct Packages<'a, 'f> {
  preface: &'a Set<'f>,
  material: &'a Set<'f>,
  file: &'a Set<'f>,
  /// Each package's tracks in 4403 order: (track, sequence, component).
  mp: Vec<(&'a Set<'f>, &'a Set<'f>, &'a Set<'f>)>,
  fp: Vec<(&'a Set<'f>, &'a Set<'f>, &'a Set<'f>)>,
  descriptor: &'a Set<'f>,
  /// The essence descriptors: the descriptor, or the Multiple's 3F01.
  essence: Vec<&'a Set<'f>>,
}

fn resolve<'a, 'f>(p: &'a Parsed<'f>) -> Result<Packages<'a, 'f>, Failure> {
  let by: HashMap<[u8; 16], &Set<'f>> = p.sets.iter().map(|s| (s.uid(), s)).collect();
  let get = |r: &[u8; 16], want: &[[u8; 2]], what: &str| -> Result<&'a Set<'f>, Failure> {
    match by.get(r) {
      Some(s) if want.contains(&s.class) => Ok(*s),
      Some(s) => fail(
        Law::L3,
        format!("{what} names a set of class {:02x?}", s.class),
      ),
      None => fail(Law::L3, format!("{what} names no set")),
    }
  };
  let prefaces: Vec<&Set<'f>> = p
    .sets
    .iter()
    .filter(|s| s.class == class::PREFACE)
    .collect();
  if prefaces.len() != 1 {
    return fail(Law::L3, format!("{} Prefaces", prefaces.len()));
  }
  let preface = prefaces[0];
  let storage = get(
    &preface.one_ref(0x3B03).unwrap_or_default(),
    &[class::CONTENT_STORAGE],
    "3B03",
  )?;
  let pkgs = storage.refs(0x1901);
  let material: Vec<&Set<'f>> = pkgs
    .iter()
    .filter_map(|r| by.get(r).copied())
    .filter(|s| s.class == class::MATERIAL)
    .collect();
  let file: Vec<&Set<'f>> = pkgs
    .iter()
    .filter_map(|r| by.get(r).copied())
    .filter(|s| s.class == class::SOURCE)
    .collect();
  if material.len() != 1 || file.len() != 1 {
    return fail(
      Law::L3,
      "ContentStorage names no one Material and one File Package",
    );
  }
  let tracks = |pkg: &'a Set<'f>| -> Result<Vec<(&'a Set<'f>, &'a Set<'f>, &'a Set<'f>)>, Failure> {
    pkg
      .refs(0x4403)
      .iter()
      .map(|r| {
        let t = get(r, &[class::TRACK], "4403")?;
        let s = get(
          &t.one_ref(0x4803).unwrap_or_default(),
          &[class::SEQUENCE],
          "4803",
        )?;
        let comps = s.refs(0x1001);
        if comps.len() != 1 {
          return fail(
            Law::L3,
            format!("the Sequence at {} has {} components", s.at, comps.len()),
          );
        }
        let c = get(&comps[0], &[class::SOURCE_CLIP, class::TIMECODE], "1001")?;
        Ok((t, s, c))
      })
      .collect()
  };
  let mp = tracks(material[0])?;
  let fp = tracks(file[0])?;
  let descriptor = get(
    &file[0].one_ref(0x4701).unwrap_or_default(),
    &[class::MULTIPLE, class::CDCI, class::WAVE],
    "4701",
  )?;
  let essence = if descriptor.class == class::MULTIPLE {
    descriptor
      .refs(0x3F01)
      .iter()
      .map(|r| get(r, &[class::CDCI, class::WAVE], "3F01"))
      .collect::<Result<_, _>>()?
  } else {
    vec![descriptor]
  };
  Ok(Packages {
    preface,
    material: material[0],
    file: file[0],
    mp,
    fp,
    descriptor,
    essence,
  })
}

fn l3(p: &Parsed<'_>, e: &Expect<'_>, first_picture: Option<&[u8]>) -> Result<(), Failure> {
  // The primer: ascending, each tag once, each UL the standard's.
  let Some(pi) = p.primer_at else {
    return fail(Law::L3, "no primer");
  };
  if pi != p.packs[0].first {
    return fail(Law::L3, "the primer does not follow the header pack");
  }
  for w in p.primer.windows(2) {
    if w[0].0 >= w[1].0 {
      return fail(
        Law::L3,
        format!("primer tags {:04X}, {:04X} not ascending", w[0].0, w[1].0),
      );
    }
  }
  for (tag, u) in &p.primer {
    match tags::row(*tag) {
      Some((want, _)) if want == *u => {}
      Some((want, _)) => {
        return fail(
          Law::L3,
          format!(
            "primer tag {tag:04X} maps {}, the standard {}",
            dotted(u),
            dotted(&want)
          ),
        );
      }
      None => {
        return fail(
          Law::L3,
          format!("primer tag {tag:04X} is not a stage-1 tag"),
        );
      }
    }
  }
  // Header content: every KLV of the header metadata is the primer, a fill
  // or a set.
  let h = &p.packs[0];
  for k in &p.klvs[h.first..h.end] {
    if !(k.key == ul::PRIMER || is_fill(&k.key) || is_set(&k.key)) {
      return fail(
        Law::L3,
        format!(
          "the header metadata holds a KLV of key {} at {}",
          dotted(&k.key),
          k.at
        ),
      );
    }
  }
  // Each set: 3C0A, no tag twice, each item at its type's width, each tag
  // in the primer; the primer lists no tag the sets do not use.
  let mut used = HashSet::new();
  let known = [
    class::PREFACE,
    class::IDENTIFICATION,
    class::CONTENT_STORAGE,
    class::ECD,
    class::MATERIAL,
    class::SOURCE,
    class::TRACK,
    class::SEQUENCE,
    class::SOURCE_CLIP,
    class::TIMECODE,
    class::MULTIPLE,
    class::CDCI,
    class::WAVE,
  ];
  for s in &p.sets {
    if !known.contains(&s.class) {
      return fail(
        Law::L3,
        format!("the set at {} is of class {:02x?}", s.at, s.class),
      );
    }
    if s.get(0x3C0A).is_none_or(|v| v.len() != 16) {
      return fail(Law::L3, format!("the set at {} has no 3C0A", s.at));
    }
    let mut seen = HashSet::new();
    for i in &s.items {
      if !seen.insert(i.tag) {
        return fail(
          Law::L3,
          format!("tag {:04X} twice in the set at {}", i.tag, s.at),
        );
      }
      let Some((_, t)) = tags::row(i.tag) else {
        return fail(
          Law::L3,
          format!("the set at {} uses tag {:04X}", s.at, i.tag),
        );
      };
      if !width_ok(t, i.value) {
        return fail(
          Law::L3,
          format!(
            "item {:04X} at {} is {} bytes, not a {t:?}",
            i.tag,
            i.at,
            i.value.len()
          ),
        );
      }
      if !p.primer.iter().any(|x| x.0 == i.tag) {
        return fail(Law::L3, format!("tag {:04X} is not in the primer", i.tag));
      }
      used.insert(i.tag);
    }
  }
  for (tag, _) in &p.primer {
    if !used.contains(tag) {
      return fail(
        Law::L3,
        format!("the primer lists {tag:04X}, which no set uses"),
      );
    }
  }
  for s in &p.index {
    for i in &s.items {
      if !index_width(i.tag, i.value) {
        return fail(
          Law::L3,
          format!(
            "index item {:04X} at {} is {} bytes",
            i.tag,
            i.at,
            i.value.len()
          ),
        );
      }
    }
  }
  // References: each strong reference to one set of its class; each set
  // but the Preface referenced exactly once; all reached from the Preface.
  let by: HashMap<[u8; 16], &Set<'_>> = p.sets.iter().map(|s| (s.uid(), s)).collect();
  if by.len() != p.sets.len() {
    return fail(Law::L3, "two sets share an Instance UID");
  }
  let mut referenced: HashMap<[u8; 16], u32> = HashMap::new();
  for s in &p.sets {
    for (cls, tag, want) in STRONG {
      if s.class != *cls {
        continue;
      }
      let refs = match tags::row(*tag).map(|r| r.1) {
        Some(Type::Ref) => s.one_ref(*tag).into_iter().collect(),
        _ => s.refs(*tag),
      };
      if s.get(*tag).is_none() {
        return fail(Law::L3, format!("the set at {} lacks {tag:04X}", s.at));
      }
      for r in refs {
        match by.get(&r) {
          Some(t) if want.contains(&t.class) => *referenced.entry(r).or_default() += 1,
          Some(t) => {
            return fail(
              Law::L3,
              format!("{tag:04X} at {} names class {:02x?}", s.at, t.class),
            );
          }
          None => return fail(Law::L3, format!("{tag:04X} at {} names no set", s.at)),
        }
      }
    }
  }
  for s in &p.sets {
    let n = referenced.get(&s.uid()).copied().unwrap_or(0);
    let want = u32::from(s.class != class::PREFACE);
    if n != want {
      return fail(
        Law::L3,
        format!("the set at {} is strongly referenced {n} times", s.at),
      );
    }
  }
  let k = resolve(p)?;
  // Weak and package references.
  let fp_uid = k.file.uid();
  let fp_umid = k.file.get(0x4401).unwrap_or_default();
  if let Some(r) = k.preface.one_ref(0x3B08)
    && r != fp_uid
  {
    return fail(Law::L3, "3B08 does not name the File Package");
  }
  let ecd = p.sets.iter().find(|s| s.class == class::ECD).expect("L2");
  if ecd.get(0x2701) != Some(fp_umid) {
    return fail(Law::L3, "2701 is not the File Package's UMID");
  }
  let fp_ids: Vec<u32> = k.fp.iter().map(|t| t.0.u32(0x4801).unwrap_or(0)).collect();
  for d in &k.essence {
    if !d.u32(0x3006).is_some_and(|id| fp_ids.contains(&id)) {
      return fail(
        Law::L3,
        format!(
          "the descriptor at {}'s 3006 names no File Package track",
          d.at
        ),
      );
    }
  }
  for (t, _, c) in &k.mp {
    if c.class == class::SOURCE_CLIP {
      let id = t.u32(0x4801);
      if c.get(0x1101) != Some(fp_umid) || c.u32(0x1102) != id || !fp_ids.contains(&id.unwrap_or(0))
      {
        return fail(
          Law::L3,
          format!(
            "the Material Package SourceClip at {} names no File Package track of its ID",
            c.at
          ),
        );
      }
    }
  }
  for (_, _, c) in &k.fp {
    if c.class == class::SOURCE_CLIP
      && (c.get(0x1101) != Some(&[0u8; 32][..]) || c.u32(0x1102) != Some(0))
    {
      return fail(
        Law::L3,
        format!("the File Package SourceClip at {} is not top-level", c.at),
      );
    }
  }
  // Constants.
  let constant = |ok: bool, what: &str| {
    if ok {
      Ok(())
    } else {
      fail(Law::L3, format!("constant: {what}"))
    }
  };
  for s in &p.sets {
    if s.class == class::TRACK {
      constant(s.i64(0x4B02) == Some(0), "Origin 4B02 = 0")?;
    }
    if s.class == class::SOURCE_CLIP {
      constant(s.i64(0x1201) == Some(0), "StartPosition 1201 = 0")?;
    }
  }
  constant(
    k.preface.get(0x3B05) == Some(&[0x01, 0x03][..]),
    "3B05 = 259",
  )?;
  constant(
    k.preface.get(0x3B0B) == Some(&[0, 0, 0, 0, 0, 0, 0, 16][..]),
    "3B0B empty",
  )?;
  let ident = p
    .sets
    .iter()
    .find(|s| s.class == class::IDENTIFICATION)
    .expect("referenced");
  constant(
    ident.get(0x3C05) == Some(&ul::PRODUCT_UID[..]),
    "ProductUID",
  )?;
  // Track IDs and TrackNumbers.
  let essence_count = if e.pattern == Pattern::Op1a {
    1 + e.sound.len()
  } else {
    1
  };
  for (pkg, tracks) in [("Material", &k.mp), ("File", &k.fp)] {
    for (j, (t, s, _)) in tracks.iter().enumerate() {
      let dd: Ul = s
        .get(0x0201)
        .and_then(|v| v.try_into().ok())
        .unwrap_or_default();
      let id = t.u32(0x4801).unwrap_or(0);
      if dd == ul::DD_TIMECODE {
        constant(
          id == essence_count as u32 + 1,
          &format!("{pkg} timecode track ID {id}"),
        )?;
        constant(
          t.u32(0x4804) == Some(1),
          &format!("{pkg} timecode TrackNumber 1"),
        )?;
      } else {
        constant(
          id == j as u32 + 1,
          &format!("{pkg} essence track ID {id} at place {j}"),
        )?;
        if pkg == "Material" {
          constant(t.u32(0x4804) == Some(0), "Material essence TrackNumber 0")?;
        }
      }
    }
  }
  for d in &k.essence {
    if d.class == class::CDCI {
      constant(d.rational(0x320E) == Some((16, 9)), "320E = 16/9")?;
      constant(d.get(0x3210) == Some(&ul::TRANSFER_709[..]), "3210 BT.709")?;
      constant(d.get(0x321A) == Some(&ul::CODING_709[..]), "321A BT.709")?;
      constant(d.u32(0x3308) == Some(1), "3308 = 1")?;
      constant(d.u32(0x3302) == Some(2), "3302 = 2")?;
    } else {
      let op1a = e.pattern == Pattern::Op1a;
      constant(d.get(0x3D02).is_some() == op1a, "3D02 in OP1a alone")?;
      if op1a {
        constant(d.get(0x3D02) == Some(&[1][..]), "3D02 = 1")?;
      }
      let varies = op1a && model::varies(e.rate);
      constant(
        d.get(0x3D0B).is_some() == varies,
        "3D0B where s(n) varies alone",
      )?;
      if varies {
        constant(d.get(0x3D0B) == Some(&[0][..]), "3D0B = 0")?;
      }
    }
  }
  for s in &p.index {
    constant(s.i64(0x3F0C) == Some(0), "IndexStartPosition 3F0C = 0")?;
  }
  // Routing: element keys in wire order against the File Package's
  // TrackNumbers and the descriptors' links.
  let keys: Vec<Ul> = wire_keys(p);
  let mut seen = HashSet::new();
  for key in &keys {
    if !seen.insert(*key) {
      return fail(
        Law::L3,
        format!("element key {} twice in an edit unit", dotted(key)),
      );
    }
  }
  let numbers: Vec<[u8; 4]> = k
    .fp
    .iter()
    .filter(|(_, s, _)| s.get(0x0201) != Some(&ul::DD_TIMECODE[..]))
    .map(|(t, _, _)| {
      t.get(0x4804)
        .and_then(|v| v.try_into().ok())
        .unwrap_or_default()
    })
    .collect();
  let mut distinct = numbers.clone();
  distinct.sort_unstable();
  distinct.dedup();
  if distinct.len() != numbers.len() {
    return fail(
      Law::L3,
      "two File Package essence tracks share a TrackNumber",
    );
  }
  for (kind, dd, desc_class) in [
    (0x15u8, ul::DD_PICTURE, class::CDCI),
    (0x16u8, ul::DD_SOUND, class::WAVE),
  ] {
    let wire: Vec<&Ul> = keys.iter().filter(|k| k[12] == kind).collect();
    let mp: Vec<_> = k
      .mp
      .iter()
      .filter(|(_, s, _)| s.get(0x0201) == Some(&dd[..]))
      .collect();
    let descs: Vec<&&Set<'_>> = k.essence.iter().filter(|d| d.class == desc_class).collect();
    if mp.len() != wire.len() || descs.len() != wire.len() {
      return fail(
        Law::L3,
        format!(
          "routing: {} elements of item {kind:02x}, {} tracks, {} descriptors",
          wire.len(),
          mp.len(),
          descs.len()
        ),
      );
    }
    let fp_by_id = |id: Option<u32>| {
      k.fp
        .iter()
        .find(|(t, _, _)| t.u32(0x4801) == id && id.is_some())
        .map(|(t, _, _)| t.get(0x4804).unwrap_or_default())
    };
    for (i, key) in wire.iter().enumerate() {
      let (_, _, c) = mp[i];
      if fp_by_id(c.u32(0x1102)) != Some(&key[12..]) {
        return fail(
          Law::L3,
          format!(
            "routing: the Material Package's track {i} of item {kind:02x} does not lead to element {}",
            dotted(&key[..])
          ),
        );
      }
      if fp_by_id(descs[i].u32(0x3006)) != Some(&key[12..]) {
        return fail(
          Law::L3,
          format!(
            "routing: descriptor {i} of item {kind:02x} does not link element {}",
            dotted(&key[..])
          ),
        );
      }
    }
  }
  // The picture descriptor against the first picture's own header.
  if let Some(d) = k.essence.iter().find(|d| d.class == class::CDCI) {
    let Some(pic) = first_picture else {
      return fail(Law::L3, "a CDCI and no picture");
    };
    if pic.len() < 0x30 {
      return fail(Law::L3, "the first picture is shorter than a VC-3 header");
    }
    let cid = u32_at(pic, 0x28);
    let Some(row) = vc3::lookup(cid) else {
      return fail(
        Law::L3,
        format!("the first picture's CID {cid} is not one of the ten"),
      );
    };
    let spl = u16_at(pic, 0x1A) as u32;
    let alpf = u16_at(pic, 0x18) as u32;
    let field = pic[5] & 0x02 != 0;
    let depth = match pic[0x21] >> 5 {
      1 => 8,
      2 => 10,
      x => x as u32 * 100,
    };
    let pd = |ok: bool, what: &str| {
      if ok {
        Ok(())
      } else {
        fail(Law::L3, format!("picture descriptor: {what}"))
      }
    };
    pd(
      d.get(0x3201) == Some(&ul::vc3_coding(cid)[..]),
      "3201 against the CID",
    )?;
    pd(
      d.u32(0x3203) == Some(spl) && d.u32(0x3205) == Some(spl),
      "3203, 3205 against SPL",
    )?;
    pd(
      d.u32(0x3202) == Some(alpf) && d.u32(0x3204) == Some(alpf),
      "3202, 3204 against ALPF",
    )?;
    pd(
      d.get(0x320C) == Some(&[field as u8][..]),
      "320C against the field coding",
    )?;
    let mut lines = vec![0, 0, 0, 2, 0, 0, 0, 4];
    for l in row.lines {
      lines.extend_from_slice(&l.to_be_bytes());
    }
    pd(
      d.get(0x320D) == Some(&lines[..]),
      "320D the raster's line map",
    )?;
    pd(d.u32(0x3301) == Some(depth), "3301 against SBD")?;
    let range = [d.u32(0x3304), d.u32(0x3305), d.u32(0x3306)];
    if range.iter().any(Option::is_some) {
      let s = 1u32 << (depth - 8);
      pd(
        range == [Some(16 * s), Some(235 * s), Some(224 * s + 1)],
        "3304–3306 limited range at the depth",
      )?;
    }
    if let Some(v) = d.get(0x3303) {
      pd(v == [0x00], "3303 = 00h")?;
    }
    // Against the Spec: written exactly where declared.
    pd(
      d.get(0x3219).is_some() == e.colour.0,
      "3219 written as declared",
    )?;
    if let Some(v) = d.get(0x3219) {
      pd(v == ul::PRIMARIES_709, "3219 BT.709")?;
    }
    pd(
      range.iter().all(Option::is_some) == e.colour.1
        && range.iter().any(Option::is_some) == e.colour.1,
      "3304–3306 written as declared",
    )?;
    pd(
      d.get(0x3303).is_some() == e.colour.2,
      "3303 written as declared",
    )?;
    pd(Some(cid) == e.cid, "the CID the test gave")?;
  }
  // Strings.
  let st = |ok: bool, what: &str| {
    if ok {
      Ok(())
    } else {
      fail(Law::L3, format!("strings: {what}"))
    }
  };
  st(ident.get(0x3C01) == Some(&utf16(e.strings.0)[..]), "3C01")?;
  st(ident.get(0x3C02) == Some(&utf16(e.strings.1)[..]), "3C02")?;
  st(ident.get(0x3C04) == Some(&utf16(e.strings.2)[..]), "3C04")?;
  for tracks in [&k.mp, &k.fp] {
    let mut a = 0;
    for (t, s, _) in tracks.iter() {
      let dd = s.get(0x0201).unwrap_or_default();
      let name = if dd == ul::DD_PICTURE {
        "V1".to_string()
      } else if dd == ul::DD_SOUND {
        a += 1;
        format!("A{a}")
      } else {
        "TC1".to_string()
      };
      st(
        t.get(0x4802) == Some(&utf16(&name)[..]),
        &format!("4802 {name}"),
      )?;
    }
  }
  // Sound descriptors.
  let waves: Vec<&&Set<'_>> = k
    .essence
    .iter()
    .filter(|d| d.class == class::WAVE)
    .collect();
  if waves.len() != e.sound.len() {
    return fail(
      Law::L3,
      format!(
        "{} Wave descriptors for {} sound tracks",
        waves.len(),
        e.sound.len()
      ),
    );
  }
  for (w, &(channels, bits)) in waves.iter().zip(e.sound) {
    let sd = |ok: bool, what: &str| {
      if ok {
        Ok(())
      } else {
        fail(Law::L3, format!("Wave at {}: {what}", w.at))
      }
    };
    let (Some(q), Some(sr), Some(ch), Some(avg)) = (
      w.u32(0x3D01),
      w.rational(0x3D03),
      w.u32(0x3D07),
      w.u32(0x3D09),
    ) else {
      return fail(
        Law::L3,
        format!("the Wave at {} lacks a required item", w.at),
      );
    };
    let Some(ba) = w.get(0x3D0A).map(|v| u16_at(v, 0) as u32) else {
      return fail(Law::L3, format!("the Wave at {} lacks 3D0A", w.at));
    };
    sd(sr == (48_000, 1), "3D03 = 48000/1")?;
    sd(q == 16 || q == 24, "3D01 16 or 24")?;
    let max = if e.pattern == Pattern::Op1a { 16 } else { 1 };
    sd((1..=max).contains(&ch), "channels")?;
    sd(ba == ch * q.div_ceil(8), "BlockAlign")?;
    sd(avg == 48_000 * ba, "AvgBytesPerSec")?;
    sd(
      (ch, q) == (channels as u32, bits as u32),
      "the Spec's track",
    )?;
  }
  // Every Timestamp is `created`.
  let created = e.created.bytes();
  for s in &p.sets {
    for tag in [0x3B02, 0x3C06, 0x4404, 0x4405] {
      if let Some(v) = s.get(tag)
        && v != created
      {
        return fail(
          Law::L3,
          format!("Timestamp {tag:04X} at {} is not `created`", s.at),
        );
      }
    }
  }
  Ok(())
}

/// Every descriptor once: the Multiple and its sub-descriptors, or the one
/// descriptor.
fn descriptors<'a, 'f>(k: &Packages<'a, 'f>) -> Vec<&'a Set<'f>> {
  if k.descriptor.class == class::MULTIPLE {
    std::iter::once(k.descriptor)
      .chain(k.essence.iter().copied())
      .collect()
  } else {
    vec![k.descriptor]
  }
}

/// The element keys of the first edit unit (OP1a) or the clip, in order.
fn wire_keys(p: &Parsed<'_>) -> Vec<Ul> {
  let mut out = Vec::new();
  for &i in &p.essence {
    let k = p.klvs[i].key;
    if out.first() == Some(&k) {
      break;
    }
    out.push(k);
  }
  out
}

// ---- L4 ----

fn l4(p: &Parsed<'_>, e: &Expect<'_>) -> Result<(), Failure> {
  let k = resolve(p)?;
  let one = e.pattern == Pattern::Vc3Atom && e.units == 1;
  let (op, ecs): (Ul, Vec<Ul>) = match e.pattern {
    Pattern::Op1a => (ul::OP1A, vec![ul::VC3_FRAME, ul::WAVE_FRAME, ul::MULTIPLE]),
    Pattern::Vc3Atom if one => (ul::OP_ATOM, vec![ul::VC3_FRAME]),
    Pattern::Vc3Atom => (ul::OP_ATOM, vec![ul::VC3_CLIP]),
    Pattern::SoundAtom => (ul::OP_ATOM, vec![ul::WAVE_CLIP]),
  };
  let as_set = |v: &[Ul]| -> Option<Vec<Ul>> {
    let mut s = v.to_vec();
    s.sort_unstable();
    let n = s.len();
    s.dedup();
    (s.len() == n).then_some(s)
  };
  let mut want = ecs.clone();
  want.sort_unstable();
  // OP.
  if k.preface.get(0x3B09) != Some(&op[..]) {
    return fail(Law::L4, "the Preface's 3B09 is not the pattern's OP label");
  }
  for pk in &p.packs {
    if pk.op != op {
      return fail(
        Law::L4,
        format!("the pack at {}'s OP is not the pattern's", pk.at),
      );
    }
    if as_set(&pk.ecs) != Some(want.clone()) {
      return fail(
        Law::L4,
        format!("the pack at {}'s batch is not the pattern's labels", pk.at),
      );
    }
  }
  let batch: Vec<Ul> = match k.preface.get(0x3B0A) {
    Some(v) if v.len() >= 8 && u32_at(v, 4) == 16 => v[8..]
      .chunks_exact(16)
      .map(|c| c.try_into().unwrap())
      .collect(),
    _ => {
      return fail(
        Law::L4,
        "the Preface's 3B0A is not a batch of 16-byte labels",
      );
    }
  };
  if as_set(&batch) != Some(want) {
    return fail(Law::L4, "the Preface's 3B0A is not the pattern's labels");
  }
  // Structure: OP1a 1 + T essence tracks (at least two); OP-Atom one.
  let fp_essence: Vec<_> = k
    .fp
    .iter()
    .filter(|(_, s, _)| s.get(0x0201) != Some(&ul::DD_TIMECODE[..]))
    .collect();
  match e.pattern {
    Pattern::Op1a if fp_essence.len() < 2 || fp_essence.len() != 1 + e.sound.len() => {
      return fail(
        Law::L4,
        format!("OP1a with {} essence tracks", fp_essence.len()),
      );
    }
    Pattern::Vc3Atom | Pattern::SoundAtom if k.fp.len() != 1 => {
      return fail(
        Law::L4,
        format!("OP-Atom with {} File Package tracks", k.fp.len()),
      );
    }
    _ => {}
  }
  // Roles: each descriptor's 3004.
  let ec_of = |d: &Set<'_>| -> Ul {
    d.get(0x3004)
      .and_then(|v| v.try_into().ok())
      .unwrap_or_default()
  };
  if e.pattern == Pattern::Op1a {
    if k.descriptor.class != class::MULTIPLE || ec_of(k.descriptor) != ul::MULTIPLE {
      return fail(
        Law::L4,
        "the OP1a File Package's descriptor is not a Multiple of multiple wrappings",
      );
    }
    let cdcis = k.essence.iter().filter(|d| d.class == class::CDCI).count();
    if cdcis != 1 || k.essence.len() != 1 + e.sound.len() {
      return fail(Law::L4, "the Multiple does not name one CDCI and T Waves");
    }
  }
  for d in &k.essence {
    let want = match (d.class, e.pattern) {
      (c, Pattern::Op1a) if c == class::CDCI => ul::VC3_FRAME,
      (_, Pattern::Op1a) => ul::WAVE_FRAME,
      _ => ecs[0],
    };
    if ec_of(d) != want {
      return fail(
        Law::L4,
        format!("the descriptor at {}'s 3004 is {}", d.at, dotted(&ec_of(d))),
      );
    }
  }
  // Keys: every element key a File Package TrackNumber, its item and type
  // those of its descriptor's label.
  for key in wire_keys(p) {
    let Some((t, _, _)) = k
      .fp
      .iter()
      .find(|(t, _, _)| t.get(0x4804) == Some(&key[12..]))
    else {
      return fail(
        Law::L4,
        format!(
          "element key {} is no File Package track's 4804",
          dotted(&key)
        ),
      );
    };
    let id = t.u32(0x4801);
    let Some(d) = k.essence.iter().find(|d| d.u32(0x3006) == id) else {
      return fail(Law::L4, "an essence track no descriptor links");
    };
    let label = ec_of(d);
    let (item, kind) = match (label[13], label[14]) {
      (0x11, 0x01) => (0x15, 0x0C),
      (0x11, 0x02) => (0x15, 0x0D),
      (0x06, 0x01) => (0x16, 0x01),
      (0x06, 0x02) => (0x16, 0x02),
      _ => return fail(Law::L4, "a descriptor's label is no stage-1 mapping"),
    };
    if key[12] != item || key[14] != kind {
      return fail(
        Law::L4,
        format!(
          "element key {} against its descriptor's label {}",
          dotted(&key),
          dotted(&label)
        ),
      );
    }
  }
  // Primary package.
  match (e.pattern, k.preface.one_ref(0x3B08)) {
    (Pattern::Op1a, None) => {}
    (Pattern::Op1a, Some(_)) => return fail(Law::L4, "3B08 in OP1a"),
    (_, Some(r)) if r == k.file.uid() => {}
    _ => return fail(Law::L4, "OP-Atom's 3B08 is not the File Package"),
  }
  let _ = k.material;
  Ok(())
}

// ---- L5 ----

fn l5(
  p: &Parsed<'_>,
  e: &Expect<'_>,
  inputs: Option<&dyn Inputs>,
) -> Result<(u64, u64, u64), Failure> {
  let file = p.file;
  if p.index.len() != 1 {
    return fail(Law::L5, format!("{} index segments", p.index.len()));
  }
  let ix = &p.index[0];
  let (Some(eubc), Some(duration)) = (ix.u32(0x3F05), ix.i64(0x3F0D)) else {
    return fail(Law::L5, "the index lacks 3F05 or 3F0D");
  };
  let eubc = eubc as u64;
  let duration = duration as u64;
  let footer = p.packs.iter().find(|k| k.kind == 0x04).expect("L2").at;
  let body = &p.packs[1];
  let start = p.klvs[body.first].at;
  let frame = e.cid.and_then(vc3::lookup).map_or(0, |c| c.frame as u64);
  let one = e.pattern == Pattern::Vc3Atom && e.units == 1;
  let check_picture = |n: u64, at: u64| -> Result<(), Failure> {
    let pic = &file[at as usize..(at + frame) as usize];
    if let Err(w) = vc3::check(e.cid.unwrap_or(0), pic) {
      return fail(Law::L5, format!("headers: picture {n}: {w}"));
    }
    if let Some(inp) = inputs
      && pic != inp.picture(n)
    {
      return fail(
        Law::L5,
        format!("extraction: picture slot {n} does not hold input picture {n}"),
      );
    }
    Ok(())
  };
  if e.pattern == Pattern::Op1a || one {
    // Frame wrapping: every unit's elements at the index's deltas, each
    // unit 0's key for that place, of its length, and at most one fill.
    let deltas: Vec<u64> = match ix.get(0x3F09) {
      Some(v) => v[8..]
        .chunks_exact(6)
        .map(|c| u32_at(c, 2) as u64)
        .collect(),
      None => vec![0],
    };
    let t = e.sound.len();
    if deltas.len() != if one { 1 } else { 1 + t } {
      return fail(Law::L5, format!("{} delta entries", deltas.len()));
    }
    let first: Vec<Ul> = deltas
      .iter()
      .map(|d| {
        file[(start + d) as usize..(start + d + 16) as usize]
          .try_into()
          .unwrap()
      })
      .collect();
    let mut n = 0u64;
    let mut at = start;
    while at < footer {
      let s = model::samples(e.rate, n);
      for (i, d) in deltas.iter().enumerate() {
        let x = at + d;
        let key: Ul = file[x as usize..x as usize + 16].try_into().unwrap();
        if key != first[i] {
          return fail(
            Law::L5,
            format!(
              "unit {n}: element {i} at {x} is not unit 0's key {}",
              dotted(&first[i])
            ),
          );
        }
        let (b, len) = klv::ber(file, x as usize + 16).map_err(|w| Failure {
          law: Law::L5,
          what: w,
        })?;
        let want = if i == 0 {
          frame
        } else {
          let (c, bits) = e.sound[i - 1];
          s * c as u64 * (bits as u64).div_ceil(8)
        };
        if len != want {
          return fail(
            Law::L5,
            format!("unit {n}: element {i} is {len} bytes, not {want}"),
          );
        }
        let value = x + 16 + b as u64;
        if i == 0 {
          check_picture(n, value)?;
        } else if let Some(inp) = inputs {
          let c = model::before(e.rate, n);
          let ba = want / s;
          if file[value as usize..(value + len) as usize] != inp.sound(i - 1, c, len / ba)[..] {
            return fail(
              Law::L5,
              format!("extraction: unit {n}'s sound element {i} is not the input's samples"),
            );
          }
        }
        // Nothing, or one fill, before the next delta or the unit's end.
        let next = deltas.get(i + 1).map_or(at + eubc, |d| at + d);
        let mut y = value + len;
        if y < next {
          let fk: Ul = file[y as usize..y as usize + 16].try_into().unwrap();
          if !is_fill(&fk) {
            return fail(Law::L5, format!("unit {n}: a KLV other than fill at {y}"));
          }
          let (fb, fl) = klv::ber(file, y as usize + 16).map_err(|w| Failure {
            law: Law::L5,
            what: w,
          })?;
          y += 16 + fb as u64 + fl;
        }
        if y != next {
          return fail(
            Law::L5,
            format!("unit {n}: element {i} and its fill end at {y}, not {next}"),
          );
        }
      }
      at += eubc;
      n += 1;
    }
    if at != footer {
      return fail(
        Law::L5,
        format!("start + N·EUBC = {at}, the footer is at {footer}"),
      );
    }
    if n != duration || n != e.units {
      return fail(
        Law::L5,
        format!(
          "{n} units; the index states {duration}, the session {}",
          e.units
        ),
      );
    }
    if one && eubc != 24 + frame {
      return fail(
        Law::L5,
        format!("one frame-wrapped picture with EUBC {eubc}, not 24 + F"),
      );
    }
  } else {
    // Clip wrapping: the value runs from its first byte to the footer.
    let clip = &p.klvs[body.first];
    if !is_element(&clip.key) || clip.end() != footer {
      return fail(
        Law::L5,
        "the clip is not the body partition's one element, ending at the footer",
      );
    }
    let unit = match e.pattern {
      Pattern::Vc3Atom => frame,
      _ => e.sound[0].0 as u64 * (e.sound[0].1 as u64).div_ceil(8),
    };
    if eubc != unit {
      return fail(Law::L5, format!("EUBC {eubc}, not {unit}"));
    }
    let v = clip.len;
    if v != duration * unit || duration != e.units {
      return fail(
        Law::L5,
        format!("the clip is {v} bytes for {duration} units of {unit}"),
      );
    }
    let base = clip.value_at();
    let mut positions = vec![0, 1.min(duration - 1), duration - 1, duration / 2];
    positions.sort_unstable();
    positions.dedup();
    for x in positions {
      if base + x * eubc >= footer {
        return fail(Law::L5, format!("unit {x} starts past the clip"));
      }
    }
    if e.pattern == Pattern::Vc3Atom {
      for n in 0..duration {
        check_picture(n, base + n * frame)?;
      }
    } else if let Some(inp) = inputs
      && file[base as usize..(base + v) as usize] != inp.sound(0, 0, duration)[..]
    {
      return fail(Law::L5, "extraction: the clip is not the input's samples");
    }
  }
  Ok((start, footer, eubc))
}

// ---- L6 ----

fn l6(p: &Parsed<'_>, e: &Expect<'_>) -> Result<(), Failure> {
  let k = resolve(p)?;
  let ix = &p.index[0];
  let rate = ix.rational(0x3F0B).unwrap_or_default();
  let duration = ix.i64(0x3F0D).unwrap_or(-1);
  let sound_atom = e.pattern == Pattern::SoundAtom;
  if !sound_atom && rate != e.rate {
    return fail(
      Law::L6,
      format!(
        "the index edit rate {rate:?} is not the Spec's {:?}",
        e.rate
      ),
    );
  }
  for (t, s, c) in k.mp.iter().chain(&k.fp) {
    let dd = s.get(0x0201).unwrap_or_default();
    let tr = t.rational(0x4B01).unwrap_or_default();
    let (ds, dc) = (s.i64(0x0202).unwrap_or(-2), c.i64(0x0202).unwrap_or(-3));
    if dd == ul::DD_TIMECODE {
      if tr != e.rate {
        return fail(
          Law::L6,
          format!("the timecode track at {}'s EditRate is {tr:?}", t.at),
        );
      }
      let base = timecode::base(e.rate) as u16;
      if c.get(0x1502) != Some(&base.to_be_bytes()[..]) {
        return fail(Law::L6, "RoundedTimecodeBase is not ⌊rate + ½⌋");
      }
      let ok = |d: i64| {
        if sound_atom {
          let (num, den) = (e.rate.0 as i128, e.rate.1 as i128);
          let s = duration as i128;
          let d = d as i128;
          (d - 1) * 48_000 * den < s * num && s * num <= d * 48_000 * den
        } else {
          d == duration
        }
      };
      if !ok(ds) || !ok(dc) {
        return fail(
          Law::L6,
          format!("the timecode Durations {ds}, {dc} against {duration}"),
        );
      }
    } else {
      if tr != rate {
        return fail(
          Law::L6,
          format!(
            "the essence track at {}'s EditRate {tr:?} is not the index's {rate:?}",
            t.at
          ),
        );
      }
      if ds != duration || dc != duration {
        return fail(
          Law::L6,
          format!(
            "the essence track at {}'s Durations {ds}, {dc} against {duration}",
            t.at
          ),
        );
      }
    }
  }
  for d in descriptors(&k) {
    if d.rational(0x3001) != Some(rate) {
      return fail(
        Law::L6,
        format!("the descriptor at {}'s SampleRate is not the index's", d.at),
      );
    }
    if d.i64(0x3002) != Some(duration) {
      return fail(
        Law::L6,
        format!(
          "the descriptor at {}'s ContainerDuration is not {duration}",
          d.at
        ),
      );
    }
  }
  if sound_atom && rate != (48_000, 1) {
    return fail(Law::L6, "sound OP-Atom's index rate is not 48000/1");
  }
  Ok(())
}

// ---- L7 ----

fn l7(p: &Parsed<'_>, e: &Expect<'_>) -> Result<(), Failure> {
  let k = resolve(p)?;
  let mut uids = HashSet::new();
  for (i, s) in p.sets.iter().enumerate() {
    let want = model::identity(e, 0x01, i as u16);
    if s.uid() != want {
      return fail(
        Law::L7,
        format!(
          "the set at {} (ordinal {i}) has Instance UID {}; uuid(01, {i}) is {}",
          s.at,
          dotted(&s.uid()),
          dotted(&want)
        ),
      );
    }
    uids.insert(s.uid());
  }
  for (j, s) in p.index.iter().enumerate() {
    let k = p.sets.len() + j;
    if s.uid() != model::identity(e, 0x01, k as u16) {
      return fail(
        Law::L7,
        format!("the index segment's 3C0A is not uuid(01, {k})"),
      );
    }
    uids.insert(s.uid());
  }
  if uids.len() != p.sets.len() + p.index.len() {
    return fail(Law::L7, "two Instance UIDs are equal");
  }
  let ident = p
    .sets
    .iter()
    .find(|s| s.class == class::IDENTIFICATION)
    .expect("L3");
  if ident.get(0x3C09) != Some(&model::identity(e, 0x02, 0)[..]) {
    return fail(Law::L7, "3C09 is not uuid(02, 0)");
  }
  let mp = k.material.get(0x4401).unwrap_or_default();
  let fp = k.file.get(0x4401).unwrap_or_default();
  if mp.len() != 32 || fp.len() != 32 || mp[16..] == fp[16..] {
    return fail(Law::L7, "the material numbers are not distinct");
  }
  if mp[16..] != model::identity(e, 0x03, 0) || fp[16..] != model::identity(e, 0x03, 1) {
    return fail(Law::L7, "a material number is not uuid(03, k)");
  }
  Ok(())
}

// ---- L10 ----

fn l10(p: &Parsed<'_>, e: &Expect<'_>) -> Result<(), Failure> {
  let k = resolve(p)?;
  for (_, s, c) in k.mp.iter().chain(&k.fp) {
    if c.class != class::TIMECODE {
      continue;
    }
    let drop = c.get(0x1503) == Some(&[1][..]);
    if drop != e.start.drop || c.get(0x1503).is_none_or(|v| v[0] > 1) {
      return fail(Law::L10, "DropFrame is not the Spec label's");
    }
    let start = c.i64(0x1501).unwrap_or(-1);
    let label = u64::try_from(start)
      .ok()
      .and_then(|n| timecode::label(e.rate, drop, n));
    if label != Some(e.start) {
      return fail(
        Law::L10,
        format!(
          "StartTimecode {start} reads as {label:?}; the Spec's label is {:?}",
          e.start
        ),
      );
    }
    let _ = s;
  }
  Ok(())
}

/// Judges a finished file against the expectation: L1, L2, L3 (the
/// clauses, then the closed world), L4, L5 (with the extraction where
/// `inputs` is given), L6, L7 and L10. The first failure is returned.
pub fn check(file: &[u8], e: &Expect<'_>, inputs: Option<&dyn Inputs>) -> Result<Report, Failure> {
  let p = parse(file)?;
  l2(&p)?;
  let first_picture = p.essence.first().and_then(|&i| {
    let k = &p.klvs[i];
    (k.key[12] == 0x15)
      .then(|| &file[k.value_at() as usize..(k.value_at() as usize + 0x200).min(k.end() as usize)])
  });
  l3(&p, e, first_picture)?;
  l4(&p, e)?;
  let (start, footer, eubc) = l5(&p, e, inputs)?;
  l6(&p, e)?;
  l7(&p, e)?;
  l10(&p, e)?;
  let prediction = model::predict(e);
  model::compare(&prediction, file).map_err(|w| Failure {
    law: Law::L3,
    what: format!("closed world: {w}"),
  })?;
  Ok(Report {
    header: p.packs[1].at,
    start,
    footer,
    eubc,
    duration: p.index[0].i64(0x3F0D).unwrap_or(0) as u64,
    tags: p.primer.len(),
    sets: p.sets.len(),
  })
}

/// The session counts L9 derives the sink's bytes from (design §10.4): in
/// OP1a the pictures u and each sound track's samples aᵢ the session
/// accepted, and W; in OP-Atom N or S.
#[derive(Clone, Debug)]
pub struct Session<'a> {
  /// u (OP1a), N or S (OP-Atom).
  pub units: u64,
  /// aᵢ per sound track (OP1a).
  pub samples: &'a [u64],
  /// W (OP1a).
  pub window: u64,
}

/// L9: `before` is what the sink held when finish was called, `file` the
/// final file. Everything expected is derived from bytes finish never
/// rewrites or from the session's counts; the map is found by structure.
pub fn rewrites(before: &[u8], file: &[u8], session: &Session<'_>) -> Result<(), Failure> {
  let l9 = |w: String| Failure {
    law: Law::L9,
    what: w,
  };
  let klvs = klv::walk(file).map_err(l9)?;
  let rip = klvs
    .last()
    .filter(|k| k.key == ul::RIP)
    .ok_or_else(|| l9("no RIP".into()))?;
  let v = rip.value(file);
  if v.len() < 16 {
    return Err(l9("the RIP has no entries".into()));
  }
  let entries: Vec<u64> = v[..v.len() - 4]
    .chunks_exact(12)
    .map(|c| u64_at(c, 4))
    .collect();
  let z = *entries.last().unwrap();
  let zk = klvs
    .iter()
    .find(|k| k.at == z)
    .filter(|k| is_pack(&k.key) && k.key[13] == 0x04);
  if zk.is_none() {
    return Err(l9(format!("no footer pack at the RIP's last offset {z}")));
  }
  let h = *entries
    .get(1)
    .ok_or_else(|| l9("the RIP names no body pack".into()))?;
  let bi = klvs
    .iter()
    .position(|k| k.at == h && is_pack(&k.key) && k.key[13] == 0x03);
  let Some(bi) = bi else {
    return Err(l9(format!("no body pack at the RIP's offset {h}")));
  };
  let header = &klvs[0];
  let op: Ul = header.value(file)[64..80].try_into().unwrap();
  let op1a = op == ul::OP1A;
  let index = klvs
    .iter()
    .find(|k| k.key == ul::INDEX)
    .ok_or_else(|| l9("no index".into()))?;
  let ix = Set {
    at: index.at,
    class: [0x10, 0x01],
    items: klv::items(file, index).map_err(l9)?,
  };
  let eubc = ix.u32(0x3F05).unwrap_or(0) as u64;
  let idur = ix.i64(0x3F0D).unwrap_or(-1) as u64;
  let clip = &klvs[bi + 1];
  let start = if op1a { clip.at } else { clip.value_at() };
  // Counts, by arithmetic.
  let (count, frame_size, one) = if op1a {
    let key = clip.key;
    let mut at = clip.at;
    let mut n = 0u64;
    let mut i = bi + 1;
    while at < z {
      let mut j = i + 1;
      while j < klvs.len() && klvs[j].at < z && klvs[j].key != key {
        j += 1;
      }
      let end = if j < klvs.len() && klvs[j].at < z {
        klvs[j].at
      } else {
        z
      };
      if end - at != eubc {
        return Err(l9(format!(
          "unit {n} measures {} bytes, the index's EUBC {eubc}",
          end - at
        )));
      }
      n += 1;
      at = end;
      i = j;
    }
    (n, 0, false)
  } else {
    let value = z - start;
    let picture = clip.key[12] == 0x15;
    if picture {
      let cid = u32_at(file, start as usize + 0x28);
      let f = vc3::lookup(cid)
        .ok_or_else(|| l9(format!("the first picture's CID {cid}")))?
        .frame as u64;
      (value / f, f, value == f)
    } else {
      let ba = eubc.max(1);
      (value / ba, 0, false)
    }
  };
  if idur != count {
    return Err(l9(format!(
      "IndexDuration {idur} against {count} from the essence"
    )));
  }
  if !op1a {
    let want = if one {
      24 + frame_size
    } else if frame_size > 0 {
      frame_size
    } else {
      eubc
    };
    if eubc != want {
      return Err(l9(format!("EUBC {eubc}, derived {want}")));
    }
  }
  // The map, by structure.
  let p = parse(file).map_err(|f| l9(f.what))?;
  let k = resolve(&p).map_err(|f| l9(f.what))?;
  let rate_of = |s: &Set<'_>, tag| s.rational(tag).unwrap_or((1, 1));
  let mut map: Vec<(u64, Vec<u8>, Vec<u8>, String)> = Vec::new();
  for (pk, open) in [(&p.packs[0], 0x01u8), (&p.packs[1], 0x03)] {
    map.push((
      pk.at + 14,
      vec![0x04],
      vec![open],
      format!("pack at {} status", pk.at),
    ));
    map.push((
      pk.at + 44,
      z.to_be_bytes().to_vec(),
      vec![0; 8],
      format!("pack at {} Footer", pk.at),
    ));
  }
  if !op1a {
    let value = z - start;
    map.push((
      clip.at + 17,
      value.to_be_bytes()[1..].to_vec(),
      vec![0; 7],
      "clip length".into(),
    ));
  }
  let samples = !op1a && clip.key[12] == 0x16;
  for (t, s, c) in k.mp.iter().chain(&k.fp) {
    let dd = s.get(0x0201).unwrap_or_default();
    let final_value = if dd == ul::DD_TIMECODE && samples {
      let (num, den) = rate_of(t, 0x4B01);
      (count as u128 * num as u128).div_ceil(48_000 * den as u128) as u64
    } else {
      count
    };
    for set in [s, c] {
      let item = set
        .item(0x0202)
        .ok_or_else(|| l9(format!("the set at {} has no Duration", set.at)))?;
      map.push((
        item.at,
        final_value.to_be_bytes().to_vec(),
        (-1i64).to_be_bytes().to_vec(),
        format!("Duration at {}", set.at),
      ));
    }
  }
  for d in descriptors(&k) {
    let item = d.item(0x3002).ok_or_else(|| {
      l9(format!(
        "the descriptor at {} has no ContainerDuration",
        d.at
      ))
    })?;
    map.push((
      item.at,
      count.to_be_bytes().to_vec(),
      vec![0; 8],
      format!("ContainerDuration at {}", d.at),
    ));
  }
  let t = k.essence.iter().filter(|d| d.class == class::WAVE).count();
  let base = if op1a { 14 + 5 * t } else { 12 };
  if map.len() != base {
    return Err(l9(format!(
      "the map has {} fields, the pattern requires {base}",
      map.len()
    )));
  }
  if one {
    // The six relabel fields, the File Package picture track found through
    // the CDCI's LinkedTrackID and checked against its data definition.
    let cdci = k
      .essence
      .iter()
      .find(|d| d.class == class::CDCI)
      .ok_or_else(|| l9("no CDCI".into()))?;
    let link = cdci.u32(0x3006);
    let track = k.fp.iter().find(|(t, _, _)| t.u32(0x4801) == link);
    let pictures: Vec<_> = k
      .fp
      .iter()
      .filter(|(_, s, _)| s.get(0x0201) == Some(&ul::DD_PICTURE[..]))
      .collect();
    let Some((t, s, _)) = track else {
      return Err(l9(
        "LinkedTrackID and DataDefinition do not name one track".into(),
      ));
    };
    if pictures.len() != 1 || s.get(0x0201) != Some(&ul::DD_PICTURE[..]) {
      return Err(l9(
        "LinkedTrackID and DataDefinition do not name one track".into(),
      ));
    }
    let n4804 = t.item(0x4804).ok_or_else(|| l9("no 4804".into()))?;
    map.push((
      n4804.at,
      vec![0x15, 0x01, 0x0C, 0x01],
      vec![0x15, 0x01, 0x0D, 0x01],
      "FP picture track 4804".into(),
    ));
    let ec = |at: u64| at + 14;
    map.push((
      ec(p.packs[0].at + 108),
      vec![0x01],
      vec![0x02],
      "header pack label".into(),
    ));
    map.push((
      ec(p.packs[1].at + 108),
      vec![0x01],
      vec![0x02],
      "body pack label".into(),
    ));
    let b0a = k.preface.item(0x3B0A).ok_or_else(|| l9("no 3B0A".into()))?;
    map.push((
      ec(b0a.at + 8),
      vec![0x01],
      vec![0x02],
      "Preface 3B0A".into(),
    ));
    let c3004 = cdci.item(0x3004).ok_or_else(|| l9("no 3004".into()))?;
    map.push((ec(c3004.at), vec![0x01], vec![0x02], "CDCI 3004".into()));
    map.push((clip.at + 14, vec![0x0C], vec![0x0D], "element key".into()));
  }
  for (at, want, _, what) in &map {
    let got = &file[*at as usize..*at as usize + want.len()];
    if got != &want[..] {
      return Err(l9(format!(
        "{what} at {at} holds {}, derived {}",
        hex(got),
        hex(want)
      )));
    }
  }
  // The session.
  let e_len = if op1a {
    let w = session
      .samples
      .iter()
      .map(|&a| {
        // max{n : C(n) ≤ a}
        let rate = rate_of(&ix, 0x3F0B);
        let mut lo = 0u64;
        let mut hi = session.units + 1;
        while lo + 1 < hi {
          let mid = (lo + hi) / 2;
          if model::before(rate, mid) <= a {
            lo = mid
          } else {
            hi = mid
          }
        }
        lo
      })
      .fold(session.units, u64::min);
    if session.units != count {
      return Err(l9(format!(
        "the session accepted {} pictures; the file holds {count}",
        session.units
      )));
    }
    if session.units - w > session.window {
      return Err(l9(format!(
        "u - w = {} outside [0, W = {}]",
        session.units - w,
        session.window
      )));
    }
    start + w * eubc
  } else {
    if session.units != count {
      return Err(l9(format!(
        "the session accepted {}; the file holds {count}",
        session.units
      )));
    }
    z
  };
  if before.len() as u64 != e_len {
    return Err(l9(format!(
      "the sink held {} bytes at finish; the session derives {e_len}",
      before.len()
    )));
  }
  // Inside [0, E): equal outside the map, the open values inside it.
  let mut ranges: Vec<(u64, u64)> = map
    .iter()
    .map(|(at, w, _, _)| (*at, at + w.len() as u64))
    .collect();
  ranges.sort_unstable();
  let mut at = 0u64;
  for &(a, b) in ranges.iter().chain(std::iter::once(&(e_len, e_len))) {
    let a = a.min(e_len);
    if before[at as usize..a as usize] != file[at as usize..a as usize] {
      let i = (at..a)
        .find(|&i| before[i as usize] != file[i as usize])
        .unwrap();
      return Err(l9(format!(
        "byte {i} outside the map differs between the pre-finish image and the file"
      )));
    }
    at = b.min(e_len).max(at);
  }
  for (at, _, open, what) in &map {
    if *at >= e_len {
      continue;
    }
    let got = &before[*at as usize..*at as usize + open.len()];
    if got != &open[..] {
      return Err(l9(format!(
        "the pre-finish image's {what} at {at} holds {}; open writes {}",
        hex(got),
        hex(open)
      )));
    }
  }
  Ok(())
}

fn hex(b: &[u8]) -> String {
  b.iter().map(|x| format!("{x:02x}")).collect()
}
