//! The [`Writer`]: the head at open, the pieces of each OP1a package, the
//! clip's growth, and the tail and the two rewrite runs at finish (§§2, 3).
//!
//! It never sees the sink or a packet. It owns one allocation, the head
//! and the tail, reserved exactly at open (§9.1); every other byte it
//! yields lives inline: the field map, the KL and fill scratch and the
//! pieces of one package (§9.2).

use alloc::vec::Vec;

use crate::{
  cadence,
  header::{self, FILL, Out},
  map::{Field, MAX_FIELDS, Meaning, Relabel},
  plan::{MAX_CLIP, MAX_FILE, MAX_SOUND_TRACKS, Plan, Shape},
  spec::{AllocError, Fault, Misuse, Pattern, Refusal},
};

/// 4 KiB of zeros: the silence of a drain's shortfall is written from
/// here, in chunks, so that it allocates nothing (§9.2).
pub static ZEROS: [u8; 4096] = [0; 4096];

/// The most pieces of one package: the picture's KL and the picture, and
/// per sound track its KL (with the fill before it), its samples and its
/// silence, and the closing fill (§9.2).
pub const MAX_PIECES: usize = 3 * MAX_SOUND_TRACKS + 3;

/// The KL and fill scratch: the picture's KL, the first sound KL, then for
/// each later track an 85-byte slot for the fill before it and its KL, and
/// a 65-byte slot for the closing fill: 105 + 85 (T − 1) bytes (§9.2).
const SCRATCH: usize = 105 + 85 * (MAX_SOUND_TRACKS - 1);

/// The most one-picture relabel fields (§3.4).
const RELABELS: usize = 6;

/// A piece of an OP1a content package, in wire order (§2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
  /// The writer's own bytes: the fill closing the element before, and the
  /// key and length of the element after.
  Own(&'a [u8]),
  /// The package's picture: F bytes, the caller's.
  Picture,
  /// `samples` of the caller's samples for sound track `track`.
  Sound {
    /// The sound track, in wire order, 0 first.
    track: u8,
    /// The samples, each BlockAlign bytes.
    samples: u32,
  },
  /// `samples` of silence for sound track `track`, written from [`ZEROS`].
  Silence {
    /// The sound track, in wire order, 0 first.
    track: u8,
    /// The samples, each BlockAlign bytes.
    samples: u32,
  },
}

/// The pieces of one package, borrowed from the writer, in wire order.
#[derive(Clone, Copy, Debug)]
pub struct Pieces<'a> {
  items: [Piece<'a>; MAX_PIECES],
  len: u8,
}

impl<'a> Pieces<'a> {
  /// The pieces, in wire order.
  pub fn as_slice(&self) -> &[Piece<'a>] {
    &self.items[..self.len as usize]
  }

  fn push(&mut self, p: Piece<'a>) {
    self.items[self.len as usize] = p;
    self.len += 1;
  }
}

impl<'a> IntoIterator for Pieces<'a> {
  type Item = Piece<'a>;
  type IntoIter = core::iter::Take<core::array::IntoIter<Piece<'a>, MAX_PIECES>>;

  fn into_iter(self) -> Self::IntoIter {
    self.items.into_iter().take(self.len as usize)
  }
}

/// What finish yields (§3.2): the tail, written at Z where the cursor
/// already is, and the two runs rewritten in place, in the order they are
/// written: run 2 (the body pack, and in OP-Atom the clip's KL) at H, then
/// run 1 (the header partition) at 0.
#[derive(Clone, Copy, Debug)]
pub struct Finish<'a> {
  /// The footer pack, the index segment and the RIP.
  pub tail: &'a [u8],
  /// `(offset, bytes)`: run 2 at H, then run 1 at 0.
  pub runs: [(u64, &'a [u8]); 2],
}

/// The core's writer: one file, from its head to its tail.
#[derive(Debug)]
pub struct Writer {
  shape: Shape,
  /// The head, H + B bytes, then the tail once finish has written it; its
  /// capacity is the one reservation.
  buf: Vec<u8>,
  /// The field map: the base fields in file order, then the relabel
  /// fields in file order. 14 + 5T ≤ 94 in OP1a, 12 + 6 in OP-Atom.
  map: [Field; MAX_FIELDS],
  base: u8,
  relabels: u8,
  scratch: [u8; SCRATCH],
  /// u: the pictures admitted (OP1a).
  admitted: u64,
  /// w: the packages yielded (OP1a).
  written: u64,
  /// The clip's value so far, in bytes (OP-Atom).
  clip: u64,
  finished: bool,
}

/// The writer's reservation as open and finish write it, recording the
/// fields open marks.
struct Image<'w> {
  buf: &'w mut Vec<u8>,
  base: [Field; MAX_FIELDS],
  relabel: [Field; RELABELS],
  fields: (u8, u8),
}

impl Out for Image<'_> {
  fn put(&mut self, bytes: &[u8]) {
    // Within the reservation: never a reallocation (§9.1).
    debug_assert!(self.buf.len() + bytes.len() <= self.buf.capacity());
    self.buf.extend_from_slice(bytes);
  }
  fn len(&self) -> u64 {
    self.buf.len() as u64
  }
  fn patch(&mut self, at: u64, bytes: &[u8]) {
    let at = at as usize;
    self.buf[at..at + bytes.len()].copy_from_slice(bytes);
  }
  fn mark(&mut self, at: u64, width: u8, meaning: Meaning) {
    let f = Field::new(at, width, meaning);
    if matches!(meaning, Meaning::Relabel(_)) {
      self.relabel[self.fields.1 as usize] = f;
      self.fields.1 += 1;
    } else {
      self.base[self.fields.0 as usize] = f;
      self.fields.0 += 1;
    }
  }
}

impl Writer {
  /// Makes the one reservation, the head and the tail (§9.1), and writes
  /// the head as open leaves it: header status 01, body status 03, each
  /// Footer 0, every Duration −1, every ContainerDuration 0 and the clip
  /// length 0.
  pub fn open(plan: Plan<'_>) -> Result<Self, AllocError> {
    let shape = plan.shape;
    let bytes = shape.reservation() as usize;
    let mut buf = Vec::new();
    buf
      .try_reserve_exact(bytes)
      .map_err(|_| AllocError { bytes })?;
    let blank = Field::new(0, 0, Meaning::ClipLength);
    let mut image = Image {
      buf: &mut buf,
      base: [blank; MAX_FIELDS],
      relabel: [blank; RELABELS],
      fields: (0, 0),
    };
    header::header_partition(&mut image, &plan);
    header::body_pack(&mut image, &plan, true);
    let (base, relabels) = image.fields;
    debug_assert!(base as usize + relabels as usize <= MAX_FIELDS);
    let mut map = [blank; MAX_FIELDS];
    map[..base as usize].copy_from_slice(&image.base[..base as usize]);
    map[base as usize..(base + relabels) as usize]
      .copy_from_slice(&image.relabel[..relabels as usize]);
    debug_assert_eq!(buf.len() as u64, shape.head_len());
    let mut scratch = [0u8; SCRATCH];
    if shape.pattern == Pattern::Op1a {
      scratch[..20].copy_from_slice(&header::picture_kl(&shape));
    }
    Ok(Self {
      shape,
      buf,
      map,
      base,
      relabels,
      scratch,
      admitted: 0,
      written: 0,
      clip: 0,
      finished: false,
    })
  }

  /// The planned file's numbers.
  pub const fn shape(&self) -> &Shape {
    &self.shape
  }

  /// The head as open writes it: the header partition, the body pack and
  /// in OP-Atom the clip's KL, H + B bytes. The first essence byte follows.
  pub fn head(&self) -> &[u8] {
    &self.buf[..self.shape.head_len() as usize]
  }

  /// u: the pictures admitted (OP1a).
  pub const fn admitted(&self) -> u64 {
    self.admitted
  }

  /// w: the packages yielded (OP1a).
  pub const fn written(&self) -> u64 {
    self.written
  }

  /// The clip's value so far, in bytes (OP-Atom).
  pub const fn clip(&self) -> u64 {
    self.clip
  }

  /// Whether finish has returned its bytes.
  pub const fn finished(&self) -> bool {
    self.finished
  }

  fn live(&self, op1a: bool) -> Result<(), Refusal> {
    if self.finished {
      return Err(Refusal::Misuse(Misuse::Finished));
    }
    if op1a != (self.shape.pattern == Pattern::Op1a) {
      return Err(Refusal::Misuse(Misuse::Pattern));
    }
    Ok(())
  }

  /// OP1a: admits a picture, u + 1, where the final file stays within
  /// 2⁶³ − 1 bytes, L(u + 1) = H + B + (u + 1) · EUBC + tail; otherwise
  /// `FileFull`, and nothing changes (§8.4). A package written later cannot
  /// cross the limit: every package is EUBC bytes.
  pub fn admit_picture(&mut self) -> Result<(), Refusal> {
    self.live(true)?;
    let next = self.admitted.checked_add(1).ok_or(Refusal::FileFull)?;
    match self.shape.file_len(next) {
      Some(l) if l <= MAX_FILE => {
        self.admitted = next;
        Ok(())
      }
      _ => Err(Refusal::FileFull),
    }
  }

  /// OP1a: package w's pieces in wire order, and w + 1 (§§2, 5).
  ///
  /// `supplied[i]` is the number of samples sound track i gives the
  /// package, at most s(w); a shortfall becomes a [`Piece::Silence`].
  /// While writing it is always s(w); only the finish drain passes fewer
  /// (§3.2). The package's picture must have been admitted.
  pub fn unit(&mut self, supplied: &[u32]) -> Result<Pieces<'_>, Refusal> {
    self.live(true)?;
    let t = self.shape.t();
    if supplied.len() != t {
      return Err(Refusal::Misuse(Misuse::Tracks));
    }
    if self.written >= self.admitted {
      return Err(Refusal::Misuse(Misuse::NoPicture));
    }
    let s = self.shape.samples_in(self.written);
    if supplied.iter().any(|&k| k > s) {
      return Err(Refusal::Misuse(Misuse::Samples));
    }
    let m = self.shape.max_samples();
    let fills = self.shape.fills();
    debug_assert!(s == m || s + 1 == m);
    // The package's own bytes, each fill adjacent to the key after it, so
    // that each run is one piece (§9.2).
    let mut runs = [(0usize, 0usize); MAX_SOUND_TRACKS + 1];
    for (i, run) in runs.iter_mut().enumerate().take(t) {
      let start = if i == 0 { 20 } else { 40 + 85 * (i - 1) };
      let mut at = start;
      if i > 0 && fills {
        let ba = self.shape.sound[i - 1].block_align();
        at += fill(&mut self.scratch[at..], s, m, ba);
      }
      let kl = header::sound_kl(&self.shape, i as u8, s);
      self.scratch[at..at + 20].copy_from_slice(&kl);
      *run = (start, at + 20);
    }
    if fills {
      let start = 40 + 85 * (t - 1);
      let ba = self.shape.sound[t - 1].block_align();
      runs[t] = (start, start + fill(&mut self.scratch[start..], s, m, ba));
    }
    let scratch = &self.scratch;
    let mut pieces = Pieces {
      items: [Piece::Picture; MAX_PIECES],
      len: 0,
    };
    pieces.push(Piece::Own(&scratch[..20]));
    pieces.push(Piece::Picture);
    for (i, &k) in supplied.iter().enumerate() {
      let (a, b) = runs[i];
      pieces.push(Piece::Own(&scratch[a..b]));
      let track = i as u8;
      if k > 0 {
        pieces.push(Piece::Sound { track, samples: k });
      }
      if k < s {
        pieces.push(Piece::Silence {
          track,
          samples: s - k,
        });
      }
    }
    if fills {
      let (a, b) = runs[t];
      pieces.push(Piece::Own(&scratch[a..b]));
    }
    self.written += 1;
    Ok(pieces)
  }

  /// OP-Atom: grows the clip by `bytes`, a nonzero number of whole
  /// pictures or whole samples, where its value stays within 2⁵⁶ − 1
  /// bytes; otherwise `ClipFull`, and nothing changes (§5.3).
  pub fn append(&mut self, bytes: u64) -> Result<(), Refusal> {
    self.live(false)?;
    if bytes == 0 || !bytes.is_multiple_of(self.shape.unit) {
      return Err(Refusal::Misuse(Misuse::Length));
    }
    match self.clip.checked_add(bytes) {
      Some(v) if v <= MAX_CLIP => {
        self.clip = v;
        Ok(())
      }
      _ => Err(Refusal::ClipFull),
    }
  }

  /// The edit units the file holds so far: N pictures, or S samples in
  /// sound OP-Atom.
  pub fn units(&self) -> u64 {
    match self.shape.pattern {
      Pattern::Op1a => self.admitted,
      _ => self.clip / self.shape.unit,
    }
  }

  /// Whether the file is a VC-3 OP-Atom file of one picture, relabelled
  /// frame-wrapped at finish (§3.4).
  fn one_picture(&self) -> bool {
    self.shape.pattern == Pattern::Vc3Atom && self.units() == 1
  }

  /// Every field finish changes among the bytes already written, at the
  /// units accepted so far: 14 + 5T in OP1a; 12 in OP-Atom, and 6 more
  /// for one picture (§3.4). The base fields come first, in file order,
  /// then the relabel fields, in file order.
  pub fn field_map(&self) -> &[Field] {
    let n = self.base as usize
      + if self.one_picture() {
        self.relabels as usize
      } else {
        0
      };
    &self.map[..n]
  }

  /// Writes the tail and the final head (§§3.2, 3.4), and yields them. In
  /// OP1a every admitted picture's package must have been yielded first
  /// (the drain, §3.2), else `Undrained`; `Empty` where no edit unit was
  /// accepted. Once it has succeeded it yields the same bytes again.
  pub fn finish(&mut self) -> Result<Finish<'_>, Fault> {
    let n = self.units();
    if !self.finished {
      if n == 0 {
        return Err(Fault::Empty);
      }
      if self.shape.pattern == Pattern::Op1a && self.written != self.admitted {
        return Err(Fault::Undrained {
          written: self.written,
          admitted: self.admitted,
        });
      }
      self.close(n);
    }
    let h = self.shape.header as usize;
    let head = self.shape.head_len() as usize;
    Ok(Finish {
      tail: &self.buf[head..],
      runs: [(h as u64, &self.buf[h..head]), (0, &self.buf[..h])],
    })
  }

  fn close(&mut self, n: u64) {
    let shape = self.shape;
    let head = shape.head_len();
    let z = head + n * shape.unit;
    let one = self.one_picture();
    // The timecode track's Duration counts frames at the edit rate; in
    // sound OP-Atom the essence counts samples (§§6, 7).
    let timecode_id = match shape.pattern {
      Pattern::Op1a => shape.t() as u8 + 2,
      _ => 2,
    };
    let timecode = match shape.pattern {
      Pattern::SoundAtom => cadence::timecode_frames(shape.rate, n) as u64,
      _ => n,
    };
    let fields = self.field_map().len();
    for i in 0..fields {
      let f = self.map[i];
      let at = f.offset as usize;
      let b = &mut self.buf;
      match f.meaning {
        Meaning::Status(_) => b[at] = 0x04,
        Meaning::Footer(_) => b[at..at + 8].copy_from_slice(&z.to_be_bytes()),
        Meaning::Duration { track, .. } => {
          let v = if track == timecode_id { timecode } else { n };
          b[at..at + 8].copy_from_slice(&v.to_be_bytes());
        }
        Meaning::ContainerDuration(_) => b[at..at + 8].copy_from_slice(&n.to_be_bytes()),
        Meaning::ClipLength => b[at..at + 7].copy_from_slice(&self.clip.to_be_bytes()[1..]),
        Meaning::Relabel(Relabel::TrackNumber) => {
          b[at..at + 4].copy_from_slice(&[0x15, 0x01, 0x0C, 0x01]);
        }
        Meaning::Relabel(Relabel::ElementKey) => b[at] = 0x0C,
        Meaning::Relabel(_) => b[at] = 0x01,
      }
    }
    let plan = Plan {
      shape,
      company: "",
      product: "",
      version: "",
    };
    let blank = Field::new(0, 0, Meaning::ClipLength);
    let mut tail = Image {
      buf: &mut self.buf,
      base: [blank; MAX_FIELDS],
      relabel: [blank; RELABELS],
      fields: (0, 0),
    };
    header::tail(&mut tail, &plan, z, n, one);
    debug_assert_eq!(self.buf.len() as u64, shape.reservation());
    self.finished = true;
  }

  /// `test-support`: advances the session by `k` edit units without
  /// yielding their bytes, so that a test can reach the limits of §1 with
  /// a sink that records the span instead of storing it. OP1a: u and w by
  /// k, with every admitted package already yielded; OP-Atom: the clip by
  /// k pictures or samples. Returns the bytes the units take, and refuses
  /// as `admit_picture` and `append` do.
  #[cfg(feature = "test-support")]
  pub fn skip_units(&mut self, k: u64) -> Result<u64, Refusal> {
    if self.finished {
      return Err(Refusal::Misuse(Misuse::Finished));
    }
    match self.shape.pattern {
      Pattern::Op1a => {
        if self.written != self.admitted {
          return Err(Refusal::Misuse(Misuse::NoPicture));
        }
        let next = self.admitted.checked_add(k).ok_or(Refusal::FileFull)?;
        match self.shape.file_len(next) {
          Some(l) if l <= MAX_FILE => {}
          _ => return Err(Refusal::FileFull),
        }
        self.admitted = next;
        self.written = next;
        Ok(k * self.shape.unit)
      }
      _ => {
        let bytes = k.checked_mul(self.shape.unit).ok_or(Refusal::ClipFull)?;
        match self.clip.checked_add(bytes) {
          Some(v) if v <= MAX_CLIP => {
            self.clip = v;
            Ok(bytes)
          }
          _ => Err(Refusal::ClipFull),
        }
      }
    }
  }
}

/// Writes a fill (§5.2): its key and a one-byte length, 0 where s = m, else
/// BA and BA zeros, so that the element and its fill keep one size. Returns
/// its length, 17 or 17 + BA.
fn fill(out: &mut [u8], s: u32, m: u32, ba: u32) -> usize {
  out[..16].copy_from_slice(&FILL);
  if s == m {
    out[16] = 0;
    17
  } else {
    let ba = ba as usize;
    out[16] = ba as u8;
    out[17..17 + ba].fill(0);
    17 + ba
  }
}
