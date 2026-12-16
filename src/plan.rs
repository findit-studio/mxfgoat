//! `plan`: every judgment of a [`Spec`] and every size, before anything is
//! allocated or written (§2).

use crate::{
  cadence,
  header::{self, Count},
  sha1::Sha1,
  spec::{Colour, Pattern, Pcm, Rate, Refusal, Spec, Text, Timestamp},
  vc3::Cid,
};

/// The most sound tracks OP1a carries (§1).
pub const MAX_SOUND_TRACKS: usize = 16;

/// The largest file stage 1 writes, 2⁶³ − 1 bytes (§1, `FileFull`).
pub const MAX_FILE: u64 = i64::MAX as u64;

/// The largest clip value, 2⁵⁶ − 1 bytes: 87h and a 7-byte length (§5.3).
pub const MAX_CLIP: u64 = (1 << 56) - 1;

/// The numbers of a planned file: everything but its strings, so that the
/// [`Writer`](crate::Writer) keeps it whole and no caller storage.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
  pub(crate) pattern: Pattern,
  pub(crate) rate: Rate,
  pub(crate) cid: Option<Cid>,
  pub(crate) sound: [Pcm; MAX_SOUND_TRACKS],
  pub(crate) tracks: u8,
  pub(crate) colour: Colour,
  pub(crate) start_count: u64,
  pub(crate) drop: bool,
  pub(crate) seed: [u8; 16],
  pub(crate) created: [u8; 8],
  pub(crate) digest: [u8; 20],
  pub(crate) window: u64,
  pub(crate) header: u64,
  pub(crate) body: u64,
  pub(crate) tail: u64,
  pub(crate) unit: u64,
  pub(crate) packet_limit: u64,
}

impl Shape {
  /// The pattern.
  pub const fn pattern(&self) -> Pattern {
    self.pattern
  }

  /// The edit rate, in lowest terms.
  pub const fn rate(&self) -> Rate {
    self.rate
  }

  /// The CID, where the file has a picture track.
  pub const fn cid(&self) -> Option<Cid> {
    self.cid
  }

  /// The sound tracks, in wire order.
  pub fn sound(&self) -> &[Pcm] {
    &self.sound[..self.tracks as usize]
  }

  /// W, the window (OP1a).
  pub const fn window(&self) -> u64 {
    self.window
  }

  /// H: the header partition, the header pack through the last set.
  pub const fn header_len(&self) -> u64 {
    self.header
  }

  /// H + B: what [`Writer::head`](crate::Writer::head) holds, the header
  /// partition, the body pack and in OP-Atom the clip's KL. The first
  /// essence byte is here.
  pub const fn head_len(&self) -> u64 {
    self.header + self.body
  }

  /// The tail: the footer pack, the index segment and the RIP.
  pub const fn tail_len(&self) -> u64 {
    self.tail
  }

  /// The one reservation the core makes: head and tail (§9.1).
  pub const fn reservation(&self) -> u64 {
    self.header + self.body + self.tail
  }

  /// OP1a: the edit unit's bytes, EUBC (§5.2). VC-3 OP-Atom: F, a
  /// picture. Sound OP-Atom: BlockAlign, a sample.
  pub const fn unit_bytes(&self) -> u64 {
    self.unit
  }

  /// F, the bytes of a picture, where the file has one.
  pub const fn picture_bytes(&self) -> Option<u32> {
    match self.cid {
      Some(c) => Some(c.frame_size()),
      None => None,
    }
  }

  /// C(n), the samples a sound track holds before edit unit `n` (§5.1).
  pub const fn samples_before(&self, n: u64) -> u128 {
    cadence::samples_before(self.rate, n)
  }

  /// s(n), the samples edit unit `n` carries.
  pub const fn samples_in(&self, n: u64) -> u32 {
    cadence::samples_in(self.rate, n)
  }

  /// m, the most samples an edit unit carries.
  pub const fn max_samples(&self) -> u32 {
    cadence::max_samples(self.rate)
  }

  /// K (OP1a): the largest sound packet, in samples, that is never
  /// refused `SoundPacketLarge` (§8.4); 0 in OP-Atom.
  pub const fn packet_limit(&self) -> u64 {
    self.packet_limit
  }

  /// W · F, the video ring (OP1a); 0 in OP-Atom.
  pub const fn video_ring_bytes(&self) -> u64 {
    match (self.pattern, self.cid) {
      (Pattern::Op1a, Some(c)) => self.window * c.frame_size() as u64,
      _ => 0,
    }
  }

  /// W · m · BAᵢ, track `i`'s sound ring (OP1a); 0 in OP-Atom.
  pub fn sound_ring_bytes(&self, i: usize) -> u64 {
    match self.pattern {
      Pattern::Op1a => {
        self.window * self.max_samples() as u64 * self.sound()[i].block_align() as u64
      }
      _ => 0,
    }
  }

  /// The Start Timecode written, the label's frame count (§7).
  pub const fn start_count(&self) -> u64 {
    self.start_count
  }

  /// The file's length after `units` edit units (OP1a), pictures (VC-3
  /// OP-Atom) or samples (sound OP-Atom), or `None` past `u64`.
  pub fn file_len(&self, units: u64) -> Option<u64> {
    units
      .checked_mul(self.unit)?
      .checked_add(self.header + self.body + self.tail)
  }

  /// The number of sound tracks.
  pub(crate) const fn t(&self) -> usize {
    self.tracks as usize
  }

  /// Whether s(n) varies, so that each sound element has its fill.
  pub(crate) const fn fills(&self) -> bool {
    matches!(self.pattern, Pattern::Op1a) && cadence::varies(self.rate)
  }
}

/// A planned file: its [`Shape`] and the strings its header states.
#[derive(Clone, Copy, Debug)]
pub struct Plan<'a> {
  pub(crate) shape: Shape,
  pub(crate) company: &'a str,
  pub(crate) product: &'a str,
  pub(crate) version: &'a str,
}

impl Plan<'_> {
  /// The numbers of the planned file.
  pub const fn shape(&self) -> &Shape {
    &self.shape
  }
}

impl core::ops::Deref for Plan<'_> {
  type Target = Shape;

  fn deref(&self) -> &Shape {
    &self.shape
  }
}

/// `plan`'s judgment of a string (§2): 1 to 32,767 bytes of UTF-8 with no
/// U+0000. Each UTF-16 code unit comes from at least one UTF-8 byte, so
/// the UTF-16BE value is at most 65,534 bytes, within a local item.
fn text(s: &str) -> bool {
  !s.is_empty() && s.len() <= 32_767 && !s.as_bytes().contains(&0)
}

/// Judges a [`Spec`] and sizes the file, allocating nothing (§2).
///
/// The refusals come in this order, the first answering: `EditRate`,
/// `Vc3Cid`, `InterlacedRate`, `Timecode`, `Created`, `Text` (company,
/// product, version), `Pattern`, then each sound track's `PcmCodec` and
/// `Channels` in wire order, then `Window` (OP1a).
pub fn plan<'a>(spec: &Spec<'a>) -> Result<Plan<'a>, Refusal> {
  let rate = spec.rate.admitted().ok_or(Refusal::EditRate)?;
  let cid = match spec.cid {
    Some(n) => Some(Cid::from_number(n).ok_or(Refusal::Vc3Cid { cid: n })?),
    None => None,
  };
  if let Some(c) = cid
    && c.interlaced()
    && !matches!((rate.num, rate.den), (25, 1) | (30000, 1001))
  {
    return Err(Refusal::InterlacedRate);
  }
  let start_count = cadence::timecode_count(rate, spec.start).ok_or(Refusal::Timecode)?;
  if !spec.created.valid() {
    return Err(Refusal::Created);
  }
  for (s, which) in [
    (spec.company, Text::Company),
    (spec.product, Text::Product),
    (spec.version, Text::Version),
  ] {
    if !text(s) {
      return Err(Refusal::Text { which });
    }
  }
  let t = spec.sound.len();
  let shape_ok = match spec.pattern {
    Pattern::Op1a => cid.is_some() && (1..=MAX_SOUND_TRACKS).contains(&t),
    Pattern::Vc3Atom => cid.is_some() && t == 0,
    Pattern::SoundAtom => cid.is_none() && t == 1,
  };
  if !shape_ok {
    return Err(Refusal::Pattern);
  }
  let mut sound = [Pcm::new(0, 0); MAX_SOUND_TRACKS];
  for (i, p) in spec.sound.iter().enumerate() {
    let track = i as u8;
    if p.bits != 16 && p.bits != 24 {
      return Err(Refusal::PcmCodec { track });
    }
    let max = if spec.pattern == Pattern::Op1a { 16 } else { 1 };
    if p.channels < 1 || p.channels > max {
      return Err(Refusal::Channels { track });
    }
    sound[i] = *p;
  }

  let mut shape = Shape {
    pattern: spec.pattern,
    rate,
    cid,
    sound,
    tracks: t as u8,
    colour: if cid.is_some() {
      spec.colour
    } else {
      Colour::default()
    },
    start_count,
    drop: spec.start.drop,
    seed: spec.seed,
    created: spec.created.encode(),
    digest: [0; 20],
    window: 0,
    header: 0,
    body: 0,
    tail: 0,
    unit: 0,
    packet_limit: 0,
  };
  shape.digest = digest(&shape, spec);

  if spec.pattern == Pattern::Op1a {
    let w = spec.window;
    let refuse = Refusal::Window { w };
    if w < 2 {
      return Err(refuse);
    }
    let limit = isize::MAX as u64;
    let f = cid.map_or(0, |c| c.frame_size() as u64);
    let m = cadence::max_samples(rate) as u64;
    // The rings an adapter keeps: W pictures, and W packages' sound a
    // track, each within `isize::MAX`.
    w.checked_mul(f).filter(|v| *v <= limit).ok_or(refuse)?;
    let mut rings = 0u64;
    for p in &sound[..t] {
      let r = w
        .checked_mul(m)
        .and_then(|x| x.checked_mul(p.block_align() as u64))
        .ok_or(refuse)?;
      rings = rings.checked_add(r).filter(|v| *v <= limit).ok_or(refuse)?;
    }
    shape.window = w;
    shape.packet_limit = cadence::packet_limit(rate, w).ok_or(refuse)?;
  }

  let mut plan = Plan {
    shape,
    company: spec.company,
    product: spec.product,
    version: spec.version,
  };
  let mut count = Count::default();
  header::header_partition(&mut count, &plan);
  plan.shape.header = count.len();
  let mut count = Count::default();
  header::body_pack(&mut count, &plan, false);
  plan.shape.body = count.len();
  let mut count = Count::default();
  header::tail(&mut count, &plan, 0, 0, false);
  plan.shape.tail = count.len();
  plan.shape.unit = header::unit_bytes(&plan.shape);
  if plan.shape.reservation() > isize::MAX as u64 {
    return Err(Refusal::Window { w: spec.window });
  }
  Ok(plan)
}

/// D = SHA-1(E(spec)), the spec's encoding of §4.3: every input that
/// changes the file's bytes, W apart.
fn digest(shape: &Shape, spec: &Spec<'_>) -> [u8; 20] {
  let mut h = Sha1::new();
  h.update(&[shape.pattern.code()]);
  h.update(&shape.rate.num.to_be_bytes());
  h.update(&shape.rate.den.to_be_bytes());
  h.update(&shape.cid.map_or(0, |c| c.number()).to_be_bytes());
  h.update(&[shape.tracks]);
  for p in shape.sound() {
    h.update(&[p.channels, p.bits]);
  }
  h.update(&(shape.start_count as u32).to_be_bytes());
  h.update(&[shape.drop as u8]);
  h.update(&[
    shape.colour.primaries as u8,
    shape.colour.range as u8,
    shape.colour.siting as u8,
  ]);
  for s in [spec.company, spec.product, spec.version] {
    h.update(&(s.len() as u16).to_be_bytes());
    h.update(s.as_bytes());
  }
  h.finish()
}

/// The Timestamp of an instant given as whole seconds and nanoseconds
/// since 1970-01-01T00:00:00 UTC, on the proleptic Gregorian calendar:
/// the grid's instant at or before it, and the nanoseconds the grid
/// lacks of it, 0 to 3,999,999. `None` outside years 1 to 32,767 (§2,
/// `Created`).
pub fn timestamp(seconds: i64, nanos: u32) -> Option<(Timestamp, u32)> {
  if nanos >= 1_000_000_000 {
    return None;
  }
  let days = seconds.div_euclid(86_400);
  let rem = seconds.rem_euclid(86_400);
  // Howard Hinnant's civil_from_days, in i64.
  let z = days.checked_add(719_468)?;
  let era = z.div_euclid(146_097);
  let doe = z.rem_euclid(146_097);
  let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
  let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
  let year = yoe + era * 400 + i64::from(month <= 2);
  if !(1..=32_767).contains(&year) {
    return None;
  }
  let t = Timestamp {
    year: year as i16,
    month,
    day,
    hour: (rem / 3600) as u8,
    minute: (rem / 60 % 60) as u8,
    second: (rem % 60) as u8,
    quarter_ms: (nanos / 4_000_000) as u8,
  };
  Some((t, nanos % 4_000_000))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn instants() {
    let t = |y, mo, d, h, mi, s, q| Timestamp {
      year: y,
      month: mo,
      day: d,
      hour: h,
      minute: mi,
      second: s,
      quarter_ms: q,
    };
    assert_eq!(timestamp(0, 0), Some((t(1970, 1, 1, 0, 0, 0, 0), 0)));
    // −1 ns: 1969-12-31T23:59:59.996 with 3,999,999 lacking.
    assert_eq!(
      timestamp(-1, 999_999_999),
      Some((t(1969, 12, 31, 23, 59, 59, 249), 3_999_999))
    );
    assert_eq!(
      timestamp(951_825_600, 4_000_000),
      Some((t(2000, 2, 29, 12, 0, 0, 1), 0))
    );
    // 0001-01-01T00:00:00 and the second before it.
    assert_eq!(
      timestamp(-62_135_596_800, 0),
      Some((t(1, 1, 1, 0, 0, 0, 0), 0))
    );
    assert_eq!(timestamp(-62_135_596_801, 999_999_999), None);
    // 32767-12-31T23:59:59.996 and the instant after the year.
    assert_eq!(
      timestamp(971_890_963_199, 996_000_000),
      Some((t(32_767, 12, 31, 23, 59, 59, 249), 0))
    );
    assert_eq!(timestamp(971_890_963_200, 0), None);
    assert_eq!(timestamp(i64::MAX, 0), None);
    assert_eq!(timestamp(i64::MIN, 0), None);
  }
}
