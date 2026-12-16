//! What a file is to be: the [`Spec`] `plan` judges, and the names of its
//! refusals (§§1, 2).

/// The operational pattern and what it carries (§1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
  /// OP1a: one VC-3 track and 1 to 16 PCM tracks, frame-wrapped.
  Op1a,
  /// OP-Atom with one VC-3 track, clip-wrapped.
  Vc3Atom,
  /// OP-Atom with one mono PCM track, clip-wrapped.
  SoundAtom,
}

impl Pattern {
  /// The byte E(spec) gives the pattern (§4.3).
  pub(crate) const fn code(self) -> u8 {
    match self {
      Self::Op1a => 1,
      Self::Vc3Atom => 2,
      Self::SoundAtom => 3,
    }
  }
}

/// An edit rate, `num / den` frames a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rate {
  /// The numerator.
  pub num: u32,
  /// The denominator.
  pub den: u32,
}

impl Rate {
  /// `num / den`.
  pub const fn new(num: u32, den: u32) -> Self {
    Self { num, den }
  }

  /// The rate in lowest terms, or `None` where it names no rate.
  pub(crate) const fn reduced(self) -> Option<Self> {
    if self.num == 0 || self.den == 0 {
      return None;
    }
    let mut a = self.num;
    let mut b = self.den;
    while b != 0 {
      let t = a % b;
      a = b;
      b = t;
    }
    Some(Self {
      num: self.num / a,
      den: self.den / a,
    })
  }

  /// One of §1's eight rates, in lowest terms.
  pub(crate) const fn admitted(self) -> Option<Self> {
    match self.reduced() {
      Some(r) => match (r.num, r.den) {
        (24000, 1001)
        | (24, 1)
        | (25, 1)
        | (30000, 1001)
        | (30, 1)
        | (50, 1)
        | (60000, 1001)
        | (60, 1) => Some(r),
        _ => None,
      },
      None => None,
    }
  }

  /// Rounded Timecode Base, ⌊rate + ½⌋ (ST 377-1 B.17 Note 1).
  pub const fn timecode_base(self) -> u32 {
    ((2 * self.num as u64 + self.den as u64) / (2 * self.den as u64)) as u32
  }
}

/// One PCM track of the file: signed, packed, interleaved, little-endian
/// samples at 48 kHz (§1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pcm {
  /// Channels: 1 to 16 in OP1a, 1 in OP-Atom.
  pub channels: u8,
  /// Bits a sample: 16 (`pcm_s16le`) or 24 (`pcm_s24le`).
  pub bits: u8,
}

impl Pcm {
  /// A track of `channels` channels of `bits` bits.
  pub const fn new(channels: u8, bits: u8) -> Self {
    Self { channels, bits }
  }

  /// BlockAlign: channels × bytes a sample (ST 382 §6.5.5).
  pub const fn block_align(self) -> u32 {
    self.channels as u32 * (self.bits as u32).div_ceil(8)
  }
}

/// The colour declarations of the VC-3 track that the file writes only
/// where they are declared (§§4.1, 8.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Colour {
  /// BT.709 primaries declared: 3219 ColorPrimaries_ITU709.
  pub primaries: bool,
  /// Limited range declared: 3304–3306 at the CID's depth.
  pub range: bool,
  /// Co-sited chroma declared: 3303 = 00h.
  pub siting: bool,
}

/// A start timecode label, `hh:mm:ss:ff`, drop frame or not (§7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Timecode {
  /// Hours, below 24.
  pub hours: u8,
  /// Minutes, below 60.
  pub minutes: u8,
  /// Seconds, below 60.
  pub seconds: u8,
  /// Frames, below the Rounded Timecode Base. At 50 and 60 frames a
  /// second this is the expanded per-frame label (§7).
  pub frames: u8,
  /// Drop frame: only at 30000/1001 and 60000/1001.
  pub drop: bool,
}

/// An ST 377-1 §4.3 Timestamp's wire fields, in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Timestamp {
  /// The year, 1 to 32,767 (§1).
  pub year: i16,
  /// The month, 1 to 12.
  pub month: u8,
  /// The day of the month.
  pub day: u8,
  /// The hour, below 24.
  pub hour: u8,
  /// The minute, below 60.
  pub minute: u8,
  /// The second, below 60.
  pub second: u8,
  /// Milliseconds over four, below 250: the Timestamp counts in 4 ms.
  pub quarter_ms: u8,
}

impl Timestamp {
  /// The 8-byte encoding (ST 377-1 §4.3).
  pub(crate) const fn encode(self) -> [u8; 8] {
    let y = self.year.to_be_bytes();
    [
      y[0],
      y[1],
      self.month,
      self.day,
      self.hour,
      self.minute,
      self.second,
      self.quarter_ms,
    ]
  }

  /// Whether the fields name an instant `plan` admits (§2).
  pub(crate) const fn valid(self) -> bool {
    if self.year < 1 || self.month < 1 || self.month > 12 || self.day < 1 {
      return false;
    }
    let y = self.year as i32;
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match self.month {
      2 if leap => 29,
      2 => 28,
      4 | 6 | 9 | 11 => 30,
      _ => 31,
    };
    self.day <= days
      && self.hour < 24
      && self.minute < 60
      && self.second < 60
      && self.quarter_ms < 250
  }
}

/// Which product string a [`Refusal::Text`] names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Text {
  /// Identification 3C01, CompanyName.
  Company,
  /// Identification 3C02, ProductName.
  Product,
  /// Identification 3C04, VersionString.
  Version,
}

/// Everything about a file that changes its bytes, and the window (§2).
#[derive(Clone, Copy, Debug)]
pub struct Spec<'a> {
  /// The pattern.
  pub pattern: Pattern,
  /// The edit rate: one of §1's eight.
  pub rate: Rate,
  /// The VC-3 Compression ID, in OP1a and VC-3 OP-Atom; `None` in sound
  /// OP-Atom.
  pub cid: Option<u32>,
  /// The PCM tracks, in wire order (§2): 1 to 16 in OP1a, one mono track
  /// in sound OP-Atom, none in VC-3 OP-Atom.
  pub sound: &'a [Pcm],
  /// The VC-3 track's colour declarations.
  pub colour: Colour,
  /// The Material Package's start timecode label.
  pub start: Timecode,
  /// The identity seed (§4.3). One seed per file.
  pub seed: [u8; 16],
  /// The instant the file states as its creation, on the 4 ms grid.
  pub created: Timestamp,
  /// Identification 3C01: 1 to 32,767 bytes of UTF-8 without U+0000.
  pub company: &'a str,
  /// Identification 3C02, likewise.
  pub product: &'a str,
  /// Identification 3C04, likewise.
  pub version: &'a str,
  /// W, the window in edit units (OP1a; OP-Atom reads none): at least 2.
  pub window: u64,
}

/// A use of the writer out of its order: a fault of the caller of the
/// core (the adapter), never of the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Misuse {
  /// A method of the other pattern: `admit_picture` and `unit` are
  /// OP1a's, `append` OP-Atom's.
  Pattern,
  /// `unit` with no admitted picture left to write.
  NoPicture,
  /// `unit` given a count for other than each sound track.
  Tracks,
  /// `unit` given more samples than the package carries.
  Samples,
  /// `append` given no bytes, or bytes of no whole unit.
  Length,
  /// A call after `finish`.
  Finished,
}

/// A refusal by name (§1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Refusal {
  /// The edit rate is none of §1's eight (policy).
  EditRate,
  /// The CID is none of §1's ten (policy).
  Vc3Cid {
    /// The CID given.
    cid: u32,
  },
  /// CIDs 1241–1243 at a rate other than 25 and 30000/1001 (policy).
  InterlacedRate,
  /// A start label out of range, drop frame at a rate without it, or a
  /// dropped label (exact, §7).
  Timecode,
  /// `created` names no instant of years 1 to 32,767 (§§1, 2).
  Created,
  /// A product string empty, over 32,767 bytes, or holding U+0000
  /// (policy, §1).
  Text {
    /// The string.
    which: Text,
  },
  /// The tracks make none of §1's patterns (policy).
  Pattern,
  /// A sound track's bits are neither 16 nor 24 (policy).
  PcmCodec {
    /// The wire track (0 for the first sound track).
    track: u8,
  },
  /// A sound track's channels are outside 1 to 16, or not 1 in OP-Atom
  /// (policy).
  Channels {
    /// The wire track (0 for the first sound track).
    track: u8,
  },
  /// W below 2, or a size it implies past `isize::MAX` (§8.4).
  Window {
    /// The window given.
    w: u64,
  },
  /// The picture would take the file past 2⁶³ − 1 bytes (policy, §8.4).
  FileFull,
  /// The clip would pass 2⁵⁶ − 1 bytes (exact, §5.3).
  ClipFull,
  /// The core was called out of its order.
  Misuse(Misuse),
}

/// A fault at finish (§3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Fault {
  /// No edit unit was accepted (ST 379-2 §8.4.2).
  Empty,
  /// OP1a packages are still to be written: the drain did not run.
  Undrained {
    /// Packages written.
    written: u64,
    /// Pictures admitted.
    admitted: u64,
  },
}

/// The one reservation could not be had (§9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AllocError {
  /// The bytes asked for.
  pub bytes: usize,
}

impl core::fmt::Display for Refusal {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::EditRate => f.write_str("the edit rate is not one stage 1 carries"),
      Self::Vc3Cid { cid } => write!(f, "VC-3 CID {cid} is not one stage 1 carries"),
      Self::InterlacedRate => {
        f.write_str("an interlaced CID at a rate other than 25 or 30000/1001")
      }
      Self::Timecode => f.write_str("the start timecode label is not valid at this rate"),
      Self::Created => f.write_str("the creation time is not a valid instant of years 1 to 32767"),
      Self::Text { which } => write!(f, "the {which:?} string is empty, too long or holds U+0000"),
      Self::Pattern => f.write_str("the tracks make no pattern stage 1 carries"),
      Self::PcmCodec { track } => write!(f, "sound track {track} is neither 16 nor 24 bits"),
      Self::Channels { track } => {
        write!(f, "sound track {track} has a channel count stage 1 refuses")
      }
      Self::Window { w } => write!(f, "window {w} is below 2 or too large to hold"),
      Self::FileFull => f.write_str("the picture would take the file past 2^63 - 1 bytes"),
      Self::ClipFull => f.write_str("the clip would pass 2^56 - 1 bytes"),
      Self::Misuse(m) => write!(f, "the writer was called out of order: {m:?}"),
    }
  }
}

impl core::fmt::Display for Fault {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::Empty => f.write_str("no edit unit was written"),
      Self::Undrained { written, admitted } => {
        write!(
          f,
          "{written} packages written of {admitted} pictures admitted"
        )
      }
    }
  }
}

impl core::fmt::Display for AllocError {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "could not reserve {} bytes", self.bytes)
  }
}

impl core::error::Error for Refusal {}
impl core::error::Error for Fault {}
impl core::error::Error for AllocError {}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rates() {
    assert_eq!(Rate::new(50, 2).admitted(), Some(Rate::new(25, 1)));
    assert_eq!(Rate::new(48, 1).admitted(), None);
    assert_eq!(Rate::new(25, 0).admitted(), None);
    assert_eq!(Rate::new(0, 1).admitted(), None);
    assert_eq!(Rate::new(30000, 1001).timecode_base(), 30);
    assert_eq!(Rate::new(60000, 1001).timecode_base(), 60);
    assert_eq!(Rate::new(24000, 1001).timecode_base(), 24);
    assert_eq!(Rate::new(25, 1).timecode_base(), 25);
  }

  #[test]
  fn timestamps() {
    let t = |year, month, day| Timestamp {
      year,
      month,
      day,
      hour: 0,
      minute: 0,
      second: 0,
      quarter_ms: 0,
    };
    assert!(t(1, 1, 1).valid());
    assert!(t(2000, 2, 29).valid());
    assert!(!t(1900, 2, 29).valid());
    assert!(t(2024, 2, 29).valid());
    assert!(!t(2023, 2, 29).valid());
    assert!(!t(0, 1, 1).valid());
    assert!(!t(-1, 1, 1).valid());
    assert!(t(32767, 12, 31).valid());
    assert!(!t(2026, 4, 31).valid());
    assert!(!t(2026, 13, 1).valid());
    assert!(!t(2026, 0, 1).valid());
    assert!(!t(2026, 1, 0).valid());
    let mut x = t(2026, 1, 1);
    x.quarter_ms = 250;
    assert!(!x.valid());
    x.quarter_ms = 249;
    x.hour = 23;
    x.minute = 59;
    x.second = 59;
    assert!(x.valid());
    x.second = 60;
    assert!(!x.valid());
    assert_eq!(t(2026, 12, 10).encode(), [0x07, 0xEA, 12, 10, 0, 0, 0, 0]);
  }
}
