//! The field map: every byte range finish changes among the bytes
//! already written (§3.4).

/// A partition pack the head holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pack {
  /// The header partition pack, at 0.
  Header,
  /// The body partition pack, at H.
  Body,
}

/// A package of the header metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Package {
  /// The Material Package.
  Material,
  /// The File Package (the top-level source package).
  File,
}

/// Which set of a track holds a Duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetKind {
  /// The track's Sequence.
  Sequence,
  /// The Sequence's one component: a SourceClip or a Timecode component.
  Component,
}

/// An essence descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Descriptor {
  /// OP1a's Multiple Descriptor.
  Multiple,
  /// The CDCI descriptor of the VC-3 track.
  Picture,
  /// The Wave descriptor of sound track `i` in wire order.
  Sound(u8),
}

/// One of the six places a one-picture VC-3 OP-Atom file is relabelled
/// frame-wrapped at finish (§3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relabel {
  /// The header pack's essence container label, byte 15: 02 → 01.
  HeaderPack,
  /// The Preface's 3B0A label, byte 15: 02 → 01.
  Preface,
  /// The CDCI's 3004 label, byte 15: 02 → 01.
  Descriptor,
  /// The File Package picture track's 4804: 15.01.0D.01 → 15.01.0C.01.
  TrackNumber,
  /// The body pack's essence container label, byte 15: 02 → 01.
  BodyPack,
  /// The clip's element key, byte 15: 0D → 0C.
  ElementKey,
}

/// What a mapped field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Meaning {
  /// A pack's status, key byte 14: 01 or 03 at open, 04 final.
  Status(Pack),
  /// A pack's FooterPartition: 0 at open, Z final.
  Footer(Pack),
  /// A Duration (0202): −1 at open, N, S or the timecode's final.
  Duration {
    /// The package.
    package: Package,
    /// The track's ID (at most 18 in stage 1).
    track: u8,
    /// The Sequence or its component.
    set: SetKind,
  },
  /// A descriptor's ContainerDuration (3002): 0 at open, N or S final.
  ContainerDuration(Descriptor),
  /// The OP-Atom clip's 7-byte length: 0 at open, the clip's bytes final.
  ClipLength,
  /// A one-picture relabel field (§3.4).
  Relabel(Relabel),
}

/// A field finish changes: its offset in the file, its width in bytes and
/// its meaning. 16 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Field {
  /// The first byte's offset in the file.
  pub offset: u64,
  /// The width in bytes.
  pub width: u8,
  /// What it holds.
  pub meaning: Meaning,
}

/// The most fields a map holds: 14 + 5T at T = 16 in OP1a.
#[cfg(feature = "alloc")]
pub(crate) const MAX_FIELDS: usize = 94;
