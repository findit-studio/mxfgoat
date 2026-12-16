//! The strict reader mxfgoat's tests hold its files to (design §10.4):
//! the file laws L1–L7, L9 and L10, each clause typed in again from the
//! SMPTE text and the design, sharing no code with the writer, so that a
//! wrong constant has to be wrong twice to pass.
//!
//! [`check`] judges a finished file against what the test asked for (an
//! [`Expect`]) and, where the test gives them, its inputs (L5's
//! extraction). [`rewrites`] judges finish's rewrites (L9) from the image
//! the sink held when finish was called and the final file.
//! [`model::predict`] is L3's closed world: every byte outside the
//! essence payload, predicted from the expectation alone.

pub mod digest;
pub mod klv;
pub mod laws;
pub mod model;
pub mod tags;
pub mod timecode;
pub mod ul;
pub mod vc3;

pub use laws::{Report, Session, check, rewrites};
pub use timecode::Label;

/// The operational pattern a file is expected to have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
  /// OP1a: VC-3 and 1 to 16 PCM tracks, frame-wrapped.
  Op1a,
  /// OP-Atom, one VC-3 track, clip-wrapped (frame-wrapped at one picture).
  Vc3Atom,
  /// OP-Atom, one mono PCM track, clip-wrapped.
  SoundAtom,
}

/// The `created` instant, as the Timestamp's fields (ST 377-1 §4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Created {
  /// Year.
  pub year: i16,
  /// Month.
  pub month: u8,
  /// Day.
  pub day: u8,
  /// Hour.
  pub hour: u8,
  /// Minute.
  pub minute: u8,
  /// Second.
  pub second: u8,
  /// Milliseconds / 4.
  pub quarter_ms: u8,
}

impl Created {
  /// The 8 wire bytes.
  pub fn bytes(&self) -> [u8; 8] {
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
}

/// What a test asked of a file: the spec it gave the writer and the edit
/// units the session accepted.
#[derive(Clone, Debug)]
pub struct Expect<'a> {
  /// The pattern.
  pub pattern: Pattern,
  /// The edit rate, in lowest terms.
  pub rate: (u32, u32),
  /// The CID, where the file has a picture.
  pub cid: Option<u32>,
  /// Each sound track in wire order: (channels, bits).
  pub sound: &'a [(u8, u8)],
  /// The start label.
  pub start: Label,
  /// The colour declarations: primaries, range, siting.
  pub colour: (bool, bool, bool),
  /// The identity seed.
  pub seed: [u8; 16],
  /// `created`.
  pub created: Created,
  /// Company, product and version.
  pub strings: (&'a str, &'a str, &'a str),
  /// N pictures, or S samples in sound OP-Atom.
  pub units: u64,
}

/// The inputs a session wrote, for L5's extraction clause.
pub trait Inputs {
  /// Picture `n` as given.
  fn picture(&self, n: u64) -> Vec<u8>;
  /// Sound track `track`'s samples `from .. from + count`, each
  /// BlockAlign bytes, with silence past the samples the session took.
  fn sound(&self, track: usize, from: u64, count: u64) -> Vec<u8>;
}

/// A law.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
  /// KLV.
  L1,
  /// Partitions.
  L2,
  /// Sets.
  L3,
  /// OP and labels.
  L4,
  /// Essence and index.
  L5,
  /// Durations.
  L6,
  /// Identity.
  L7,
  /// Rewrites.
  L9,
  /// Timecode.
  L10,
}

/// A law the file breaks, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
  /// The law.
  pub law: Law,
  /// What is wrong, naming the clause and, for the closed world, the class
  /// of the first differing byte.
  pub what: String,
}

impl core::fmt::Display for Failure {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{:?}: {}", self.law, self.what)
  }
}

impl std::error::Error for Failure {}

pub(crate) fn fail<T>(law: Law, what: impl Into<String>) -> Result<T, Failure> {
  Err(Failure {
    law,
    what: what.into(),
  })
}
