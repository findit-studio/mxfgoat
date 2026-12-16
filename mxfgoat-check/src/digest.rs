//! SHA-1 (FIPS 180-4 §6.1), written again for the reader: the identity
//! law (L7) recomputes the writer's UUIDs, and the tests compare files by
//! digest. It shares no code with the writer's.

/// The SHA-1 digest of `data`.
pub fn sha1(data: &[u8]) -> [u8; 20] {
  let mut state = Sha1::default();
  state.write(data);
  state.digest()
}

/// The digest's lowercase hex.
pub fn hex(digest: &[u8]) -> String {
  const DIGITS: &[u8; 16] = b"0123456789abcdef";
  let mut s = String::with_capacity(2 * digest.len());
  for b in digest {
    s.push(DIGITS[(b >> 4) as usize] as char);
    s.push(DIGITS[(b & 15) as usize] as char);
  }
  s
}

/// A streaming SHA-1.
#[derive(Clone)]
pub struct Sha1 {
  h: [u32; 5],
  pending: Vec<u8>,
  total: u64,
}

impl Default for Sha1 {
  fn default() -> Self {
    Self {
      h: [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
      ],
      pending: Vec::with_capacity(64),
      total: 0,
    }
  }
}

impl Sha1 {
  /// Adds bytes.
  pub fn write(&mut self, mut data: &[u8]) {
    self.total += data.len() as u64;
    if !self.pending.is_empty() {
      let take = (64 - self.pending.len()).min(data.len());
      self.pending.extend_from_slice(&data[..take]);
      data = &data[take..];
      if self.pending.len() == 64 {
        let block: [u8; 64] = self.pending[..].try_into().expect("64 bytes");
        self.pending.clear();
        self.block(&block);
      }
    }
    let mut chunks = data.chunks_exact(64);
    for c in &mut chunks {
      self.block(c.try_into().expect("64 bytes"));
    }
    self.pending.extend_from_slice(chunks.remainder());
  }

  /// The digest of the bytes added.
  pub fn digest(mut self) -> [u8; 20] {
    let bits = self.total.wrapping_mul(8);
    let mut tail = core::mem::take(&mut self.pending);
    tail.push(0x80);
    while tail.len() % 64 != 56 {
      tail.push(0);
    }
    tail.extend_from_slice(&bits.to_be_bytes());
    for c in tail.chunks_exact(64) {
      self.block(c.try_into().expect("64 bytes"));
    }
    let mut out = [0u8; 20];
    for (o, w) in out.chunks_exact_mut(4).zip(self.h) {
      o.copy_from_slice(&w.to_be_bytes());
    }
    out
  }

  fn block(&mut self, block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for t in 0..16 {
      w[t] = u32::from_be_bytes([
        block[4 * t],
        block[4 * t + 1],
        block[4 * t + 2],
        block[4 * t + 3],
      ]);
    }
    for t in 16..80 {
      w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = self.h;
    for (t, wt) in w.iter().enumerate() {
      let (f, k) = match t / 20 {
        0 => ((b & c) | (!b & d), 0x5A82_7999),
        1 => (b ^ c ^ d, 0x6ED9_EBA1),
        2 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
        _ => (b ^ c ^ d, 0xCA62_C1D6),
      };
      let tmp = a
        .rotate_left(5)
        .wrapping_add(f)
        .wrapping_add(e)
        .wrapping_add(k)
        .wrapping_add(*wt);
      e = d;
      d = c;
      c = b.rotate_left(30);
      b = a;
      a = tmp;
    }
    for (h, v) in self.h.iter_mut().zip([a, b, c, d, e]) {
      *h = h.wrapping_add(v);
    }
  }
}

/// UUIDv5 (RFC 9562 §5.5) of `name` under the namespace `ns`.
pub fn uuid5(ns: &[u8; 16], name: &[&[u8]]) -> [u8; 16] {
  let mut s = Sha1::default();
  s.write(ns);
  for part in name {
    s.write(part);
  }
  let d = s.digest();
  let mut u = [0u8; 16];
  u.copy_from_slice(&d[..16]);
  u[6] = 0x50 | (u[6] & 0x0F);
  u[8] = 0x80 | (u[8] & 0x3F);
  u
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn vectors() {
    assert_eq!(
      hex(&sha1(b"abc")),
      "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(
      hex(&sha1(&[b'a'; 55])),
      "c1c8bbdc22796e28c0e15163d20899b65621d65a"
    );
    assert_eq!(
      hex(&sha1(&[b'a'; 56])),
      "c2db330f6083854c99d4b5bfb6e8f29f201be699"
    );
    assert_eq!(
      hex(&sha1(&[b'a'; 64])),
      "0098ba824b5c16427bd7a1122a5a442a25ec644d"
    );
    let mut s = Sha1::default();
    for _ in 0..1000 {
      s.write(&[b'a'; 1000]);
    }
    assert_eq!(hex(&s.digest()), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
  }
}
