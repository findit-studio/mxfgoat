//! RT6, the core's share (design §§5.1, 5.2, 9.3): the pieces of every
//! package are the plan of physical writes the test computes from §§5.1
//! and 5.2 alone, each own run whole KLV items and the key and length of
//! the element after them, the closing fill among them.

mod common;

use common::Desc;
use mxfgoat::{Pattern, Piece};

const FILL: [u8; 16] = [
  0x06, 0x0E, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x02, 0x03, 0x01, 0x02, 0x10, 0x01, 0x00, 0x00, 0x00,
];

fn key(item: [u8; 4]) -> Vec<u8> {
  let mut k = vec![
    0x06, 0x0E, 0x2B, 0x34, 0x01, 0x02, 0x01, 0x01, 0x0D, 0x01, 0x03, 0x01,
  ];
  k.extend_from_slice(&item);
  k
}

fn ber3(n: u64) -> [u8; 4] {
  [0x83, (n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// What a call writes: own bytes, the picture, a track's samples or its
/// silence.
#[derive(Debug, PartialEq, Eq)]
enum Call {
  Own(Vec<u8>),
  Picture(u64),
  Sound(u8, u32),
  Silence(u8, u32),
}

/// The plan of one package, from §§5.1 and 5.2: C(n) =
/// ⌊(n · 48000 · den + num/2) / num⌋, s(n) = C(n + 1) − C(n), m its most;
/// fills only where s(n) varies, each 17 bytes where s = m and 17 + BA
/// where s = m − 1; each fill in the run that leads to the next element.
fn plan(rate: (u32, u32), frame: u64, tracks: &[(u8, u8)], n: u64, supplied: &[u32]) -> Vec<Call> {
  let c = |n: u64| (n as u128 * 48_000 * rate.1 as u128 + rate.0 as u128 / 2) / rate.0 as u128;
  let s = (c(n + 1) - c(n)) as u32;
  let m = (0..2000).map(|k| (c(k + 1) - c(k)) as u32).max().unwrap();
  let varies = (0..2000).any(|k| (c(k + 1) - c(k)) as u32 != m);
  let t = tracks.len() as u8;
  let mut calls = Vec::new();
  let mut own = key([0x15, 0x01, 0x0C, 0x01]);
  own.extend_from_slice(&ber3(frame));
  calls.push(Call::Own(own));
  calls.push(Call::Picture(frame));
  let mut own = Vec::new();
  for (i, &(ch, bits)) in tracks.iter().enumerate() {
    let ba = ch as u32 * bits as u32 / 8;
    own.extend_from_slice(&key([0x16, t, 0x01, i as u8 + 1]));
    own.extend_from_slice(&ber3((s * ba) as u64));
    calls.push(Call::Own(std::mem::take(&mut own)));
    if supplied[i] > 0 {
      calls.push(Call::Sound(i as u8, supplied[i]));
    }
    if supplied[i] < s {
      calls.push(Call::Silence(i as u8, s - supplied[i]));
    }
    if varies {
      own.extend_from_slice(&FILL);
      if s == m {
        own.push(0);
      } else {
        own.push(((m - s) * ba) as u8);
        own.extend(std::iter::repeat_n(0, ((m - s) * ba) as usize));
      }
    }
  }
  if !own.is_empty() {
    calls.push(Call::Own(own));
  }
  calls
}

fn calls(pieces: mxfgoat::Pieces<'_>, frame: u64) -> Vec<Call> {
  pieces
    .into_iter()
    .map(|p| match p {
      Piece::Own(b) => Call::Own(b.to_vec()),
      Piece::Picture => Call::Picture(frame),
      Piece::Sound { track, samples } => Call::Sound(track, samples),
      Piece::Silence { track, samples } => Call::Silence(track, samples),
    })
    .collect()
}

#[test]
fn the_design_example() {
  // One package at 30000/1001, mono 24-bit, 1,602 samples: five writes of
  // 20, F, 20, 4,806 and 17 bytes, the last the fill with an empty value;
  // in the short phase, 1,601 samples, the last is 20 bytes.
  let d = Desc::new(Pattern::Op1a, (30000, 1001), Some(1253), &[(1, 24)]);
  let mut w = d.writer();
  let f = 188_416u64;
  let mut lens = Vec::new();
  for n in 0..5 {
    w.admit_picture().unwrap();
    let s = w.shape().samples_in(n);
    let pieces = w.unit(&[s]).unwrap();
    let sizes: Vec<u64> = pieces
      .into_iter()
      .map(|p| match p {
        Piece::Own(b) => b.len() as u64,
        Piece::Picture => f,
        Piece::Sound { samples, .. } | Piece::Silence { samples, .. } => 3 * samples as u64,
      })
      .collect();
    if s == 1602 {
      assert_eq!(sizes, [20, f, 20, 4806, 17]);
      let last = pieces.as_slice().last().unwrap();
      assert_eq!(
        *last,
        Piece::Own(&[
          0x06, 0x0E, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x02, 0x03, 0x01, 0x02, 0x10, 0x01, 0x00, 0x00,
          0x00, 0x00
        ])
      );
    } else {
      assert_eq!(s, 1601);
      assert_eq!(sizes, [20, f, 20, 4803, 20]);
    }
    lens.push(s);
  }
  assert!(lens.contains(&1601) && lens.contains(&1602));
}

#[test]
fn every_call_is_planned() {
  let rates = [(30000, 1001), (60000, 1001), (25, 1)];
  let shapes: [&[(u8, u8)]; 6] = [
    &[(1, 16)],
    &[(1, 24), (2, 24)],
    &[(2, 24), (1, 16), (16, 24)],
    &[(16, 24); 16],
    &[(1, 24); 16],
    &[(3, 16), (1, 16)],
  ];
  for rate in rates {
    for tracks in shapes {
      for short in [0u64, 1, 1000, 3000] {
        let d = Desc::new(Pattern::Op1a, rate, Some(1253), tracks);
        let mut w = d.writer();
        let shape = *w.shape();
        let f = shape.picture_bytes().unwrap() as u64;
        let n = 5;
        let end = shape.samples_before(n) as u64 - short;
        for u in 0..n {
          w.admit_picture().unwrap();
          let c = shape.samples_before(u) as u64;
          let s = shape.samples_in(u);
          // The last track is the short one: the drain's silence.
          let supplied: Vec<u32> = (0..tracks.len())
            .map(|i| {
              if i + 1 == tracks.len() {
                end.saturating_sub(c).min(s as u64) as u32
              } else {
                s
              }
            })
            .collect();
          let got = calls(w.unit(&supplied).unwrap(), f);
          let want = plan(rate, f, tracks, u, &supplied);
          assert_eq!(got, want, "{rate:?} {tracks:?} short {short} package {u}");
        }
      }
    }
  }
}
