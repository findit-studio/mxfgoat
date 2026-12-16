//! SHA-1 (FIPS 180-4) and name-based UUIDs, version 5 (RFC 9562 §5.5).
//!
//! The core has no dependencies, so it carries its own SHA-1: the
//! identities of §4.3 are UUIDv5 values, and `D` is the SHA-1 of the
//! spec's encoding. Streaming, so that the encoding of a spec, whose
//! strings may each be 32,767 bytes, is hashed without a buffer.

/// A streaming SHA-1.
#[derive(Clone, Debug)]
pub(crate) struct Sha1 {
  state: [u32; 5],
  block: [u8; 64],
  filled: usize,
  length: u64,
}

impl Sha1 {
  pub(crate) const fn new() -> Self {
    Self {
      state: [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
      ],
      block: [0; 64],
      filled: 0,
      length: 0,
    }
  }

  pub(crate) fn update(&mut self, mut data: &[u8]) {
    self.length = self.length.wrapping_add(data.len() as u64);
    if self.filled > 0 {
      let take = (64 - self.filled).min(data.len());
      self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
      self.filled += take;
      data = &data[take..];
      if self.filled < 64 {
        return;
      }
      let block = self.block;
      self.compress(&block);
      self.filled = 0;
    }
    let mut blocks = data.chunks_exact(64);
    for block in &mut blocks {
      let mut b = [0u8; 64];
      b.copy_from_slice(block);
      self.compress(&b);
    }
    let rest = blocks.remainder();
    self.block[..rest.len()].copy_from_slice(rest);
    self.filled = rest.len();
  }

  pub(crate) fn finish(mut self) -> [u8; 20] {
    let bits = self.length.wrapping_mul(8);
    // The padding: 80h, zeros to 56 mod 64, the length in bits.
    let mut pad = [0u8; 72];
    pad[0] = 0x80;
    let zeros = (55 + 64 - self.filled) % 64;
    pad[1 + zeros..9 + zeros].copy_from_slice(&bits.to_be_bytes());
    self.update(&pad[..9 + zeros]);
    debug_assert_eq!(self.filled, 0);
    let mut out = [0u8; 20];
    for (chunk, word) in out.chunks_exact_mut(4).zip(self.state) {
      chunk.copy_from_slice(&word.to_be_bytes());
    }
    out
  }

  fn compress(&mut self, block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for (i, chunk) in block.chunks_exact(4).enumerate() {
      w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for i in 16..80 {
      w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = self.state;
    macro_rules! rounds {
      ($range:expr, $k:expr, $f:expr) => {
        for &wi in &w[$range] {
          let f: u32 = $f(b, c, d);
          let t = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add($k)
            .wrapping_add(wi);
          e = d;
          d = c;
          c = b.rotate_left(30);
          b = a;
          a = t;
        }
      };
    }
    rounds!(0..20, 0x5A82_7999, |b: u32, c: u32, d: u32| (b & c)
      | (!b & d));
    rounds!(20..40, 0x6ED9_EBA1, |b: u32, c: u32, d: u32| b ^ c ^ d);
    rounds!(40..60, 0x8F1B_BCDC, |b: u32, c: u32, d: u32| (b & c)
      | (b & d)
      | (c & d));
    rounds!(60..80, 0xCA62_C1D6, |b: u32, c: u32, d: u32| b ^ c ^ d);
    for (s, v) in self.state.iter_mut().zip([a, b, c, d, e]) {
      *s = s.wrapping_add(v);
    }
  }
}

/// The name space of every identity this writer derives (§4.3).
pub(crate) const NS: [u8; 16] = [
  0x6d, 0xef, 0xd6, 0x76, 0x12, 0xb5, 0x44, 0x8f, 0xaa, 0x62, 0x0f, 0x37, 0xac, 0x97, 0xe0, 0xab,
];

/// Turns the first 16 bytes of a SHA-1 over `NS ‖ name` into a UUID of
/// version 5 and variant 10b.
pub(crate) fn uuid5_finish(hash: [u8; 20]) -> [u8; 16] {
  let mut out = [0u8; 16];
  out.copy_from_slice(&hash[..16]);
  out[6] = (out[6] & 0x0F) | 0x50;
  out[8] = (out[8] & 0x3F) | 0x80;
  out
}

/// `UUIDv5(NS, name)` for a name given whole.
#[cfg(test)]
pub(crate) fn uuid5(name: &[u8]) -> [u8; 16] {
  let mut h = Sha1::new();
  h.update(&NS);
  h.update(name);
  uuid5_finish(h.finish())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn hex(bytes: &[u8]) -> [u8; 40] {
    let mut out = [0u8; 40];
    for (i, b) in bytes.iter().enumerate() {
      out[2 * i] = b"0123456789abcdef"[(b >> 4) as usize];
      out[2 * i + 1] = b"0123456789abcdef"[(b & 15) as usize];
    }
    out
  }

  fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = Sha1::new();
    h.update(data);
    h.finish()
  }

  // RFC 3174 §7.3's tests: the first, second and fourth.
  #[test]
  fn rfc3174_vectors() {
    assert_eq!(
      &hex(&sha1(b"abc")),
      b"a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
      &hex(&sha1(
        b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
      )),
      b"84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
    let mut h = Sha1::new();
    for _ in 0..10 {
      h.update(b"0123456701234567012345670123456701234567012345670123456701234567");
    }
    assert_eq!(
      &hex(&h.finish()),
      b"dea356a2cddd90c7a7ecedc5ebb563934f460452"
    );
  }

  // RFC 3174 §7.3's third: a million calls, too slow for Miri.
  #[test]
  #[cfg_attr(miri, ignore)]
  fn rfc3174_million() {
    let mut h = Sha1::new();
    for _ in 0..1_000_000 {
      h.update(b"a");
    }
    assert_eq!(
      &hex(&h.finish()),
      b"34aa973cd4c4daa4f61eeb2bdbad27316534016f"
    );
  }

  #[test]
  fn empty_and_block_edges() {
    assert_eq!(
      &hex(&sha1(b"")),
      b"da39a3ee5e6b4b0d3255bfef95601890afd80709"
    );
    // 55, 56 and 64 bytes: the padding's three cases.
    assert_eq!(
      &hex(&sha1(&[b'a'; 55])),
      b"c1c8bbdc22796e28c0e15163d20899b65621d65a"
    );
    assert_eq!(
      &hex(&sha1(&[b'a'; 56])),
      b"c2db330f6083854c99d4b5bfb6e8f29f201be699"
    );
    assert_eq!(
      &hex(&sha1(&[b'a'; 64])),
      b"0098ba824b5c16427bd7a1122a5a442a25ec644d"
    );
  }

  // §4.1: ProductUID is UUIDv5(NS, "mxfgoat-product"), whose value the
  // design states; Python's `uuid.uuid5` gives the same.
  #[test]
  fn product_uid() {
    assert_eq!(
      uuid5(b"mxfgoat-product"),
      [
        0x01, 0x65, 0x86, 0x50, 0x3d, 0xde, 0x56, 0xcb, 0x9d, 0x6c, 0xbd, 0xbb, 0xd7, 0x09, 0x60,
        0xbc
      ]
    );
  }
}
