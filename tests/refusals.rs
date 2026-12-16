//! `plan`'s refusals by name (design §§1, 2, 7, 8.4): each at the edge of
//! what it admits, and in the order §2 gives, the first answering.

mod common;

use common::Desc;
use mxfgoat::{Pattern, Pcm, Refusal, Text, Timecode, Timestamp, plan};

fn judged(d: &Desc) -> Result<(), Refusal> {
  plan(&d.spec()).map(|_| ())
}

fn op1a() -> Desc {
  Desc::new(Pattern::Op1a, (25, 1), Some(1237), &[(2, 24)])
}

#[test]
fn edit_rates() {
  let admitted = [
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
    // In other terms.
    (50, 2),
    (48000, 2002),
    (120000, 2002),
  ];
  for r in admitted {
    let mut d = op1a();
    d.rate = r;
    assert_eq!(judged(&d), Ok(()), "{r:?}");
  }
  for r in [
    (0, 1),
    (25, 0),
    (0, 0),
    (23976, 1000),
    (2997, 100),
    (48, 1),
    (100, 1),
    (30, 1001),
  ] {
    let mut d = op1a();
    d.rate = r;
    assert_eq!(judged(&d), Err(Refusal::EditRate), "{r:?}");
  }
}

#[test]
fn cids() {
  for cid in [1235, 1237, 1238, 1241, 1242, 1243, 1250, 1251, 1252, 1253] {
    let mut d = op1a();
    d.cid = Some(cid);
    assert_eq!(judged(&d), Ok(()), "{cid}");
  }
  for cid in [
    0,
    1234,
    1236,
    1239,
    1240,
    1244,
    1249,
    1254,
    1256,
    1258,
    1259,
    1260,
    1270,
    u32::MAX,
  ] {
    let mut d = op1a();
    d.cid = Some(cid);
    assert_eq!(judged(&d), Err(Refusal::Vc3Cid { cid }), "{cid}");
  }
}

#[test]
fn interlaced_rates() {
  for cid in [1241, 1242, 1243] {
    for (rate, ok) in [
      ((25, 1), true),
      ((30000, 1001), true),
      ((24000, 1001), false),
      ((24, 1), false),
      ((30, 1), false),
      ((50, 1), false),
      ((60000, 1001), false),
      ((60, 1), false),
    ] {
      for pattern in [Pattern::Op1a, Pattern::Vc3Atom] {
        let tracks: &[(u8, u8)] = if pattern == Pattern::Op1a {
          &[(2, 24)]
        } else {
          &[]
        };
        let d = Desc::new(pattern, rate, Some(cid), tracks);
        let want = if ok {
          Ok(())
        } else {
          Err(Refusal::InterlacedRate)
        };
        assert_eq!(judged(&d), want, "{cid} {rate:?} {pattern:?}");
      }
    }
  }
}

fn label(hours: u8, minutes: u8, seconds: u8, frames: u8, drop: bool) -> Timecode {
  Timecode {
    hours,
    minutes,
    seconds,
    frames,
    drop,
  }
}

#[test]
fn start_labels() {
  let cases = [
    ((25, 1), label(23, 59, 59, 24, false), true),
    ((25, 1), label(24, 0, 0, 0, false), false),
    ((25, 1), label(0, 60, 0, 0, false), false),
    ((25, 1), label(0, 0, 60, 0, false), false),
    ((25, 1), label(0, 0, 0, 25, false), false),
    ((25, 1), label(0, 0, 0, 0, true), false),
    ((30, 1), label(0, 0, 0, 0, true), false),
    ((24000, 1001), label(0, 0, 0, 23, false), true),
    ((24000, 1001), label(0, 0, 0, 24, false), false),
    ((24000, 1001), label(0, 0, 0, 0, true), false),
    ((50, 1), label(0, 0, 0, 49, false), true),
    ((50, 1), label(0, 0, 0, 50, false), false),
    // Drop frame: the first two frames of each minute but the tenths are
    // not labels at 30000/1001, the first four at 60000/1001.
    ((30000, 1001), label(0, 1, 0, 0, true), false),
    ((30000, 1001), label(0, 1, 0, 1, true), false),
    ((30000, 1001), label(0, 1, 0, 2, true), true),
    ((30000, 1001), label(0, 10, 0, 0, true), true),
    ((30000, 1001), label(0, 0, 0, 0, true), true),
    ((30000, 1001), label(23, 59, 59, 29, true), true),
    ((30000, 1001), label(0, 1, 0, 0, false), true),
    ((60000, 1001), label(0, 1, 0, 3, true), false),
    ((60000, 1001), label(0, 1, 0, 4, true), true),
    ((60000, 1001), label(0, 20, 0, 0, true), true),
    ((60000, 1001), label(0, 0, 0, 60, true), false),
  ];
  for (rate, start, ok) in cases {
    let mut d = op1a();
    d.rate = rate;
    d.start = start;
    let want = if ok { Ok(()) } else { Err(Refusal::Timecode) };
    assert_eq!(judged(&d), want, "{rate:?} {start:?}");
  }
}

fn at(
  year: i16,
  month: u8,
  day: u8,
  hour: u8,
  minute: u8,
  second: u8,
  quarter_ms: u8,
) -> Timestamp {
  Timestamp {
    year,
    month,
    day,
    hour,
    minute,
    second,
    quarter_ms,
  }
}

#[test]
fn created() {
  for (t, ok) in [
    (at(1, 1, 1, 0, 0, 0, 0), true),
    (at(32767, 12, 31, 23, 59, 59, 249), true),
    (at(0, 1, 1, 0, 0, 0, 0), false),
    (at(-1, 1, 1, 0, 0, 0, 0), false),
    (at(2026, 0, 1, 0, 0, 0, 0), false),
    (at(2026, 13, 1, 0, 0, 0, 0), false),
    (at(2026, 1, 0, 0, 0, 0, 0), false),
    (at(2026, 1, 31, 0, 0, 0, 0), true),
    (at(2026, 4, 31, 0, 0, 0, 0), false),
    (at(2028, 2, 29, 0, 0, 0, 0), true),
    (at(2027, 2, 29, 0, 0, 0, 0), false),
    (at(2000, 2, 29, 0, 0, 0, 0), true),
    (at(1900, 2, 29, 0, 0, 0, 0), false),
    (at(2026, 1, 1, 24, 0, 0, 0), false),
    (at(2026, 1, 1, 0, 60, 0, 0), false),
    (at(2026, 1, 1, 0, 0, 60, 0), false),
    (at(2026, 1, 1, 0, 0, 0, 250), false),
  ] {
    let mut d = op1a();
    d.created = t;
    let want = if ok { Ok(()) } else { Err(Refusal::Created) };
    assert_eq!(judged(&d), want, "{t:?}");
  }
}

#[test]
fn product_strings() {
  let long = "x".repeat(32_767);
  let over = "x".repeat(32_768);
  for (which, value, ok) in [
    (Text::Company, "", false),
    (Text::Product, "", false),
    (Text::Version, "", false),
    (Text::Company, "a\0b", false),
    (Text::Product, "\0", false),
    (Text::Version, long.as_str(), true),
    (Text::Version, over.as_str(), false),
    (Text::Company, "名前 ✓", true),
  ] {
    let mut d = op1a();
    let slot = match which {
      Text::Company => &mut d.strings.0,
      Text::Product => &mut d.strings.1,
      Text::Version => &mut d.strings.2,
    };
    *slot = value.into();
    let want = if ok {
      Ok(())
    } else {
      Err(Refusal::Text { which })
    };
    assert_eq!(judged(&d), want, "{which:?} {}", value.len());
  }
}

#[test]
fn patterns() {
  let sixteen = [(1, 16); 16];
  let seventeen = [(1, 16); 17];
  for (pattern, cid, tracks, ok) in [
    (Pattern::Op1a, Some(1237), &[(1u8, 16u8)][..], true),
    (Pattern::Op1a, Some(1237), &sixteen[..], true),
    (Pattern::Op1a, Some(1237), &seventeen[..], false),
    (Pattern::Op1a, Some(1237), &[][..], false),
    (Pattern::Op1a, None, &[(1, 16)][..], false),
    (Pattern::Vc3Atom, Some(1237), &[][..], true),
    (Pattern::Vc3Atom, Some(1237), &[(1, 16)][..], false),
    (Pattern::Vc3Atom, None, &[][..], false),
    (Pattern::SoundAtom, None, &[(1, 24)][..], true),
    (Pattern::SoundAtom, Some(1237), &[(1, 24)][..], false),
    (Pattern::SoundAtom, None, &[][..], false),
    (Pattern::SoundAtom, None, &[(1, 24), (1, 24)][..], false),
  ] {
    let d = Desc::new(pattern, (25, 1), cid, tracks);
    let want = if ok { Ok(()) } else { Err(Refusal::Pattern) };
    assert_eq!(judged(&d), want, "{pattern:?} {cid:?} {}", tracks.len());
  }
}

#[test]
fn sound_tracks() {
  for (pattern, tracks, want) in [
    (
      Pattern::Op1a,
      &[(2u8, 24u8), (2, 20)][..],
      Err(Refusal::PcmCodec { track: 1 }),
    ),
    (
      Pattern::Op1a,
      &[(2, 8)][..],
      Err(Refusal::PcmCodec { track: 0 }),
    ),
    (
      Pattern::Op1a,
      &[(2, 32)][..],
      Err(Refusal::PcmCodec { track: 0 }),
    ),
    (
      Pattern::Op1a,
      &[(16, 24), (17, 24)][..],
      Err(Refusal::Channels { track: 1 }),
    ),
    (
      Pattern::Op1a,
      &[(0, 24)][..],
      Err(Refusal::Channels { track: 0 }),
    ),
    (Pattern::Op1a, &[(16, 16)][..], Ok(())),
    (
      Pattern::SoundAtom,
      &[(2, 24)][..],
      Err(Refusal::Channels { track: 0 }),
    ),
    (Pattern::SoundAtom, &[(1, 16)][..], Ok(())),
    // A track's bits are judged before its channels, and track 0 first.
    (
      Pattern::Op1a,
      &[(0, 20), (2, 8)][..],
      Err(Refusal::PcmCodec { track: 0 }),
    ),
    (
      Pattern::Op1a,
      &[(0, 24), (2, 8)][..],
      Err(Refusal::Channels { track: 0 }),
    ),
  ] {
    let cid = (pattern == Pattern::Op1a).then_some(1237);
    let d = Desc::new(pattern, (25, 1), cid, tracks);
    assert_eq!(judged(&d), want, "{pattern:?} {tracks:?}");
  }
}

#[test]
fn windows() {
  // §8.4: W ≥ 2, and the rings within the target's `isize::MAX`: W·F for
  // the pictures (CID 1237's 606,208 bytes), and Σᵢ W·m·BAᵢ for the sound
  // (m = 1,920 at 25), sixteen tracks of 16 × 24-bit outweighing F.
  let top = isize::MAX as u64;
  let picture = top / 606_208;
  let sound = top / (16 * 1920 * 48);
  let loud = Desc::new(Pattern::Op1a, (25, 1), Some(1237), &[(16, 24); 16]);
  for (d, w, ok) in [
    (op1a(), 0, false),
    (op1a(), 1, false),
    (op1a(), 2, true),
    (op1a(), picture, true),
    (op1a(), picture + 1, false),
    (op1a(), u64::MAX, false),
    (loud.clone(), sound, true),
    (loud, sound + 1, false),
  ] {
    let mut d = d;
    d.window = w;
    let want = if ok {
      Ok(())
    } else {
      Err(Refusal::Window { w })
    };
    assert_eq!(judged(&d), want, "{w}");
  }
  // OP-Atom keeps no window: any is taken.
  let mut d = Desc::new(Pattern::Vc3Atom, (25, 1), Some(1237), &[]);
  d.window = 0;
  assert_eq!(judged(&d), Ok(()));
}

#[test]
fn the_first_refusal_answers() {
  let mut d = op1a();
  d.rate = (48, 1);
  d.cid = Some(1236);
  d.start = label(24, 0, 0, 0, false);
  assert_eq!(judged(&d), Err(Refusal::EditRate));
  d.rate = (50, 1);
  assert_eq!(judged(&d), Err(Refusal::Vc3Cid { cid: 1236 }));
  d.cid = Some(1242);
  assert_eq!(judged(&d), Err(Refusal::InterlacedRate));
  d.cid = Some(1237);
  assert_eq!(judged(&d), Err(Refusal::Timecode));
  d.start = Timecode::default();
  d.created.month = 13;
  d.strings.0 = String::new();
  assert_eq!(judged(&d), Err(Refusal::Created));
  d.created.month = 12;
  d.strings.2 = String::new();
  assert_eq!(
    judged(&d),
    Err(Refusal::Text {
      which: Text::Company
    })
  );
  d.strings.0 = "c".into();
  assert_eq!(
    judged(&d),
    Err(Refusal::Text {
      which: Text::Version
    })
  );
  d.strings.2 = "v".into();
  d.tracks = vec![Pcm::new(0, 8); 17];
  d.window = 0;
  assert_eq!(judged(&d), Err(Refusal::Pattern));
  d.tracks.truncate(2);
  assert_eq!(judged(&d), Err(Refusal::PcmCodec { track: 0 }));
  d.tracks = vec![Pcm::new(2, 24)];
  assert_eq!(judged(&d), Err(Refusal::Window { w: 0 }));
}
