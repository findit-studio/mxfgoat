//! L12, the core's share (design §9.1, §10.4): `plan` allocates nothing;
//! `open` makes exactly one allocation, of exactly the head and the tail,
//! and no reallocation; `head`, `admit_picture`, `unit`, `append`,
//! `field_map` and `finish` make none of either, over whole sessions of
//! every pattern, the drain's silence included.

mod common;

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  sync::atomic::{AtomicUsize, Ordering},
};

use common::Desc;
use mxfgoat::{Pattern, Piece, Writer, plan};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static LAST: AtomicUsize = AtomicUsize::new(0);

thread_local! {
  static ON: Cell<bool> = const { Cell::new(false) };
}

fn counting() -> bool {
  ON.with(Cell::get)
}

// SAFETY: every call is forwarded to the system allocator unchanged; the
// counters are atomics, and the flag is a const-initialised thread-local.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, l: Layout) -> *mut u8 {
    if counting() {
      ALLOCS.fetch_add(1, Ordering::SeqCst);
      LAST.store(l.size(), Ordering::SeqCst);
    }
    unsafe { System.alloc(l) }
  }
  unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
    if counting() {
      ALLOCS.fetch_add(1, Ordering::SeqCst);
      LAST.store(l.size(), Ordering::SeqCst);
    }
    unsafe { System.alloc_zeroed(l) }
  }
  unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
    if counting() {
      REALLOCS.fetch_add(1, Ordering::SeqCst);
    }
    unsafe { System.realloc(p, l, n) }
  }
  unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
    unsafe { System.dealloc(p, l) }
  }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `f` with this thread's allocations counted: (allocations,
/// reallocations, the last allocation's size).
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
  ALLOCS.store(0, Ordering::SeqCst);
  REALLOCS.store(0, Ordering::SeqCst);
  LAST.store(0, Ordering::SeqCst);
  ON.with(|c| c.set(true));
  let out = f();
  ON.with(|c| c.set(false));
  (
    out,
    ALLOCS.load(Ordering::SeqCst),
    REALLOCS.load(Ordering::SeqCst),
    LAST.load(Ordering::SeqCst),
  )
}

#[test]
fn one_allocation_per_file() {
  let specs = [
    (
      Desc::new(Pattern::Op1a, (25, 1), Some(1237), &[(1, 24), (1, 24)]),
      50u64,
      0u64,
    ),
    (
      Desc::new(
        Pattern::Op1a,
        (30000, 1001),
        Some(1242),
        &[(1, 16), (2, 24)],
      ),
      10,
      0,
    ),
    (
      Desc::new(Pattern::Op1a, (60000, 1001), Some(1252), &[(1, 24); 16]),
      10,
      0,
    ),
    (
      Desc::new(Pattern::Op1a, (24000, 1001), Some(1253), &[(1, 24)]),
      48,
      1000,
    ),
    (Desc::new(Pattern::Vc3Atom, (25, 1), Some(1237), &[]), 2, 0),
    (Desc::new(Pattern::Vc3Atom, (25, 1), Some(1237), &[]), 1, 0),
    (
      Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 24)]),
      96_001,
      0,
    ),
  ];
  for (d, units, short) in &specs {
    let spec = d.spec();
    let (p, allocs, reallocs, _) = counted(|| plan(&spec).unwrap());
    assert_eq!((allocs, reallocs), (0, 0), "plan allocates nothing");
    let reservation = p.reservation() as usize;
    let (w, allocs, reallocs, size) = counted(|| Writer::open(p).unwrap());
    assert_eq!((allocs, reallocs), (1, 0), "{d:?}: one allocation at open");
    assert_eq!(size, reservation, "{d:?}: of exactly the head and the tail");
    let mut w = w;
    let tracks = d.tracks.len();
    let shape = *w.shape();
    let mut supplied = [0u32; 16];
    let mut sink = 0usize;
    let (_, allocs, reallocs, _) = counted(|| {
      sink += w.head().len() + w.field_map().len();
      match d.pattern {
        Pattern::Op1a => {
          let end = shape.samples_before(*units) as u64 - short;
          for n in 0..*units {
            w.admit_picture().unwrap();
            let c = shape.samples_before(n) as u64;
            let s = shape.samples_in(n);
            for (i, k) in supplied[..tracks].iter_mut().enumerate() {
              *k = if i == 0 {
                end.saturating_sub(c).min(s as u64) as u32
              } else {
                s
              };
            }
            for piece in w.unit(&supplied[..tracks]).unwrap() {
              sink += match piece {
                Piece::Own(b) => b.len(),
                Piece::Picture => 1,
                Piece::Sound { samples, .. } | Piece::Silence { samples, .. } => samples as usize,
              };
            }
          }
        }
        _ => {
          for _ in 0..*units.min(&100) {
            w.append(shape.unit_bytes()).unwrap();
          }
          if *units > 100 {
            w.append((units - 100) * shape.unit_bytes()).unwrap();
          }
        }
      }
      sink += w.field_map().len();
      let done = w.finish().unwrap();
      sink += done.tail.len() + done.runs[0].1.len() + done.runs[1].1.len();
    });
    assert_eq!(
      (allocs, reallocs),
      (0, 0),
      "{d:?}: nothing per unit and at finish"
    );
    assert!(sink > 0);
  }
}

/// §9.2: the writer's state, measured. The design's component bounds
/// (field map 1,504, scratch 1,380, plan and counters under 512) sum to
/// 3,396 bytes; the field entries are at most 16 bytes (12 where `u64`
/// aligns to 4, as on i686) and the pieces of one package, returned by
/// value, 51 entries of at most 24.
#[test]
fn sizes() {
  use std::mem::size_of;
  assert!(
    size_of::<mxfgoat::Field>() <= 16,
    "{}",
    size_of::<mxfgoat::Field>()
  );
  assert!(
    size_of::<mxfgoat::Pieces<'_>>() <= 1232,
    "{}",
    size_of::<mxfgoat::Pieces<'_>>()
  );
  assert!(
    size_of::<Writer>() <= 1504 + 1380 + 512,
    "{}",
    size_of::<Writer>()
  );
}
