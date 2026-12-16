//! L1: the KLV walk, and the local items of a set.

use crate::ul::Ul;

/// One KLV item of the file.
#[derive(Clone, Copy, Debug)]
pub struct Klv {
  /// Where its key starts.
  pub at: u64,
  /// The key.
  pub key: Ul,
  /// The BER length's bytes, 1 to 9.
  pub ber: u8,
  /// The value's length.
  pub len: u64,
}

impl Klv {
  /// Where the value starts.
  pub fn value_at(&self) -> u64 {
    self.at + 16 + self.ber as u64
  }
  /// The first byte after the value.
  pub fn end(&self) -> u64 {
    self.value_at() + self.len
  }
  /// The value's bytes.
  pub fn value<'f>(&self, file: &'f [u8]) -> &'f [u8] {
    &file[self.value_at() as usize..self.end() as usize]
  }
}

/// Reads a BER length at `at`: the short form, or 81h–88h and up to eight
/// bytes; never 80h (indefinite) or longer (L1: ≤ 9 bytes).
pub fn ber(file: &[u8], at: usize) -> Result<(u8, u64), String> {
  let first = *file
    .get(at)
    .ok_or_else(|| format!("no length byte at {at}"))?;
  if first < 0x80 {
    return Ok((1, first as u64));
  }
  if first == 0x80 {
    return Err(format!("length at {at} is 80h, the indefinite form"));
  }
  let n = (first & 0x7F) as usize;
  if n > 8 {
    return Err(format!("length at {at} has {n} bytes, more than 8"));
  }
  let bytes = file
    .get(at + 1..at + 1 + n)
    .ok_or_else(|| format!("length at {at} runs past the end"))?;
  let mut v = 0u64;
  for b in bytes {
    v = (v << 8) | *b as u64;
  }
  Ok((1 + n as u8, v))
}

/// L1: every byte from 0 to the end lies in exactly one KLV, each value
/// within the file, no key of sixteen zero bytes.
pub fn walk(file: &[u8]) -> Result<Vec<Klv>, String> {
  let mut out = Vec::new();
  let mut at = 0usize;
  while at < file.len() {
    if file.len() - at < 17 {
      return Err(format!("{} trailing bytes at {at}", file.len() - at));
    }
    let key: Ul = file[at..at + 16].try_into().expect("16");
    if key == [0; 16] {
      return Err(format!("STOP key: sixteen zero bytes at {at}"));
    }
    let (n, len) = ber(file, at + 16)?;
    let end = (at as u64)
      .checked_add(16 + n as u64)
      .and_then(|v| v.checked_add(len))
      .ok_or_else(|| format!("length at {} overflows", at + 16))?;
    if end > file.len() as u64 {
      return Err(format!(
        "the value of the KLV at {at} ends at {end}, past the file's {}",
        file.len()
      ));
    }
    out.push(Klv {
      at: at as u64,
      key,
      ber: n,
      len,
    });
    at = end as usize;
  }
  Ok(out)
}

/// A local item of a set: its tag, where its value starts in the file, and
/// its value.
#[derive(Clone, Copy, Debug)]
pub struct Item<'f> {
  /// The 2-byte local tag.
  pub tag: u16,
  /// The value's offset in the file.
  pub at: u64,
  /// The value.
  pub value: &'f [u8],
}

/// L1, local items: the items tile the set's value exactly, none starting
/// with fewer than 4 bytes left, none running past it.
pub fn items<'f>(file: &'f [u8], k: &Klv) -> Result<Vec<Item<'f>>, String> {
  let v = k.value(file);
  let base = k.value_at();
  let mut out = Vec::new();
  let mut i = 0usize;
  while i < v.len() {
    if v.len() - i < 4 {
      return Err(format!(
        "the set at {} has {} bytes after its last item",
        k.at,
        v.len() - i
      ));
    }
    let tag = u16::from_be_bytes([v[i], v[i + 1]]);
    let len = u16::from_be_bytes([v[i + 2], v[i + 3]]) as usize;
    if i + 4 + len > v.len() {
      return Err(format!(
        "item {tag:04X} of the set at {} runs past the set's value",
        k.at
      ));
    }
    out.push(Item {
      tag,
      at: base + i as u64 + 4,
      value: &v[i + 4..i + 4 + len],
    });
    i += 4 + len;
  }
  Ok(out)
}
