//! L10's counter: a timecode label and its frame count, counted minute by
//! minute (ST 12-1 drop-frame counting), not by the writer's closed form.

/// A timecode label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Label {
  /// Hours, 0–23.
  pub hours: u8,
  /// Minutes.
  pub minutes: u8,
  /// Seconds.
  pub seconds: u8,
  /// Frames.
  pub frames: u8,
  /// Drop frame.
  pub drop: bool,
}

/// The frames a drop-frame minute skips at the start of each minute but
/// every tenth: 2 at 30000/1001, 4 at 60000/1001.
fn dropped(rate: (u32, u32)) -> Option<u32> {
  match rate {
    (30000, 1001) => Some(2),
    (60000, 1001) => Some(4),
    _ => None,
  }
}

/// The rounded timecode base, ⌊rate + ½⌋.
pub fn base(rate: (u32, u32)) -> u32 {
  ((2 * rate.0 as u64 + rate.1 as u64) / (2 * rate.1 as u64)) as u32
}

/// The count of a label at a rate, counting each minute before it; `None`
/// where the label names no frame.
pub fn count(rate: (u32, u32), l: Label) -> Option<u64> {
  let b = base(rate) as u64;
  let d = if l.drop { dropped(rate)? as u64 } else { 0 };
  if l.hours >= 24 || l.minutes >= 60 || l.seconds >= 60 || l.frames as u64 >= b {
    return None;
  }
  let minute_frames = |m: u64| 60 * b - if !m.is_multiple_of(10) { d } else { 0 };
  let mut n = 0u64;
  for m in 0..(l.hours as u64 * 60 + l.minutes as u64) {
    n += minute_frames(m);
  }
  let m = l.hours as u64 * 60 + l.minutes as u64;
  // In a minute that drops, labels :00;00 to :00;(d − 1) do not exist.
  if !m.is_multiple_of(10) && l.seconds == 0 && (l.frames as u64) < d {
    return None;
  }
  let within = l.seconds as u64 * b + l.frames as u64;
  let skipped = if !m.is_multiple_of(10) { d } else { 0 };
  Some(n + within - skipped)
}

/// The label of a count, counting minute by minute; `None` past a day.
pub fn label(rate: (u32, u32), drop: bool, count: u64) -> Option<Label> {
  let b = base(rate) as u64;
  let d = if drop { dropped(rate)? as u64 } else { 0 };
  let mut left = count;
  let mut m = 0u64;
  loop {
    let len = 60 * b - if !m.is_multiple_of(10) { d } else { 0 };
    if left < len {
      break;
    }
    left -= len;
    m += 1;
    if m >= 24 * 60 {
      return None;
    }
  }
  let within = left + if !m.is_multiple_of(10) { d } else { 0 };
  Some(Label {
    hours: (m / 60) as u8,
    minutes: (m % 60) as u8,
    seconds: (within / b) as u8,
    frames: (within % b) as u8,
    drop,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn l(h: u8, m: u8, s: u8, f: u8, drop: bool) -> Label {
    Label {
      hours: h,
      minutes: m,
      seconds: s,
      frames: f,
      drop,
    }
  }

  #[test]
  fn design_counts() {
    let df30 = (30000, 1001);
    let df60 = (60000, 1001);
    assert_eq!(count(df30, l(0, 0, 0, 0, true)), Some(0));
    assert_eq!(count(df30, l(0, 0, 59, 29, true)), Some(1799));
    assert_eq!(count(df30, l(0, 1, 0, 2, true)), Some(1800));
    assert_eq!(count(df30, l(0, 10, 0, 0, true)), Some(17_982));
    assert_eq!(count(df30, l(23, 59, 59, 29, true)), Some(2_589_407));
    assert_eq!(count(df60, l(0, 0, 59, 59, true)), Some(3599));
    assert_eq!(count(df60, l(0, 1, 0, 4, true)), Some(3600));
    assert_eq!(count(df60, l(23, 59, 59, 59, true)), Some(5_178_815));
    assert_eq!(
      count((25, 1), l(23, 59, 59, 24, false)),
      Some(25 * 86_400 - 1)
    );
    assert_eq!(count((25, 1), l(24, 0, 0, 0, false)), None);
    assert_eq!(count((25, 1), l(0, 0, 0, 0, true)), None);
    assert_eq!(count(df30, l(0, 1, 0, 0, true)), None);
    assert_eq!(count(df60, l(0, 1, 0, 3, true)), None);
    for n in [0, 1799, 1800, 17_982, 2_589_407] {
      assert_eq!(count(df30, label(df30, true, n).unwrap()), Some(n));
    }
    assert_eq!(label(df60, true, 3600), Some(l(0, 1, 0, 4, true)));
  }
}
