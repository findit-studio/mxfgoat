//! The bytes of the head and the tail (§§3, 4, 6, 7): the partition packs,
//! the primer, the header metadata, the clip's KL, the index segment and
//! the RIP.
//!
//! Everything is written through [`Out`], once into a [`Count`] by
//! `plan`, which sizes the file without allocating, and once into the
//! writer's one reservation by `open` and `finish`. Every length is fixed
//! width (a 4-byte BER, 83h, for every metadata KLV), so a set's length is
//! patched in place after its items.

use crate::{
  labels::{self, Ul, class},
  map::{Descriptor, Meaning, Pack, Package, Relabel, SetKind},
  plan::{Plan, Shape},
  sha1::{Sha1, uuid5_finish},
  spec::{Pattern, Rate},
  vc3::Cid,
};

/// Where the builder's bytes go.
pub(crate) trait Out {
  /// Appends bytes.
  fn put(&mut self, bytes: &[u8]);
  /// The bytes written so far.
  fn len(&self) -> u64;
  /// Overwrites bytes already written at `at`.
  fn patch(&mut self, at: u64, bytes: &[u8]);
  /// Records a field finish changes, at `at`.
  fn mark(&mut self, at: u64, width: u8, meaning: Meaning);
}

/// Counts bytes and keeps none: `plan`'s sizes.
#[derive(Default)]
pub(crate) struct Count(u64);

impl Count {
  pub(crate) fn len(&self) -> u64 {
    self.0
  }
}

impl Out for Count {
  fn put(&mut self, bytes: &[u8]) {
    self.0 += bytes.len() as u64;
  }
  fn len(&self) -> u64 {
    self.0
  }
  fn patch(&mut self, _: u64, _: &[u8]) {}
  fn mark(&mut self, _: u64, _: u8, _: Meaning) {}
}

// ---- small writers ----

fn be<O: Out>(o: &mut O, v: u64, width: usize) {
  o.put(&v.to_be_bytes()[8 - width..]);
}

fn item<O: Out>(o: &mut O, tag: u16, value: &[u8]) {
  o.put(&tag.to_be_bytes());
  o.put(&(value.len() as u16).to_be_bytes());
  o.put(value);
}

fn item_u32<O: Out>(o: &mut O, tag: u16, v: u32) {
  item(o, tag, &v.to_be_bytes());
}

fn item_rate<O: Out>(o: &mut O, tag: u16, r: Rate) {
  let mut v = [0u8; 8];
  v[..4].copy_from_slice(&r.num.to_be_bytes());
  v[4..].copy_from_slice(&r.den.to_be_bytes());
  item(o, tag, &v);
}

/// An 8-byte item whose value finish rewrites; written now as `open`.
fn item_mapped<O: Out>(o: &mut O, tag: u16, open: i64, meaning: Meaning) {
  o.put(&tag.to_be_bytes());
  o.put(&8u16.to_be_bytes());
  o.mark(o.len(), 8, meaning);
  o.put(&open.to_be_bytes());
}

fn batch_head<O: Out>(o: &mut O, count: usize, size: u32) {
  be(o, count as u64, 4);
  be(o, size as u64, 4);
}

/// The UTF-16 code units of a string: its UTF-16BE value is twice this.
fn utf16_len(s: &str) -> usize {
  s.chars().map(char::len_utf16).sum()
}

/// A string item: UTF-16BE, no terminator (ST 377-1 §4.3).
fn item_str<O: Out>(o: &mut O, tag: u16, s: &str) {
  o.put(&tag.to_be_bytes());
  o.put(&((2 * utf16_len(s)) as u16).to_be_bytes());
  let mut units = [0u16; 2];
  for c in s.chars() {
    for u in c.encode_utf16(&mut units) {
      o.put(&u.to_be_bytes());
    }
  }
}

fn begin_klv<O: Out>(o: &mut O, key: &Ul) -> u64 {
  let at = o.len();
  o.put(key);
  o.put(&[0x83, 0, 0, 0]);
  at
}

fn end_klv<O: Out>(o: &mut O, at: u64) {
  let n = o.len() - at - 20;
  debug_assert!(n < 1 << 24);
  let b = (n as u32).to_be_bytes();
  o.patch(at + 17, &b[1..]);
}

// ---- identity (§4.3) ----

/// `uuid(domain, k) = UUIDv5(NS, "mxfgoat-id-2" ‖ domain ‖ seed ‖ created
/// ‖ D ‖ k)`.
pub(crate) fn uid(shape: &Shape, domain: u8, k: u16) -> [u8; 16] {
  let mut h = Sha1::new();
  h.update(&crate::sha1::NS);
  h.update(b"mxfgoat-id-2");
  h.update(&[domain]);
  h.update(&shape.seed);
  h.update(&shape.created);
  h.update(&shape.digest);
  h.update(&k.to_be_bytes());
  uuid5_finish(h.finish())
}

/// The ProductUID, UUIDv5(NS, "mxfgoat-product") (§4.1).
const PRODUCT_UID: [u8; 16] = [
  0x01, 0x65, 0x86, 0x50, 0x3d, 0xde, 0x56, 0xcb, 0x9d, 0x6c, 0xbd, 0xbb, 0xd7, 0x09, 0x60, 0xbc,
];

const ZERO_UMID: [u8; 32] = [0; 32];

fn umid(shape: &Shape, material: u16) -> [u8; 32] {
  let tt = match shape.pattern {
    Pattern::Op1a => 0x0D,
    Pattern::Vc3Atom => 0x06,
    Pattern::SoundAtom => 0x08,
  };
  let mut out = [0u8; 32];
  out[..13].copy_from_slice(&labels::umid_head(tt));
  // Instance 00.00.00, then the material number in its own byte order.
  out[16..].copy_from_slice(&uid(shape, 0x03, material));
  out
}

// ---- the layout of the sets (§4.1) ----

/// What a track is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
  Picture,
  Sound(u8),
  Timecode,
}

/// The tracks of a package, in track-ID order.
fn tracks(shape: &Shape, package: Package) -> impl Iterator<Item = Kind> {
  let t = shape.t() as u8;
  let (picture, sounds, timecode) = match (shape.pattern, package) {
    (Pattern::Op1a, _) => (true, t, true),
    (Pattern::Vc3Atom, Package::Material) => (true, 0, true),
    (Pattern::Vc3Atom, Package::File) => (true, 0, false),
    (Pattern::SoundAtom, Package::Material) => (false, 1, true),
    (Pattern::SoundAtom, Package::File) => (false, 1, false),
  };
  picture
    .then_some(Kind::Picture)
    .into_iter()
    .chain((0..sounds).map(Kind::Sound))
    .chain(timecode.then_some(Kind::Timecode))
}

fn track_count(shape: &Shape, package: Package) -> u16 {
  tracks(shape, package).count() as u16
}

/// Set ordinals k in the set order of §4.1.
struct Ordinals {
  material: u16,
  file: u16,
  descriptor: u16,
  index: u16,
}

impl Ordinals {
  fn of(shape: &Shape) -> Self {
    let material = 4;
    let file = material + 1 + 3 * track_count(shape, Package::Material);
    let descriptor = file + 1 + 3 * track_count(shape, Package::File);
    let descriptors = match shape.pattern {
      Pattern::Op1a => 2 + shape.t() as u16,
      _ => 1,
    };
    Self {
      material,
      file,
      descriptor,
      index: descriptor + descriptors,
    }
  }

  /// The Track set of a package's j-th track; its Sequence and component
  /// follow it.
  fn track(&self, package: Package, j: u16) -> u16 {
    match package {
      Package::Material => self.material + 1 + 3 * j,
      Package::File => self.file + 1 + 3 * j,
    }
  }
}

fn id(shape: &Shape, k: u16) -> [u8; 16] {
  uid(shape, 0x01, k)
}

/// The track ID of a track: essence 1, 2, … in wire order, then the
/// timecode (§4.1).
fn track_id(shape: &Shape, kind: Kind) -> u32 {
  match (shape.pattern, kind) {
    (_, Kind::Picture) => 1,
    (Pattern::Op1a, Kind::Sound(i)) => 2 + i as u32,
    (_, Kind::Sound(_)) => 1,
    (Pattern::Op1a, Kind::Timecode) => shape.t() as u32 + 2,
    (_, Kind::Timecode) => 2,
  }
}

/// The batch of essence container labels: the packs', the Preface's
/// (§4.2). `frame` relabels VC-3 OP-Atom frame-wrapped (§3.4).
fn containers(shape: &Shape, frame: bool) -> &'static [Ul] {
  const OP1A: [Ul; 3] = [labels::VC3_FRAME, labels::WAVE_FRAME, labels::MULTIPLE];
  const VC3_CLIP: [Ul; 1] = [labels::VC3_CLIP];
  const VC3_FRAME: [Ul; 1] = [labels::VC3_FRAME];
  const WAVE_CLIP: [Ul; 1] = [labels::WAVE_CLIP];
  match shape.pattern {
    Pattern::Op1a => &OP1A,
    Pattern::Vc3Atom if frame => &VC3_FRAME,
    Pattern::Vc3Atom => &VC3_CLIP,
    Pattern::SoundAtom => &WAVE_CLIP,
  }
}

fn op_label(shape: &Shape) -> &'static Ul {
  match shape.pattern {
    Pattern::Op1a => &labels::OP1A,
    _ => &labels::OP_ATOM,
  }
}

/// The essence element item of a File Package track (§4.2).
fn element_item(shape: &Shape, kind: Kind, frame: bool) -> [u8; 4] {
  match (shape.pattern, kind) {
    (Pattern::Op1a, Kind::Picture) => labels::VC3_ITEM_FRAME,
    (_, Kind::Picture) if frame => labels::VC3_ITEM_FRAME,
    (_, Kind::Picture) => labels::VC3_ITEM_CLIP,
    (Pattern::Op1a, Kind::Sound(i)) => labels::wave_item_frame(shape.t() as u8, i + 1),
    _ => labels::WAVE_ITEM_CLIP,
  }
}

/// The tags the header uses: the pattern's table less the conditional
/// tags not written (§4.1), in ascending order.
fn used(shape: &Shape, tag: u16) -> bool {
  let op1a = shape.pattern == Pattern::Op1a;
  let picture = shape.cid.is_some();
  let sound = shape.t() > 0;
  let c = shape.colour;
  match tag {
    0x3B08 => !op1a,
    0x3F01 | 0x3D02 => op1a,
    0x3D0B => shape.fills(),
    0x3219 => picture && c.primaries,
    0x3303 => picture && c.siting,
    0x3304..=0x3306 => picture && c.range,
    0x3201..=0x3308 => picture,
    0x3D01..=0x3D0A => sound,
    _ => true,
  }
}

// ---- the head ----

#[allow(clippy::too_many_arguments)]
fn pack<O: Out>(
  o: &mut O,
  shape: &Shape,
  kind: u8,
  status: u8,
  this: u64,
  previous: u64,
  footer: u64,
  index_bytes: u64,
  index_sid: u32,
  body_sid: u32,
  frame: bool,
  mapped: Option<Pack>,
) -> u64 {
  let at = o.len();
  let ecs = containers(shape, frame);
  if let Some(p) = mapped {
    o.mark(at + 14, 1, Meaning::Status(p));
  }
  o.put(&labels::pack_key(kind, status));
  let n = 88 + 16 * ecs.len() as u32;
  o.put(&[0x83]);
  o.put(&n.to_be_bytes()[1..]);
  be(o, 1, 2);
  be(o, 3, 2);
  be(o, 1, 4);
  be(o, this, 8);
  be(o, previous, 8);
  if let Some(p) = mapped {
    o.mark(o.len(), 8, Meaning::Footer(p));
  }
  be(o, footer, 8);
  be(o, 0, 8); // HeaderByteCount, patched for the header pack
  be(o, index_bytes, 8);
  be(o, index_sid as u64, 4);
  be(o, 0, 8); // BodyOffset
  be(o, body_sid as u64, 4);
  o.put(op_label(shape));
  batch_head(o, ecs.len(), 16);
  if mapped.is_some() && shape.pattern == Pattern::Vc3Atom {
    let relabel = match mapped {
      Some(Pack::Header) => Relabel::HeaderPack,
      _ => Relabel::BodyPack,
    };
    o.mark(o.len() + 14, 1, Meaning::Relabel(relabel));
  }
  for ec in ecs {
    o.put(ec);
  }
  at
}

/// The header partition: the header pack (open), the primer and every set
/// of §4.1 in its order, with every Duration −1 and ContainerDuration 0.
pub(crate) fn header_partition<O: Out>(o: &mut O, plan: &Plan<'_>) {
  let shape = &plan.shape;
  let at = pack(
    o,
    shape,
    0x02,
    0x01,
    0,
    0,
    0,
    0,
    0,
    0,
    false,
    Some(Pack::Header),
  );
  let start = o.len();
  // The primer: exactly the tags used, ascending (§4.1).
  let tags = labels::TAGS.iter().filter(|(t, _)| used(shape, *t));
  let n = tags.clone().count();
  o.put(&labels::PRIMER);
  o.put(&[0x83]);
  o.put(&((8 + 18 * n) as u32).to_be_bytes()[1..]);
  batch_head(o, n, 18);
  for (t, ul) in tags {
    o.put(&t.to_be_bytes());
    o.put(ul);
  }
  sets(o, plan);
  let hbc = o.len() - start;
  o.patch(at + 52, &hbc.to_be_bytes());
}

fn sets<O: Out>(o: &mut O, plan: &Plan<'_>) {
  let shape = &plan.shape;
  let k = Ordinals::of(shape);
  let created = shape.created;
  let frame = false;

  // Preface (01.2F).
  let s = begin_klv(o, &labels::set_key(class::PREFACE));
  item(o, 0x3C0A, &id(shape, 0));
  item(o, 0x3B02, &created);
  item(o, 0x3B05, &259u16.to_be_bytes());
  o.put(&0x3B06u16.to_be_bytes());
  o.put(&24u16.to_be_bytes());
  batch_head(o, 1, 16);
  o.put(&id(shape, 1));
  item(o, 0x3B03, &id(shape, 2));
  if shape.pattern != Pattern::Op1a {
    item(o, 0x3B08, &id(shape, k.file));
  }
  item(o, 0x3B09, op_label(shape));
  let ecs = containers(shape, frame);
  o.put(&0x3B0Au16.to_be_bytes());
  o.put(&((8 + 16 * ecs.len()) as u16).to_be_bytes());
  batch_head(o, ecs.len(), 16);
  if shape.pattern == Pattern::Vc3Atom {
    o.mark(o.len() + 14, 1, Meaning::Relabel(Relabel::Preface));
  }
  for ec in ecs {
    o.put(ec);
  }
  o.put(&0x3B0Bu16.to_be_bytes());
  o.put(&8u16.to_be_bytes());
  batch_head(o, 0, 16);
  end_klv(o, s);

  // Identification (01.30).
  let s = begin_klv(o, &labels::set_key(class::IDENTIFICATION));
  item(o, 0x3C0A, &id(shape, 1));
  item(o, 0x3C09, &uid(shape, 0x02, 0));
  item_str(o, 0x3C01, plan.company);
  item_str(o, 0x3C02, plan.product);
  item_str(o, 0x3C04, plan.version);
  item(o, 0x3C05, &PRODUCT_UID);
  item(o, 0x3C06, &created);
  end_klv(o, s);

  // ContentStorage (01.18).
  let s = begin_klv(o, &labels::set_key(class::CONTENT_STORAGE));
  item(o, 0x3C0A, &id(shape, 2));
  o.put(&0x1901u16.to_be_bytes());
  o.put(&40u16.to_be_bytes());
  batch_head(o, 2, 16);
  o.put(&id(shape, k.material));
  o.put(&id(shape, k.file));
  o.put(&0x1902u16.to_be_bytes());
  o.put(&24u16.to_be_bytes());
  batch_head(o, 1, 16);
  o.put(&id(shape, 3));
  end_klv(o, s);

  // EssenceContainerData (01.23).
  let fp_umid = umid(shape, 1);
  let s = begin_klv(o, &labels::set_key(class::ESSENCE_DATA));
  item(o, 0x3C0A, &id(shape, 3));
  item(o, 0x2701, &fp_umid);
  item_u32(o, 0x3F06, 2);
  item_u32(o, 0x3F07, 1);
  end_klv(o, s);

  package(o, shape, &k, Package::Material);
  package(o, shape, &k, Package::File);
  descriptors(o, shape, &k);
}

fn package<O: Out>(o: &mut O, shape: &Shape, k: &Ordinals, package: Package) {
  let (ordinal, key, material) = match package {
    Package::Material => (k.material, class::MATERIAL, 0),
    Package::File => (k.file, class::SOURCE, 1),
  };
  let s = begin_klv(o, &labels::set_key(key));
  item(o, 0x3C0A, &id(shape, ordinal));
  item(o, 0x4401, &umid(shape, material));
  item(o, 0x4405, &shape.created);
  item(o, 0x4404, &shape.created);
  let n = track_count(shape, package);
  o.put(&0x4403u16.to_be_bytes());
  o.put(&(8 + 16 * n).to_be_bytes());
  batch_head(o, n as usize, 16);
  for j in 0..n {
    o.put(&id(shape, k.track(package, j)));
  }
  if package == Package::File {
    item(o, 0x4701, &id(shape, k.descriptor));
  }
  end_klv(o, s);

  for (j, kind) in tracks(shape, package).enumerate() {
    track(o, shape, k, package, j as u16, kind);
  }
}

fn track<O: Out>(o: &mut O, shape: &Shape, k: &Ordinals, package: Package, j: u16, kind: Kind) {
  let ordinal = k.track(package, j);
  let tid = track_id(shape, kind);
  let number: [u8; 4] = match (package, kind) {
    (_, Kind::Timecode) => 1u32.to_be_bytes(),
    (Package::Material, _) => [0; 4],
    (Package::File, _) => element_item(shape, kind, false),
  };
  let mut name = [0u8; 4];
  let name: &str = match kind {
    Kind::Picture => "V1",
    Kind::Timecode => "TC1",
    Kind::Sound(i) => {
      let n = i + 1;
      name[0] = b'A';
      let len = if n < 10 {
        name[1] = b'0' + n;
        2
      } else {
        name[1] = b'0' + n / 10;
        name[2] = b'0' + n % 10;
        3
      };
      core::str::from_utf8(&name[..len]).unwrap_or("A")
    }
  };
  let rate = match (shape.pattern, kind) {
    (Pattern::SoundAtom, Kind::Sound(_)) => Rate::new(48_000, 1),
    _ => shape.rate,
  };
  let s = begin_klv(o, &labels::set_key(class::TRACK));
  item(o, 0x3C0A, &id(shape, ordinal));
  item_u32(o, 0x4801, tid);
  if package == Package::File && kind == Kind::Picture && shape.pattern == Pattern::Vc3Atom {
    o.put(&0x4804u16.to_be_bytes());
    o.put(&4u16.to_be_bytes());
    o.mark(o.len(), 4, Meaning::Relabel(Relabel::TrackNumber));
    o.put(&number);
  } else {
    item(o, 0x4804, &number);
  }
  item_str(o, 0x4802, name);
  item_rate(o, 0x4B01, rate);
  item(o, 0x4B02, &0u64.to_be_bytes());
  item(o, 0x4803, &id(shape, ordinal + 1));
  end_klv(o, s);

  let dd = match kind {
    Kind::Picture => &labels::DD_PICTURE,
    Kind::Sound(_) => &labels::DD_SOUND,
    Kind::Timecode => &labels::DD_TIMECODE,
  };
  let s = begin_klv(o, &labels::set_key(class::SEQUENCE));
  item(o, 0x3C0A, &id(shape, ordinal + 1));
  item(o, 0x0201, dd);
  item_mapped(
    o,
    0x0202,
    -1,
    Meaning::Duration {
      package,
      track: tid as u8,
      set: SetKind::Sequence,
    },
  );
  o.put(&0x1001u16.to_be_bytes());
  o.put(&24u16.to_be_bytes());
  batch_head(o, 1, 16);
  o.put(&id(shape, ordinal + 2));
  end_klv(o, s);

  let duration = Meaning::Duration {
    package,
    track: tid as u8,
    set: SetKind::Component,
  };
  if kind == Kind::Timecode {
    let s = begin_klv(o, &labels::set_key(class::TIMECODE));
    item(o, 0x3C0A, &id(shape, ordinal + 2));
    item(o, 0x0201, dd);
    item_mapped(o, 0x0202, -1, duration);
    item(o, 0x1501, &shape.start_count.to_be_bytes());
    item(
      o,
      0x1502,
      &(shape.rate.timecode_base() as u16).to_be_bytes(),
    );
    item(o, 0x1503, &[shape.drop as u8]);
    end_klv(o, s);
  } else {
    let (source, source_track) = match package {
      Package::Material => (umid(shape, 1), tid),
      Package::File => (ZERO_UMID, 0),
    };
    let s = begin_klv(o, &labels::set_key(class::SOURCE_CLIP));
    item(o, 0x3C0A, &id(shape, ordinal + 2));
    item(o, 0x0201, dd);
    item_mapped(o, 0x0202, -1, duration);
    item(o, 0x1201, &0u64.to_be_bytes());
    item(o, 0x1101, &source);
    item_u32(o, 0x1102, source_track);
    end_klv(o, s);
  }
}

fn descriptors<O: Out>(o: &mut O, shape: &Shape, k: &Ordinals) {
  match shape.pattern {
    Pattern::Op1a => {
      let t = shape.t();
      let s = begin_klv(o, &labels::set_key(class::MULTIPLE));
      item(o, 0x3C0A, &id(shape, k.descriptor));
      item_rate(o, 0x3001, shape.rate);
      item_mapped(
        o,
        0x3002,
        0,
        Meaning::ContainerDuration(Descriptor::Multiple),
      );
      item(o, 0x3004, &labels::MULTIPLE);
      o.put(&0x3F01u16.to_be_bytes());
      o.put(&((8 + 16 * (1 + t)) as u16).to_be_bytes());
      batch_head(o, 1 + t, 16);
      for i in 0..=t as u16 {
        o.put(&id(shape, k.descriptor + 1 + i));
      }
      end_klv(o, s);
      cdci(o, shape, k.descriptor + 1);
      for i in 0..t {
        wave(o, shape, k.descriptor + 2 + i as u16, i as u8);
      }
    }
    Pattern::Vc3Atom => cdci(o, shape, k.descriptor),
    Pattern::SoundAtom => wave(o, shape, k.descriptor, 0),
  }
}

fn cdci<O: Out>(o: &mut O, shape: &Shape, ordinal: u16) {
  let Some(cid) = shape.cid else { return };
  let row = cid.row();
  let s = begin_klv(o, &labels::set_key(class::CDCI));
  item(o, 0x3C0A, &id(shape, ordinal));
  item_u32(o, 0x3006, 1);
  item_rate(o, 0x3001, shape.rate);
  item_mapped(
    o,
    0x3002,
    0,
    Meaning::ContainerDuration(Descriptor::Picture),
  );
  if shape.pattern == Pattern::Vc3Atom {
    o.put(&0x3004u16.to_be_bytes());
    o.put(&16u16.to_be_bytes());
    o.mark(o.len() + 14, 1, Meaning::Relabel(Relabel::Descriptor));
    o.put(&labels::VC3_CLIP);
  } else {
    item(o, 0x3004, &labels::VC3_FRAME);
  }
  item(o, 0x3201, &labels::vc3_coding(row.cc));
  item(o, 0x320C, &[row.layout]);
  item_u32(o, 0x3203, row.width);
  item_u32(o, 0x3202, row.height);
  item_u32(o, 0x3205, row.width);
  item_u32(o, 0x3204, row.height);
  item_rate(o, 0x320E, Rate::new(16, 9));
  o.put(&0x320Du16.to_be_bytes());
  o.put(&16u16.to_be_bytes());
  batch_head(o, 2, 4);
  be(o, row.lines[0] as u64, 4);
  be(o, row.lines[1] as u64, 4);
  item(o, 0x3210, &labels::TRANSFER_709);
  if shape.colour.primaries {
    item(o, 0x3219, &labels::PRIMARIES_709);
  }
  item(o, 0x321A, &labels::CODING_709);
  item_u32(o, 0x3301, row.depth);
  item_u32(o, 0x3302, 2);
  if shape.colour.siting {
    item(o, 0x3303, &[0x00]);
  }
  if shape.colour.range {
    let d = row.depth;
    item_u32(o, 0x3304, 1 << (d - 4));
    item_u32(o, 0x3305, 235 << (d - 8));
    item_u32(o, 0x3306, (14 << (d - 4)) + 1);
  }
  item_u32(o, 0x3308, 1);
  end_klv(o, s);
}

fn wave<O: Out>(o: &mut O, shape: &Shape, ordinal: u16, i: u8) {
  let p = shape.sound()[i as usize];
  let op1a = shape.pattern == Pattern::Op1a;
  let ba = p.block_align();
  let s = begin_klv(o, &labels::set_key(class::WAVE));
  item(o, 0x3C0A, &id(shape, ordinal));
  item_u32(o, 0x3006, if op1a { 2 + i as u32 } else { 1 });
  item_rate(
    o,
    0x3001,
    if op1a {
      shape.rate
    } else {
      Rate::new(48_000, 1)
    },
  );
  item_mapped(
    o,
    0x3002,
    0,
    Meaning::ContainerDuration(Descriptor::Sound(i)),
  );
  item(
    o,
    0x3004,
    if op1a {
      &labels::WAVE_FRAME
    } else {
      &labels::WAVE_CLIP
    },
  );
  item_rate(o, 0x3D03, Rate::new(48_000, 1));
  if op1a {
    item(o, 0x3D02, &[1]);
  }
  item_u32(o, 0x3D07, p.channels as u32);
  item_u32(o, 0x3D01, p.bits as u32);
  item(o, 0x3D0A, &(ba as u16).to_be_bytes());
  item_u32(o, 0x3D09, 48_000 * ba);
  if shape.fills() {
    item(o, 0x3D0B, &[0]);
  }
  end_klv(o, s);
}

/// The body pack (open, or final with `footer` and status 04), and in
/// OP-Atom the clip's key and its 7-byte length.
pub(crate) fn body_pack<O: Out>(o: &mut O, plan: &Plan<'_>, mark: bool) {
  let shape = &plan.shape;
  let h = shape.header;
  pack(
    o,
    shape,
    0x03,
    0x03,
    h,
    0,
    0,
    0,
    0,
    1,
    false,
    mark.then_some(Pack::Body),
  );
  if shape.pattern != Pattern::Op1a {
    let kind = if shape.pattern == Pattern::Vc3Atom {
      Kind::Picture
    } else {
      Kind::Sound(0)
    };
    let key = labels::element_key(element_item(shape, kind, false));
    if mark && shape.pattern == Pattern::Vc3Atom {
      o.mark(o.len() + 14, 1, Meaning::Relabel(Relabel::ElementKey));
    }
    o.put(&key);
    o.put(&[0x87]);
    if mark {
      o.mark(o.len(), 7, Meaning::ClipLength);
    }
    o.put(&[0; 7]);
  }
}

/// The edit unit's bytes (§§5.2, 6).
pub(crate) fn unit_bytes(shape: &Shape) -> u64 {
  match shape.pattern {
    Pattern::Op1a => {
      let f = shape.cid.map_or(0, Cid::frame_size) as u64;
      let m = shape.max_samples() as u64;
      let fill = if shape.fills() { 17 } else { 0 };
      shape
        .sound()
        .iter()
        .map(|p| 20 + m * p.block_align() as u64 + fill)
        .sum::<u64>()
        + 20
        + f
    }
    Pattern::Vc3Atom => shape.cid.map_or(0, Cid::frame_size) as u64,
    Pattern::SoundAtom => shape.sound()[0].block_align() as u64,
  }
}

/// The index segment's KLV bytes (§6).
fn index_len(shape: &Shape) -> u64 {
  match shape.pattern {
    Pattern::Op1a => 112 + 6 * (1 + shape.t() as u64),
    _ => 100,
  }
}

/// The tail at Z: the footer pack, the index segment and the RIP, final.
/// `count` is N pictures or S samples; `frame` relabels one picture.
pub(crate) fn tail<O: Out>(o: &mut O, plan: &Plan<'_>, z: u64, count: u64, frame: bool) {
  let shape = &plan.shape;
  let h = shape.header;
  let ilen = index_len(shape);
  pack(o, shape, 0x04, 0x04, z, h, z, ilen, 2, 0, frame, None);

  let s = begin_klv(o, &labels::INDEX);
  item(o, 0x3C0A, &id(shape, Ordinals::of(shape).index));
  let rate = match shape.pattern {
    Pattern::SoundAtom => Rate::new(48_000, 1),
    _ => shape.rate,
  };
  item_rate(o, 0x3F0B, rate);
  item(o, 0x3F0C, &0u64.to_be_bytes());
  item(o, 0x3F0D, &count.to_be_bytes());
  let eubc = if frame { 24 + shape.unit } else { shape.unit };
  item_u32(o, 0x3F05, eubc as u32);
  item_u32(o, 0x3F06, 2);
  item_u32(o, 0x3F07, 1);
  if shape.pattern == Pattern::Op1a {
    let t = shape.t();
    o.put(&0x3F09u16.to_be_bytes());
    o.put(&((8 + 6 * (1 + t)) as u16).to_be_bytes());
    batch_head(o, 1 + t, 6);
    let f = shape.cid.map_or(0, Cid::frame_size);
    let m = shape.max_samples();
    let fill = if shape.fills() { 17 } else { 0 };
    let mut delta = 0u32;
    for i in 0..=t {
      o.put(&[0, 0]);
      be(o, delta as u64, 4);
      delta += if i == 0 {
        20 + f
      } else {
        20 + m * shape.sound()[i - 1].block_align() + fill
      };
    }
  }
  end_klv(o, s);

  o.put(&labels::RIP);
  o.put(&[0x83, 0, 0, 40]);
  for (sid, at) in [(0u32, 0u64), (1, h), (0, z)] {
    be(o, sid as u64, 4);
    be(o, at, 8);
  }
  be(o, 60, 4);
}

/// The KL of OP1a's picture element (§5.1).
#[cfg(feature = "alloc")]
pub(crate) fn picture_kl(shape: &Shape) -> [u8; 20] {
  let mut kl = [0u8; 20];
  kl[..16].copy_from_slice(&labels::element_key(labels::VC3_ITEM_FRAME));
  kl[16] = 0x83;
  let f = shape.cid.map_or(0, Cid::frame_size);
  kl[17..].copy_from_slice(&f.to_be_bytes()[1..]);
  kl
}

/// The KL of OP1a's sound element `i` of `samples` samples (§5.1).
#[cfg(feature = "alloc")]
pub(crate) fn sound_kl(shape: &Shape, i: u8, samples: u32) -> [u8; 20] {
  let mut kl = [0u8; 20];
  kl[..16].copy_from_slice(&labels::element_key(labels::wave_item_frame(
    shape.t() as u8,
    i + 1,
  )));
  kl[16] = 0x83;
  let n = samples * shape.sound()[i as usize].block_align();
  kl[17..].copy_from_slice(&n.to_be_bytes()[1..]);
  kl
}

/// The KLV fill key (§5.2).
#[cfg(feature = "alloc")]
pub(crate) const FILL: Ul = labels::FILL;

#[cfg(feature = "alloc")]
impl crate::map::Field {
  pub(crate) const fn new(offset: u64, width: u8, meaning: Meaning) -> Self {
    Self {
      offset,
      width,
      meaning,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn utf16_lengths() {
    assert_eq!(utf16_len("findit-studio"), 13);
    assert_eq!(utf16_len("é"), 1);
    assert_eq!(utf16_len("\u{1F600}"), 2);
  }
}
