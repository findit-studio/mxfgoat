//! The limits of §1 at both ends (`FileFull`, `ClipFull`), reached with
//! `test-support`'s `skip_units`, which advances a session without
//! yielding the units' bytes: the last unit that fits is taken, the next is
//! refused with nothing changed, and the head and tail finish writes there
//! are the strict reader's model's, byte for byte, at offsets past 2⁶².

mod common;

use common::{Desc, expect};
use mxfgoat::{MAX_CLIP, MAX_FILE, Misuse, Pattern, Refusal};
use mxfgoat_check::model::{Part, predict_ends};

/// The head and tail finish yields, against the model's at `units`.
fn ends_match(d: &Desc, w: &mut mxfgoat::Writer, units: u64) {
  let head = w.head().to_vec();
  let h = w.shape().header_len() as usize;
  let done = w.finish().unwrap();
  let mut final_head = head.clone();
  for (at, run) in done.runs {
    final_head[at as usize..at as usize + run.len()].copy_from_slice(run);
  }
  let sound: Vec<(u8, u8)> = d.tracks.iter().map(|p| (p.channels, p.bits)).collect();
  let e = expect(d, &sound, units);
  let p = predict_ends(&e);
  let Part::Bytes(ph) = &p.parts[0] else {
    panic!()
  };
  let Part::Bytes(pt) = &p.parts[1] else {
    panic!()
  };
  assert_eq!(
    final_head, ph.bytes,
    "{d:?}: the final head at {units} units"
  );
  assert_eq!(done.tail, &pt.bytes[..], "{d:?}: the tail at {units} units");
  assert_eq!(p.header as usize, h);
  assert!(p.footer > 1 << 55, "{d:?}: the footer is at {}", p.footer);
}

#[test]
fn file_full_op1a() {
  for d in [
    Desc::new(Pattern::Op1a, (25, 1), Some(1235), &[(16, 24); 16]),
    Desc::new(Pattern::Op1a, (30000, 1001), Some(1253), &[(1, 16)]),
  ] {
    let mut w = d.writer();
    let s = *w.shape();
    // The most units whose file is within 2^63 − 1 bytes.
    let fixed = s.head_len() + s.tail_len();
    let k = (MAX_FILE - fixed) / s.unit_bytes();
    assert_eq!(w.skip_units(k).unwrap(), k * s.unit_bytes());
    assert!(s.file_len(k).unwrap() <= MAX_FILE);
    assert!(s.file_len(k + 1).is_none_or(|l| l > MAX_FILE));
    assert_eq!(w.admit_picture(), Err(Refusal::FileFull));
    assert_eq!(w.admitted(), k, "a refusal changes nothing");
    assert_eq!(w.skip_units(1), Err(Refusal::FileFull));
    assert_eq!(
      w.unit(&vec![s.max_samples(); d.tracks.len()]).unwrap_err(),
      Refusal::Misuse(Misuse::NoPicture)
    );
    ends_match(&d, &mut w, k);
    // One unit fewer leaves room for exactly one more.
    let mut w = d.writer();
    w.skip_units(k - 1).unwrap();
    assert_eq!(w.admit_picture(), Ok(()));
    assert_eq!(w.admit_picture(), Err(Refusal::FileFull));
  }
}

/// The file of exactly 2^63 − 1 bytes is taken, and FileFull answers the
/// unit after it. With an odd EUBC (29.97, one 16-bit mono track: fills
/// of 17 bytes) and each product-string byte adding two to the head, the
/// test solves for the strings that put the last unit's end on the limit.
#[test]
fn file_full_at_the_limit_exactly() {
  let mut d = Desc::new(Pattern::Op1a, (30000, 1001), Some(1253), &[(1, 16)]);
  d.strings = ("c".into(), "p".into(), "v".into());
  let s = *d.writer().shape();
  let unit = s.unit_bytes() as u128;
  assert_eq!(unit % 2, 1);
  let fixed = (s.head_len() + s.tail_len()) as u128;
  let more = ((MAX_FILE as u128 - fixed) % unit) * unit.div_ceil(2) % unit;
  assert!(more <= 3 * 32_766, "{more}");
  let a = more.min(32_766) as usize;
  let b = (more as usize - a).min(32_766);
  let c = more as usize - a - b;
  d.strings = ("c".repeat(1 + a), "p".repeat(1 + b), "v".repeat(1 + c));
  let mut w = d.writer();
  let s = *w.shape();
  let k = (MAX_FILE - s.head_len() - s.tail_len()) / s.unit_bytes();
  assert_eq!(
    s.file_len(k),
    Some(MAX_FILE),
    "the last unit ends on the limit"
  );
  w.skip_units(k - 1).unwrap();
  assert_eq!(w.admit_picture(), Ok(()), "the unit that ends on the limit");
  assert_eq!(w.admit_picture(), Err(Refusal::FileFull));
  let mut w = d.writer();
  assert!(w.skip_units(k).is_ok());
  assert_eq!(w.skip_units(1), Err(Refusal::FileFull));
  ends_match(&d, &mut w, k);
}

#[test]
fn clip_full_op_atom() {
  for d in [
    Desc::new(Pattern::Vc3Atom, (25, 1), Some(1253), &[]),
    Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 24)]),
    Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 16)]),
  ] {
    let mut w = d.writer();
    let unit = w.shape().unit_bytes();
    let k = MAX_CLIP / unit;
    w.skip_units(k).unwrap();
    assert_eq!(w.clip(), k * unit);
    assert_eq!(w.append(unit), Err(Refusal::ClipFull));
    assert_eq!(w.clip(), k * unit, "a refusal changes nothing");
    assert_eq!(w.skip_units(1), Err(Refusal::ClipFull));
    ends_match(&d, &mut w, k);
    // The clip length is 7 bytes after 87h.
    let mut w = d.writer();
    w.skip_units(k - 1).unwrap();
    assert_eq!(w.append(unit), Ok(()));
    assert_eq!(w.append(unit), Err(Refusal::ClipFull));
    assert_eq!(w.append(unit + 1), Err(Refusal::Misuse(Misuse::Length)));
  }
}

#[test]
fn misuse_and_faults() {
  let d = Desc::new(Pattern::Op1a, (25, 1), Some(1253), &[(1, 24), (2, 16)]);
  let mut w = d.writer();
  assert_eq!(w.finish().unwrap_err(), mxfgoat::Fault::Empty);
  assert_eq!(
    w.unit(&[1920, 1920]).unwrap_err(),
    Refusal::Misuse(Misuse::NoPicture)
  );
  w.admit_picture().unwrap();
  assert_eq!(
    w.unit(&[1920]).unwrap_err(),
    Refusal::Misuse(Misuse::Tracks)
  );
  assert_eq!(
    w.unit(&[1921, 0]).unwrap_err(),
    Refusal::Misuse(Misuse::Samples)
  );
  assert_eq!(w.append(10), Err(Refusal::Misuse(Misuse::Pattern)));
  assert_eq!(
    w.finish().unwrap_err(),
    mxfgoat::Fault::Undrained {
      written: 0,
      admitted: 1
    }
  );
  w.unit(&[1920, 1920]).unwrap();
  let first = {
    let f = w.finish().unwrap();
    (f.tail.to_vec(), f.runs[0].1.to_vec(), f.runs[1].1.to_vec())
  };
  let again = w.finish().unwrap();
  assert_eq!(
    first,
    (
      again.tail.to_vec(),
      again.runs[0].1.to_vec(),
      again.runs[1].1.to_vec()
    )
  );
  assert_eq!(w.admit_picture(), Err(Refusal::Misuse(Misuse::Finished)));
  let mut a = Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 24)]).writer();
  assert_eq!(a.admit_picture(), Err(Refusal::Misuse(Misuse::Pattern)));
  assert_eq!(a.append(0), Err(Refusal::Misuse(Misuse::Length)));
  assert_eq!(a.append(4), Err(Refusal::Misuse(Misuse::Length)));
  assert_eq!(a.finish().unwrap_err(), mxfgoat::Fault::Empty);
}
