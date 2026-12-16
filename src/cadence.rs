//! The sound cadence (§5.1), the window's packet bound K (§8.4) and the
//! timecode arithmetic (§7), all pure, all in exact integers.
//!
//! C(n) multiplies a unit count below 2⁶⁴ by 48,000 · den < 2²⁶, so it is
//! computed in `u128`: in `u64` it overflows on files within every
//! stage-1 limit (§5.1).

use crate::spec::{Rate, Timecode};

/// The samples before edit unit `n`, C(n) = ⌊(n · 48000 · den + num/2) / num⌋
/// (§5.1). `rate` is one of §1's eight, in lowest terms.
pub const fn samples_before(rate: Rate, n: u64) -> u128 {
  (n as u128 * 48_000 * rate.den as u128 + rate.num as u128 / 2) / rate.num as u128
}

/// s(n) = C(n + 1) − C(n): the samples edit unit `n` carries.
pub const fn samples_in(rate: Rate, n: u64) -> u32 {
  (samples_before(rate, n + 1) - samples_before(rate, n)) as u32
}

/// The length of the cadence's cycle in units: 5 at 30000/1001 and
/// 60000/1001, 1 at the other six rates.
pub(crate) const fn cycle(rate: Rate) -> u64 {
  let a = 48_000u64 * rate.den as u64;
  let b = rate.num as u64;
  let (mut x, mut y) = (a, b);
  while y != 0 {
    let t = x % y;
    x = y;
    y = t;
  }
  b / x
}

/// m = max s(n), the most samples a unit carries.
pub const fn max_samples(rate: Rate) -> u32 {
  let c = cycle(rate);
  let mut n = 0;
  let mut m = 0;
  while n < c {
    let s = samples_in(rate, n);
    if s > m {
      m = s;
    }
    n += 1;
  }
  m
}

/// Whether s(n) varies, which decides the fills, Sequence Offset and the
/// closing write (§5.2): at 30000/1001 and 60000/1001.
pub const fn varies(rate: Rate) -> bool {
  let c = cycle(rate);
  let mut n = 0;
  while n < c {
    if samples_in(rate, n) != max_samples(rate) {
      return true;
    }
    n += 1;
  }
  false
}

/// K = 1 + min over a cadence cycle of (C(w + W) − C(w + 1)): the largest
/// sound packet a track one sample short of package w can still take
/// (§8.4). `None` where it does not fit `u64`, which `plan` refuses as
/// `Window` before.
pub(crate) fn packet_limit(rate: Rate, window: u64) -> Option<u64> {
  let mut least: Option<u128> = None;
  for w in 0..cycle(rate) {
    let hi = samples_before(rate, w.checked_add(window)?);
    let lo = samples_before(rate, w + 1);
    let d = hi.checked_sub(lo)?;
    least = Some(match least {
      Some(x) if x <= d => x,
      _ => d,
    });
  }
  u64::try_from(least? + 1).ok()
}

/// The drop of a drop-frame label: 2 frames at 30000/1001, 4 at
/// 60000/1001, the expanded per-frame count of ST 12-1 §12.1 (§7).
const fn drop_count(rate: Rate) -> Option<u32> {
  match (rate.num, rate.den) {
    (30000, 1001) => Some(2),
    (60000, 1001) => Some(4),
    _ => None,
  }
}

/// The Start Timecode (15.01) of a label: its frame count from
/// 00:00:00:00 (§7), or `None` where the label is refused `Timecode`.
pub const fn timecode_count(rate: Rate, label: Timecode) -> Option<u64> {
  let base = rate.timecode_base();
  if label.hours >= 24 || label.minutes >= 60 || label.seconds >= 60 {
    return None;
  }
  if label.frames as u32 >= base {
    return None;
  }
  let minutes = 60 * label.hours as u64 + label.minutes as u64;
  let total = (minutes * 60 + label.seconds as u64) * base as u64 + label.frames as u64;
  if !label.drop {
    return Some(total);
  }
  let d = match drop_count(rate) {
    Some(d) => d,
    None => return None,
  };
  // A dropped label: the first d frames of each minute but the tenths.
  if label.seconds == 0 && !label.minutes.is_multiple_of(10) && (label.frames as u32) < d {
    return None;
  }
  Some(total - d as u64 * (minutes - minutes / 10))
}

/// The timecode track's Duration in sound OP-Atom: ⌈S · num / (48000 ·
/// den)⌉, the frames that cover S samples (§7, decision 2).
pub const fn timecode_frames(rate: Rate, samples: u64) -> u128 {
  let n = samples as u128 * rate.num as u128;
  let d = 48_000u128 * rate.den as u128;
  n.div_ceil(d)
}

#[cfg(test)]
mod tests {
  use super::*;

  const R30: Rate = Rate::new(30000, 1001);
  const R60: Rate = Rate::new(60000, 1001);
  const R24: Rate = Rate::new(24000, 1001);
  const R25: Rate = Rate::new(25, 1);

  #[test]
  fn phases() {
    let p = |r: Rate| [0, 1, 2, 3, 4].map(|n| samples_in(r, n));
    assert_eq!(p(R30), [1602, 1601, 1602, 1601, 1602]);
    assert_eq!(p(R60), [801, 801, 800, 801, 801]);
    assert_eq!(p(R24), [2002; 5]);
    for (num, s) in [(24, 2000), (25, 1920), (30, 1600), (50, 960), (60, 800)] {
      assert_eq!(p(Rate::new(num, 1)), [s; 5]);
      assert!(!varies(Rate::new(num, 1)));
    }
    assert!(varies(R30) && varies(R60) && !varies(R24));
    assert_eq!(max_samples(R30), 1602);
    assert_eq!(max_samples(R60), 801);
    assert_eq!(cycle(R30), 5);
    assert_eq!(cycle(R24), 1);
  }

  // §5.1's wide counts: in u64 these overflow.
  #[test]
  fn wide_counts() {
    let n = 383_923_244_958u64;
    assert!(n as u128 * 48_048_000 > u64::MAX as u128);
    assert_eq!(samples_before(R24, n), 768_614_336_405_916);
    assert_eq!(
      timecode_frames(R60, 24_019_198_012_642_645),
      29_994_003_512_292
    );
    assert_eq!(timecode_frames(R25, 96_001), 51);
    assert_eq!(timecode_frames(R25, 96_000), 50);
  }

  // §8.4's K at each W the text gives.
  #[test]
  fn k() {
    assert_eq!(packet_limit(R25, 2), Some(1921));
    assert_eq!(packet_limit(R25, 3), Some(3841));
    assert_eq!(packet_limit(R25, 4), Some(5761));
    assert_eq!(packet_limit(R25, 25), Some(46_081));
    assert_eq!(packet_limit(R30, 2), Some(1602));
    assert_eq!(packet_limit(R30, 3), Some(3204));
    assert_eq!(packet_limit(R30, 4), Some(4805));
    assert_eq!(packet_limit(R60, 2), Some(801));
    assert_eq!(packet_limit(R60, 3), Some(1602));
    assert_eq!(packet_limit(R60, 4), Some(2403));
  }

  fn tc(h: u8, m: u8, s: u8, f: u8, drop: bool) -> Timecode {
    Timecode {
      hours: h,
      minutes: m,
      seconds: s,
      frames: f,
      drop,
    }
  }

  // §7 and L10's listed counts.
  #[test]
  fn timecode() {
    assert_eq!(timecode_count(R30, tc(0, 0, 0, 0, true)), Some(0));
    assert_eq!(timecode_count(R30, tc(0, 0, 59, 29, true)), Some(1799));
    assert_eq!(timecode_count(R30, tc(0, 1, 0, 2, true)), Some(1800));
    assert_eq!(timecode_count(R30, tc(0, 10, 0, 0, true)), Some(17_982));
    assert_eq!(
      timecode_count(R30, tc(23, 59, 59, 29, true)),
      Some(2_589_407)
    );
    assert_eq!(timecode_count(R60, tc(0, 0, 59, 59, true)), Some(3599));
    assert_eq!(timecode_count(R60, tc(0, 1, 0, 4, true)), Some(3600));
    assert_eq!(
      timecode_count(R60, tc(23, 59, 59, 59, true)),
      Some(5_178_815)
    );
    assert_eq!(
      timecode_count(R25, tc(23, 59, 59, 24, false)),
      Some(25 * 86_400 - 1)
    );
    // Refused.
    assert_eq!(timecode_count(R25, tc(24, 0, 0, 0, false)), None);
    assert_eq!(timecode_count(R25, tc(0, 0, 0, 0, true)), None);
    assert_eq!(timecode_count(R30, tc(0, 1, 0, 0, true)), None);
    assert_eq!(timecode_count(R30, tc(0, 1, 0, 1, true)), None);
    assert_eq!(timecode_count(R60, tc(0, 1, 0, 3, true)), None);
    assert_eq!(timecode_count(R25, tc(0, 0, 0, 25, false)), None);
    assert_eq!(timecode_count(R25, tc(0, 60, 0, 0, false)), None);
    assert_eq!(timecode_count(R24, tc(0, 0, 0, 0, true)), None);
  }
}
