# UNRELEASED

FEATURES

- The core of the MXF writer ([findit-studio/mediaio#93], stage 1): sans-I/O, no dependencies, no `unsafe`, one allocation per file.
  - `plan`: a `Spec` judged and refused by name (the edit rate, the CID, an interlaced CID's rate, the start timecode, `created`, the product strings, the pattern, each sound track's bits and channels, the window), and the file sized: the head, each edit unit, the tail, the rings an adapter keeps, the limits of a file of 2⁶³ − 1 bytes and of an OP-Atom clip of 2⁵⁶ − 1.
  - OP1a (ST 378) with one VC-3 track and 1 to 16 PCM tracks of 16 or 24 bits, frame-wrapped (ST 379-2), at 23.976, 24, 25, 29.97, 30, 50, 59.94 and 60 frames a second, the sound's cadence exact at each and its fills where it varies; OP-Atom (ST 390) with one VC-3 track or one mono PCM track, clip-wrapped, a single picture relabelled frame-wrapped.
  - The header metadata of ST 377-1: the partition packs, the primer, the Preface, Identification, ContentStorage and EssenceContainerData, the Material and File Packages with their tracks, sequences, clips and timecode, the CDCI and Wave descriptors (with the declared colour), the index segment and the RIP; every identity derived from the spec, a seed and `created`.
  - `vc3::check`: a picture judged against the descriptor its CID declares, the frame size and every header field the descriptor states, without allocating; a bottom-field-first picture named.
  - `Writer` (feature `alloc`): the head at open, the pieces of each OP1a package (the writer's own bytes borrowed, the caller's picture, samples and silence named), the clip's growth, and at finish the tail and the two runs of the head rewritten in place, with the map of every field they change.
- `mxfgoat-check`: the strict reader the laws hold every file to, a crate of the workspace that shares no code with the core.

[findit-studio/mediaio#93]: https://github.com/findit-studio/mediaio/issues/93
