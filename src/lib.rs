//! A sans-I/O writer of MXF files: OP1a with one VC-3 track and 1 to 16
//! PCM tracks, frame-wrapped, and OP-Atom with one VC-3 or one mono PCM
//! track, clip-wrapped (SMPTE ST 377-1, ST 378, ST 390, ST 379-2, ST 382,
//! ST 2019-4).
//!
//! The core never sees a sink or a packet. [`plan`] judges a [`Spec`] and
//! sizes the file, allocating nothing; [`Writer::open`] makes the one
//! reservation the core makes, the head and the tail, and writes the head;
//! [`Writer::unit`] yields the pieces of each OP1a content package, its
//! own bytes borrowed and the caller's essence named; [`Writer::append`]
//! counts an OP-Atom clip's growth; and [`Writer::finish`] yields the tail
//! and the two runs of the head that finish rewrites in place. The caller,
//! the adapter, owns the sink, every write and every seek.
//!
//! ```
//! # #[cfg(feature = "alloc")]
//! # fn main() -> Result<(), Box<dyn core::error::Error>> {
//! use mxfgoat::{Colour, Pattern, Pcm, Piece, Rate, Spec, Timecode, Timestamp, Writer, plan};
//!
//! let sound = [Pcm::new(2, 24)];
//! let spec = Spec {
//!   pattern: Pattern::Op1a,
//!   rate: Rate::new(25, 1),
//!   cid: Some(1237),
//!   sound: &sound,
//!   colour: Colour::default(),
//!   start: Timecode::default(),
//!   seed: [7; 16],
//!   created: Timestamp { year: 2026, month: 12, day: 16, hour: 0, minute: 0, second: 0, quarter_ms: 0 },
//!   company: "findit-studio",
//!   product: "mxfgoat",
//!   version: "0.1.0",
//!   window: 8,
//! };
//! let plan = plan(&spec)?;
//! let mut w = Writer::open(plan)?;
//! let mut file = w.head().to_vec();
//! let picture = vec![0u8; w.shape().picture_bytes().unwrap() as usize];
//! w.admit_picture()?;
//! for piece in w.unit(&[1920])? {
//!   match piece {
//!     Piece::Own(bytes) => file.extend_from_slice(bytes),
//!     Piece::Picture => file.extend_from_slice(&picture),
//!     Piece::Sound { samples, .. } | Piece::Silence { samples, .. } => {
//!       file.resize(file.len() + samples as usize * 6, 0)
//!     }
//!   }
//! }
//! let done = w.finish()?;
//! file.extend_from_slice(done.tail);
//! for (at, run) in done.runs {
//!   file[at as usize..at as usize + run.len()].copy_from_slice(run);
//! }
//! assert_eq!(file.len() as u64, w.shape().file_len(1).unwrap());
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "alloc"))]
//! # fn main() {}
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(any(feature = "std", test))]
extern crate std;

mod cadence;
mod header;
mod labels;
mod map;
mod plan;
mod sha1;
mod spec;
pub mod vc3;
#[cfg(feature = "alloc")]
mod writer;

pub use cadence::{
  max_samples, samples_before, samples_in, timecode_count, timecode_frames, varies,
};
pub use map::{Descriptor, Field, Meaning, Pack, Package, Relabel, SetKind};
pub use plan::{MAX_CLIP, MAX_FILE, MAX_SOUND_TRACKS, Plan, Shape, plan, timestamp};
pub use spec::{
  AllocError, Colour, Fault, Misuse, Pattern, Pcm, Rate, Refusal, Spec, Text, Timecode, Timestamp,
};
pub use vc3::Cid;
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
pub use writer::{Finish, MAX_PIECES, Piece, Pieces, Writer, ZEROS};
