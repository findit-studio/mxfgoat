//! The file laws on the core's own files (design §10.4): every file of a
//! product-like matrix is written whole, through the core as the adapter
//! will write it, and judged by the strict reader `mxfgoat-check`: L1–L7
//! and L10 with the extraction of every picture and sample, the closed
//! world, and L9 from the image the sink held when finish was called.

mod common;

use common::{Desc, Given, Pictures, expect, write_session};
use mxfgoat::{Colour, Pattern, Timecode, Timestamp};
use mxfgoat_check::{Law, Session, check, rewrites};

/// Writes `d` with `units` and each track `short` before C(N), then holds
/// the file and finish's rewrites to every law.
fn judge(d: &Desc, units: u64, short: &[u64]) -> Vec<u8> {
  let pictures = Pictures::Valid;
  let (file, before, w) = write_session(d, units, short, &pictures, None);
  let sound: Vec<(u8, u8)> = d.tracks.iter().map(|p| (p.channels, p.bits)).collect();
  let e = expect(d, &sound, units);
  let shape = *w.shape();
  let ends: Vec<u64> = match d.pattern {
    Pattern::Op1a => (0..d.tracks.len())
      .map(|i| shape.samples_before(units) as u64 - short.get(i).copied().unwrap_or(0))
      .collect(),
    _ => vec![units],
  };
  let given = Given {
    desc: d,
    pictures: &pictures,
    ends: ends.clone(),
  };
  let name = format!(
    "{:?} {:?} cid {:?} tracks {:?} units {units}",
    d.pattern, d.rate, d.cid, sound
  );
  let report = check(&file, &e, Some(&given)).unwrap_or_else(|f| panic!("{name}: {f}"));
  assert_eq!(report.duration, units, "{name}");
  assert_eq!(report.header, shape.header_len(), "{name}");
  let session = Session {
    units,
    samples: &ends,
    window: d.window,
  };
  rewrites(&before, &file, &session).unwrap_or_else(|f| panic!("{name}: {f}"));
  file
}

const RATES: [(u32, u32); 8] = [
  (24000, 1001),
  (24, 1),
  (25, 1),
  (30000, 1001),
  (30, 1),
  (50, 1),
  (60000, 1001),
  (60, 1),
];

#[test]
fn op1a_at_every_rate_and_track_count() {
  for (j, &rate) in RATES.iter().enumerate() {
    for tracks in [
      &[(1u8, 24u8)][..],
      &[(2, 16), (1, 24)],
      &[(1, 24), (8, 16), (16, 24)],
      &[(1, 24); 16],
    ] {
      let d = Desc::new(Pattern::Op1a, rate, Some(1253), tracks);
      // A cadence's whole cycle and one more where s(n) varies.
      let units = if rate.1 == 1001 { 6 } else { 3 };
      judge(&d, units, &[]);
      let _ = j;
    }
  }
}

#[test]
fn op1a_every_cid() {
  for cid in [1235, 1237, 1238, 1241, 1242, 1243, 1250, 1251, 1252, 1253] {
    let interlaced = matches!(cid, 1241..=1243);
    for rate in RATES {
      if interlaced && !matches!(rate, (25, 1) | (30000, 1001)) {
        continue;
      }
      if cid != 1253 && !matches!(rate, (25, 1) | (30000, 1001) | (60, 1)) {
        continue;
      }
      let d = Desc::new(Pattern::Op1a, rate, Some(cid), &[(2, 24)]);
      judge(&d, 2, &[]);
    }
  }
}

#[test]
fn op1a_drain_pads_any_track() {
  // A shortfall of part of a package, of more than one, of up to W
  // packages, on any track (§3.2, step 0).
  for (rate, tracks, short) in [
    ((24000, 1001), &[(1u8, 24u8)][..], &[1000u64][..]),
    ((24000, 1001), &[(1, 24)], &[3000]),
    ((30000, 1001), &[(1, 16), (2, 24)], &[0, 1700]),
    ((60000, 1001), &[(1, 24), (1, 16)], &[800, 1]),
    ((25, 1), &[(4, 24), (1, 24), (2, 16)], &[1920 * 3, 0, 5]),
  ] {
    let d = Desc::new(Pattern::Op1a, rate, Some(1253), tracks);
    judge(&d, 5, short);
  }
}

#[test]
fn vc3_atom_every_cid_and_one_picture() {
  for cid in [1235, 1237, 1238, 1241, 1242, 1243, 1250, 1251, 1252, 1253] {
    let rate = if matches!(cid, 1241..=1243) {
      (30000, 1001)
    } else {
      (50, 1)
    };
    for units in [1, 2, 3] {
      let d = Desc::new(Pattern::Vc3Atom, rate, Some(cid), &[]);
      judge(&d, units, &[]);
    }
  }
}

#[test]
fn sound_atom_both_depths() {
  for rate in RATES {
    for bits in [16, 24] {
      for samples in [1, 1601, 48_049] {
        let d = Desc::new(Pattern::SoundAtom, rate, None, &[(1, bits)]);
        judge(&d, samples, &[]);
      }
    }
  }
}

#[test]
fn colour_declarations() {
  for mask in 0..8u8 {
    let colour = Colour {
      primaries: mask & 1 != 0,
      range: mask & 2 != 0,
      siting: mask & 4 != 0,
    };
    for (pattern, cid, tracks) in [
      (Pattern::Vc3Atom, 1237, &[][..]),
      (Pattern::Vc3Atom, 1235, &[]),
      (Pattern::Op1a, 1241, &[(2u8, 24u8)][..]),
    ] {
      let mut d = Desc::new(pattern, (25, 1), Some(cid), tracks);
      d.colour = colour;
      judge(&d, 2, &[]);
    }
  }
}

#[test]
fn start_labels() {
  let label = |h, m, s, f, drop| Timecode {
    hours: h,
    minutes: m,
    seconds: s,
    frames: f,
    drop,
  };
  for (rate, l) in [
    ((30000, 1001), label(0, 1, 0, 2, true)),
    ((30000, 1001), label(0, 10, 0, 0, true)),
    ((30000, 1001), label(23, 59, 59, 29, true)),
    ((60000, 1001), label(0, 1, 0, 4, true)),
    ((60000, 1001), label(23, 59, 59, 59, true)),
    ((25, 1), label(23, 59, 59, 24, false)),
    ((24000, 1001), label(10, 20, 30, 5, false)),
    ((60, 1), label(1, 2, 3, 59, false)),
  ] {
    for (pattern, cid, tracks) in [
      (Pattern::Op1a, Some(1253), &[(1u8, 24u8)][..]),
      (Pattern::Vc3Atom, Some(1253), &[]),
      (Pattern::SoundAtom, None, &[(1, 24)]),
    ] {
      let mut d = Desc::new(pattern, rate, cid, tracks);
      d.start = l;
      judge(
        &d,
        if pattern == Pattern::SoundAtom {
          4004
        } else {
          2
        },
        &[],
      );
    }
  }
}

#[test]
fn strings_and_instants() {
  let mut d = Desc::new(Pattern::Op1a, (25, 1), Some(1253), &[(1, 24)]);
  d.strings = (
    "Fïndit Stüdio \u{1F3AC}".into(),
    "x".repeat(32_767),
    "0.1.0-β".into(),
  );
  judge(&d, 2, &[]);
  for created in [
    Timestamp {
      year: 1,
      month: 1,
      day: 1,
      hour: 0,
      minute: 0,
      second: 0,
      quarter_ms: 0,
    },
    Timestamp {
      year: 1969,
      month: 12,
      day: 31,
      hour: 23,
      minute: 59,
      second: 59,
      quarter_ms: 249,
    },
    Timestamp {
      year: 2000,
      month: 2,
      day: 29,
      hour: 12,
      minute: 0,
      second: 0,
      quarter_ms: 1,
    },
    Timestamp {
      year: 32_767,
      month: 12,
      day: 31,
      hour: 23,
      minute: 59,
      second: 59,
      quarter_ms: 249,
    },
  ] {
    let mut d = Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 16)]);
    d.created = created;
    judge(&d, 3, &[]);
  }
}

/// The identities a file states: every Instance UID, ThisGenerationUID
/// and both material numbers.
fn identities(file: &[u8]) -> Vec<[u8; 16]> {
  let mut out = Vec::new();
  for k in mxfgoat_check::klv::walk(file).unwrap() {
    if k.key[4] == 0x02 && k.key[5] == 0x53 {
      for i in mxfgoat_check::klv::items(file, &k).unwrap() {
        match i.tag {
          0x3C0A | 0x3C09 => out.push(i.value.try_into().unwrap()),
          0x4401 => out.push(i.value[16..].try_into().unwrap()),
          _ => {}
        }
      }
    }
  }
  out
}

fn disjoint(a: &[u8], b: &[u8]) -> bool {
  let a = identities(a);
  identities(b).iter().all(|x| !a.contains(x))
}

#[test]
fn identity() {
  // L7: determinism, distinctness within a file, and the pairs of §10.4.
  let af2a = Desc::new(Pattern::Vc3Atom, (25, 1), Some(1237), &[]);
  let a = judge(&af2a, 2, &[]);
  assert_eq!(
    a,
    judge(&af2a, 2, &[]),
    "the same inputs give byte-identical files"
  );
  let ids = identities(&a);
  // AF2a's 20 identities: 17 Instance UIDs (16 sets and the index
  // segment), ThisGenerationUID and two material numbers (§10.4, L7).
  assert_eq!(ids.len(), 20);
  let mut sorted = ids.clone();
  sorted.sort_unstable();
  sorted.dedup();
  assert_eq!(
    sorted.len(),
    ids.len(),
    "every identity within a file is distinct"
  );
  // The fixed vector: AF2a's Preface Instance UID (§10.4, L7).
  let preface = ids[0];
  assert_eq!(
    mxfgoat_check::digest::hex(&preface),
    "0129d5cb42d15d43bbc004d98c421f23"
  );
  // Adjacent seeds, and every one-bit seed difference.
  let mut adjacent = af2a.clone();
  adjacent.seed[14] = 0;
  adjacent.seed[15] = 0;
  let mut next = adjacent.clone();
  next.seed[15] = 1;
  assert!(disjoint(&judge(&adjacent, 2, &[]), &judge(&next, 2, &[])));
  for bit in 0..128 {
    let mut d = af2a.clone();
    d.seed[bit / 8] ^= 1 << (bit % 8);
    assert!(disjoint(&a, &judge(&d, 2, &[])), "seed bit {bit}");
  }
  // `created` 4 ms apart; another spec; the colour declarations alone.
  let mut later = af2a.clone();
  later.created.quarter_ms += 1;
  assert!(disjoint(&a, &judge(&later, 2, &[])));
  let af2d = Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 24)]);
  assert!(disjoint(&a, &judge(&af2d, 96_000, &[])));
  let mut af2e = af2a.clone();
  af2e.colour = Colour {
    primaries: true,
    range: true,
    siting: false,
  };
  assert!(disjoint(&a, &judge(&af2e, 2, &[])));
  // Content alone (AF2a and AF2c, one picture) leaves the identities equal:
  // the seed contract's case.
  let c = judge(&af2a, 1, &[]);
  assert_eq!(identities(&a), identities(&c));
  // AF1a's 38 identities.
  let af1a = Desc::new(Pattern::Op1a, (25, 1), Some(1237), &[(1, 24), (1, 24)]);
  let f = judge(&af1a, 2, &[]);
  assert_eq!(identities(&f).len(), 38);
}

#[test]
fn the_reader_names_what_it_breaks() {
  // A control on the reader itself: one flipped byte in each kind of place
  // fails the law that owns it.
  let d = Desc::new(
    Pattern::Op1a,
    (30000, 1001),
    Some(1253),
    &[(2, 24), (1, 16)],
  );
  let pictures = Pictures::Valid;
  let (file, _, _) = write_session(&d, 3, &[], &pictures, None);
  let sound: Vec<(u8, u8)> = d.tracks.iter().map(|p| (p.channels, p.bits)).collect();
  let e = expect(&d, &sound, 3);
  let at = |f: &dyn Fn(&mut Vec<u8>)| {
    let mut x = file.clone();
    f(&mut x);
    check(&x, &e, None).map(|_| ()).map_err(|f| f.law)
  };
  assert_eq!(at(&|_| {}), Ok(()));
  // The header pack's status (L2).
  assert_eq!(at(&|x| x[14] = 0x02), Err(Law::L2));
  // A trailing byte (L1).
  assert_eq!(at(&|x| x.push(0)), Err(Law::L1));
  // The RIP's length (L2).
  assert_eq!(
    at(&|x| {
      let n = x.len();
      x[n - 1] ^= 1
    }),
    Err(Law::L2)
  );
  // The fill's version byte is ignored by the walk, held by the model.
  let fill = file
    .windows(16)
    .position(|w| w == [6, 0xE, 0x2B, 0x34, 1, 1, 1, 2, 3, 1, 2, 0x10, 1, 0, 0, 0])
    .unwrap();
  assert_eq!(at(&|x| x[fill + 7] = 1), Err(Law::L3));
  // A picture's header (L5).
  let first = file
    .windows(16)
    .position(|w| w[..12] == [6, 0xE, 0x2B, 0x34, 1, 2, 1, 1, 0xD, 1, 3, 1] && w[12] == 0x15)
    .unwrap();
  assert_eq!(at(&|x| x[first + 20 + 0x2C] ^= 0x02), Err(Law::L5));
  assert_eq!(at(&|x| x[first + 20 + 0x1B] ^= 0x01), Err(Law::L3));
  let second = first + 20 + 188_416 + 100_000;
  let second = file[second..]
    .windows(16)
    .position(|w| w[..12] == [6, 0xE, 0x2B, 0x34, 1, 2, 1, 1, 0xD, 1, 3, 1] && w[12] == 0x15)
    .unwrap()
    + second;
  assert_eq!(at(&|x| x[second + 20 + 0x170 + 4] = 0x01), Err(Law::L5));
}
