//! Universal labels and keys, each typed again for the reader as the
//! clause prints it: dotted hex, parsed at compile time. Nothing here
//! comes from the writer.

/// A 16-byte SMPTE UL or key.
pub type Ul = [u8; 16];

/// Parses `"06.0E.2B.34…"`: sixteen two-digit hex bytes and fifteen dots.
pub const fn ul(s: &str) -> Ul {
  let b = s.as_bytes();
  assert!(b.len() == 47, "a UL is 16 dotted bytes");
  let mut out = [0u8; 16];
  let mut i = 0;
  while i < 16 {
    out[i] = (nibble(b[3 * i]) << 4) | nibble(b[3 * i + 1]);
    if i < 15 {
      assert!(b[3 * i + 2] == b'.', "dotted");
    }
    i += 1;
  }
  out
}

const fn nibble(c: u8) -> u8 {
  match c {
    b'0'..=b'9' => c - b'0',
    b'A'..=b'F' => c - b'A' + 10,
    b'a'..=b'f' => c - b'a' + 10,
    _ => panic!("hex digit"),
  }
}

/// Whether two ULs are equal but for byte 8, the register version, which
/// a reader ignores when it recognises a label (ST 377-1 §6.3.3 for the
/// fill key).
pub fn same_but_version(a: &Ul, b: &Ul) -> bool {
  a[..7] == b[..7] && a[8..] == b[8..]
}

/// The dotted form, for messages.
pub fn dotted(u: &[u8]) -> String {
  let mut s = String::new();
  for (i, b) in u.iter().enumerate() {
    if i > 0 {
      s.push('.');
    }
    s.push_str(&format!("{b:02X}"));
  }
  s
}

// ---- keys (ST 377-1 §§6, 7, 9, 11, 12; ST 379-2 §10.1) ----

/// A partition pack's key, less its kind (byte 14) and status (byte 15).
pub const PACK_PREFIX: [u8; 13] = [
  0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01,
];
/// The primer pack (ST 377-1 §9.2).
pub const PRIMER: Ul = ul("06.0E.2B.34.02.05.01.01.0D.01.02.01.01.05.01.00");
/// The random index pack (ST 377-1 §12).
pub const RIP: Ul = ul("06.0E.2B.34.02.05.01.01.0D.01.02.01.01.11.01.00");
/// The index table segment (ST 377-1 §11.2).
pub const INDEX: Ul = ul("06.0E.2B.34.02.53.01.01.0D.01.02.01.01.10.01.00");
/// The KLV fill item (ST 377-1 §6.3.3), byte 8 being 01 or 02.
pub const FILL: Ul = ul("06.0E.2B.34.01.01.01.02.03.01.02.10.01.00.00.00");
/// A header set's key, less its class bytes 14–15 (ST 377-1 §9.6.1).
pub const SET_PREFIX: [u8; 13] = [
  0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53, 0x01, 0x01, 0x0D, 0x01, 0x01, 0x01, 0x01,
];
/// A generic container element key, less its item, count, type and
/// number bytes (ST 379-2 §10.1).
pub const ELEMENT_PREFIX: [u8; 12] = [
  0x06, 0x0E, 0x2B, 0x34, 0x01, 0x02, 0x01, 0x01, 0x0D, 0x01, 0x03, 0x01,
];

/// Set classes, key bytes 14–15 (ST 377-1 Tables 16–17; ST 382 A.2).
pub mod class {
  /// Preface.
  pub const PREFACE: [u8; 2] = [0x01, 0x2F];
  /// Identification.
  pub const IDENTIFICATION: [u8; 2] = [0x01, 0x30];
  /// ContentStorage.
  pub const CONTENT_STORAGE: [u8; 2] = [0x01, 0x18];
  /// EssenceContainerData.
  pub const ECD: [u8; 2] = [0x01, 0x23];
  /// Material Package.
  pub const MATERIAL: [u8; 2] = [0x01, 0x36];
  /// Source Package (the File Package).
  pub const SOURCE: [u8; 2] = [0x01, 0x37];
  /// Timeline Track.
  pub const TRACK: [u8; 2] = [0x01, 0x3B];
  /// Sequence.
  pub const SEQUENCE: [u8; 2] = [0x01, 0x0F];
  /// SourceClip.
  pub const SOURCE_CLIP: [u8; 2] = [0x01, 0x11];
  /// Timecode component.
  pub const TIMECODE: [u8; 2] = [0x01, 0x14];
  /// Multiple Descriptor.
  pub const MULTIPLE: [u8; 2] = [0x01, 0x44];
  /// CDCI descriptor.
  pub const CDCI: [u8; 2] = [0x01, 0x28];
  /// Wave audio descriptor.
  pub const WAVE: [u8; 2] = [0x01, 0x48];
}

// ---- labels (design §4.2, each checked there against the register) ----

/// MXFOP1aSingleItemSinglePackageMultiTrackStreamInternal (ST 378 §6.4).
pub const OP1A: Ul = ul("06.0E.2B.34.04.01.01.01.0D.01.02.01.01.01.09.00");
/// MXFOPAtom1Track1SourceClip (ST 390 Table 3).
pub const OP_ATOM: Ul = ul("06.0E.2B.34.04.01.01.02.0D.01.02.01.10.00.00.00");
/// MXFGCFrameWrappedVC3Pictures (ST 2019-4 Table 2).
pub const VC3_FRAME: Ul = ul("06.0E.2B.34.04.01.01.0A.0D.01.03.01.02.11.01.00");
/// MXFGCClipWrappedVC3Pictures.
pub const VC3_CLIP: Ul = ul("06.0E.2B.34.04.01.01.0A.0D.01.03.01.02.11.02.00");
/// MXFGCFrameWrappedBroadcastWaveAudioData (ST 382 Table 6).
pub const WAVE_FRAME: Ul = ul("06.0E.2B.34.04.01.01.01.0D.01.03.01.02.06.01.00");
/// MXFGCClipWrappedBroadcastWaveAudioData.
pub const WAVE_CLIP: Ul = ul("06.0E.2B.34.04.01.01.01.0D.01.03.01.02.06.02.00");
/// MXFGCGenericEssenceMultipleMappings (ST 377-1 F.3).
pub const MULTIPLE: Ul = ul("06.0E.2B.34.04.01.01.03.0D.01.03.01.02.7F.01.00");
/// TransferCharacteristic_ITU709 (ST 2019-4 Table 5).
pub const TRANSFER_709: Ul = ul("06.0E.2B.34.04.01.01.01.04.01.01.01.01.02.00.00");
/// CodingEquations_ITU709.
pub const CODING_709: Ul = ul("06.0E.2B.34.04.01.01.01.04.01.01.01.02.02.00.00");
/// ColorPrimaries_ITU709.
pub const PRIMARIES_709: Ul = ul("06.0E.2B.34.04.01.01.06.04.01.01.01.03.03.00.00");
/// PictureEssenceTrack.
pub const DD_PICTURE: Ul = ul("06.0E.2B.34.04.01.01.01.01.03.02.02.01.00.00.00");
/// SoundEssenceTrack.
pub const DD_SOUND: Ul = ul("06.0E.2B.34.04.01.01.01.01.03.02.02.02.00.00.00");
/// SMPTE12MTimecodeTrackInactiveUserBits.
pub const DD_TIMECODE: Ul = ul("06.0E.2B.34.04.01.01.01.01.03.02.01.01.00.00.00");

/// SMPTEVC3ID<cid> (ST 2019-4 Table 3): byte 14 is CID − 1234.
pub fn vc3_coding(cid: u32) -> Ul {
  let mut u = ul("06.0E.2B.34.04.01.01.0A.04.01.02.02.71.00.00.00");
  u[13] = (cid - 1234) as u8;
  u
}

/// The ProductUID every stage-1 file states (design §4.1).
pub const PRODUCT_UID: [u8; 16] = ul("01.65.86.50.3D.DE.56.CB.9D.6C.BD.BB.D7.09.60.BC");

/// The identity namespace (design §4.3).
pub const NS: [u8; 16] = ul("6D.EF.D6.76.12.B5.44.8F.AA.62.0F.37.AC.97.E0.AB");
