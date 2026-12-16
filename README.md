<div align="center">
<h1>mxfgoat</h1>
</div>
<div align="center">

A pure-Rust, sans-I/O MXF writer: OP1a and OP-Atom with VC-3 and PCM, one allocation per file, no dependencies.

[<img alt="github" src="https://img.shields.io/badge/github-findit--studio/mxfgoat-8da0cb?style=for-the-badge&logo=Github" height="22">][Github-url]
<img alt="LoC" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fgist.githubusercontent.com%2Fal8n%2F327b2a8aef9003246e45c6e47fe63937%2Fraw%2Fmxfgoat" height="22">
[<img alt="Build" src="https://img.shields.io/github/actions/workflow/status/findit-studio/mxfgoat/ci.yml?logo=Github-Actions&style=for-the-badge" height="22">][CI-url]
[<img alt="codecov" src="https://img.shields.io/codecov/c/gh/findit-studio/mxfgoat?style=for-the-badge&token=6R3QFWRWHL&logo=codecov" height="22">][codecov-url]

[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-mxfgoat-66c2a5?style=for-the-badge&labelColor=555555&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">][doc-url]
[<img alt="crates.io" src="https://img.shields.io/crates/v/mxfgoat?style=for-the-badge&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iaXNvLTg4NTktMSI/Pg0KPCEtLSBHZW5lcmF0b3I6IEFkb2JlIElsbHVzdHJhdG9yIDE5LjAuMCwgU1ZHIEV4cG9ydCBQbHVnLUluIC4gU1ZHIFZlcnNpb246IDYuMDAgQnVpbGQgMCkgIC0tPg0KPHN2ZyB2ZXJzaW9uPSIxLjEiIGlkPSJMYXllcl8xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIiB4PSIwcHgiIHk9IjBweCINCgkgdmlld0JveD0iMCAwIDUxMiA1MTIiIHhtbDpzcGFjZT0icHJlc2VydmUiPg0KPGc+DQoJPGc+DQoJCTxwYXRoIGQ9Ik0yNTYsMEwzMS41MjgsMTEyLjIzNnYyODcuNTI4TDI1Niw1MTJsMjI0LjQ3Mi0xMTIuMjM2VjExMi4yMzZMMjU2LDB6IE0yMzQuMjc3LDQ1Mi41NjRMNzQuOTc0LDM3Mi45MTNWMTYwLjgxDQoJCQlsMTU5LjMwMyw3OS42NTFWNDUyLjU2NHogTTEwMS44MjYsMTI1LjY2MkwyNTYsNDguNTc2bDE1NC4xNzQsNzcuMDg3TDI1NiwyMDIuNzQ5TDEwMS44MjYsMTI1LjY2MnogTTQzNy4wMjYsMzcyLjkxMw0KCQkJbC0xNTkuMzAzLDc5LjY1MVYyNDAuNDYxbDE1OS4zMDMtNzkuNjUxVjM3Mi45MTN6IiBmaWxsPSIjRkZGIi8+DQoJPC9nPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPC9zdmc+DQo=" height="22">][crates-url]
[<img alt="crates.io" src="https://img.shields.io/crates/d/mxfgoat?color=critical&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBzdGFuZGFsb25lPSJubyI/PjwhRE9DVFlQRSBzdmcgUFVCTElDICItLy9XM0MvL0RURCBTVkcgMS4xLy9FTiIgImh0dHA6Ly93d3cudzMub3JnL0dyYXBoaWNzL1NWRy8xLjEvRFREL3N2ZzExLmR0ZCI+PHN2ZyB0PSIxNjQ1MTE3MzMyOTU5IiBjbGFzcz0iaWNvbiIgdmlld0JveD0iMCAwIDEwMjQgMTAyNCIgdmVyc2lvbj0iMS4xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHAtaWQ9IjM0MjEiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkzIiB3aWR0aD0iNDgiIGhlaWdodD0iNDgiIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIj48ZGVmcz48c3R5bGUgdHlwZT0idGV4dC9jc3MiPjwvc3R5bGU+PC9kZWZzPjxwYXRoIGQ9Ik00NjkuMzEyIDU3MC4yNHYtMjU2aDg1LjM3NnYyNTZoMTI4TDUxMiA3NTYuMjg4IDM0MS4zMTIgNTcwLjI0aDEyOHpNMTAyNCA2NDAuMTI4QzEwMjQgNzgyLjkxMiA5MTkuODcyIDg5NiA3ODcuNjQ4IDg5NmgtNTEyQzEyMy45MDQgODk2IDAgNzYxLjYgMCA1OTcuNTA0IDAgNDUxLjk2OCA5NC42NTYgMzMxLjUyIDIyNi40MzIgMzAyLjk3NiAyODQuMTYgMTk1LjQ1NiAzOTEuODA4IDEyOCA1MTIgMTI4YzE1Mi4zMiAwIDI4Mi4xMTIgMTA4LjQxNiAzMjMuMzkyIDI2MS4xMkM5NDEuODg4IDQxMy40NCAxMDI0IDUxOS4wNCAxMDI0IDY0MC4xOTJ6IG0tMjU5LjItMjA1LjMxMmMtMjQuNDQ4LTEyOS4wMjQtMTI4Ljg5Ni0yMjIuNzItMjUyLjgtMjIyLjcyLTk3LjI4IDAtMTgzLjA0IDU3LjM0NC0yMjQuNjQgMTQ3LjQ1NmwtOS4yOCAyMC4yMjQtMjAuOTI4IDIuOTQ0Yy0xMDMuMzYgMTQuNC0xNzguMzY4IDEwNC4zMi0xNzguMzY4IDIxNC43MiAwIDExNy45NTIgODguODMyIDIxNC40IDE5Ni45MjggMjE0LjRoNTEyYzg4LjMyIDAgMTU3LjUwNC03NS4xMzYgMTU3LjUwNC0xNzEuNzEyIDAtODguMDY0LTY1LjkyLTE2NC45MjgtMTQ0Ljk2LTE3MS43NzZsLTI5LjUwNC0yLjU2LTUuODg4LTMwLjk3NnoiIGZpbGw9IiNmZmZmZmYiIHAtaWQ9IjM0MjIiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkwIiBjbGFzcz0iIj48L3BhdGg+PC9zdmc+&style=for-the-badge" height="22">][crates-url]
<img alt="license" src="https://img.shields.io/badge/License-Apache%202.0/MIT-blue.svg?style=for-the-badge&fontColor=white&logoColor=f5c076&logo=data:image/svg+xml;base64,PCFET0NUWVBFIHN2ZyBQVUJMSUMgIi0vL1czQy8vRFREIFNWRyAxLjEvL0VOIiAiaHR0cDovL3d3dy53My5vcmcvR3JhcGhpY3MvU1ZHLzEuMS9EVEQvc3ZnMTEuZHRkIj4KDTwhLS0gVXBsb2FkZWQgdG86IFNWRyBSZXBvLCB3d3cuc3ZncmVwby5jb20sIFRyYW5zZm9ybWVkIGJ5OiBTVkcgUmVwbyBNaXhlciBUb29scyAtLT4KPHN2ZyBmaWxsPSIjZmZmZmZmIiBoZWlnaHQ9IjgwMHB4IiB3aWR0aD0iODAwcHgiIHZlcnNpb249IjEuMSIgaWQ9IkNhcGFfMSIgeG1sbnM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDAvc3ZnIiB4bWxuczp4bGluaz0iaHR0cDovL3d3dy53My5vcmcvMTk5OS94bGluayIgdmlld0JveD0iMCAwIDI3Ni43MTUgMjc2LjcxNSIgeG1sOnNwYWNlPSJwcmVzZXJ2ZSIgc3Ryb2tlPSIjZmZmZmZmIj4KDTxnIGlkPSJTVkdSZXBvX2JnQ2FycmllciIgc3Ryb2tlLXdpZHRoPSIwIi8+Cg08ZyBpZD0iU1ZHUmVwb190cmFjZXJDYXJyaWVyIiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiLz4KDTxnIGlkPSJTVkdSZXBvX2ljb25DYXJyaWVyIj4gPGc+IDxwYXRoIGQ9Ik0xMzguMzU3LDBDNjIuMDY2LDAsMCw2Mi4wNjYsMCwxMzguMzU3czYyLjA2NiwxMzguMzU3LDEzOC4zNTcsMTM4LjM1N3MxMzguMzU3LTYyLjA2NiwxMzguMzU3LTEzOC4zNTcgUzIxNC42NDgsMCwxMzguMzU3LDB6IE0xMzguMzU3LDI1OC43MTVDNzEuOTkyLDI1OC43MTUsMTgsMjA0LjcyMywxOCwxMzguMzU3UzcxLjk5MiwxOCwxMzguMzU3LDE4IHMxMjAuMzU3LDUzLjk5MiwxMjAuMzU3LDEyMC4zNTdTMjA0LjcyMywyNTguNzE1LDEzOC4zNTcsMjU4LjcxNXoiLz4gPHBhdGggZD0iTTE5NC43OTgsMTYwLjkwM2MtNC4xODgtMi42NzctOS43NTMtMS40NTQtMTIuNDMyLDIuNzMyYy04LjY5NCwxMy41OTMtMjMuNTAzLDIxLjcwOC0zOS42MTQsMjEuNzA4IGMtMjUuOTA4LDAtNDYuOTg1LTIxLjA3OC00Ni45ODUtNDYuOTg2czIxLjA3Ny00Ni45ODYsNDYuOTg1LTQ2Ljk4NmMxNS42MzMsMCwzMC4yLDcuNzQ3LDM4Ljk2OCwyMC43MjMgYzIuNzgyLDQuMTE3LDguMzc1LDUuMjAxLDEyLjQ5NiwyLjQxOGM0LjExOC0yLjc4Miw1LjIwMS04LjM3NywyLjQxOC0xMi40OTZjLTEyLjExOC0xNy45MzctMzIuMjYyLTI4LjY0NS01My44ODItMjguNjQ1IGMtMzUuODMzLDAtNjQuOTg1LDI5LjE1Mi02NC45ODUsNjQuOTg2czI5LjE1Miw2NC45ODYsNjQuOTg1LDY0Ljk4NmMyMi4yODEsMCw0Mi43NTktMTEuMjE4LDU0Ljc3OC0zMC4wMDkgQzIwMC4yMDgsMTY5LjE0NywxOTguOTg1LDE2My41ODIsMTk0Ljc5OCwxNjAuOTAzeiIvPiA8L2c+IDwvZz4KDTwvc3ZnPg==" height="22">

English | [简体中文][zh-cn-url]

</div>

## Overview

`mxfgoat` writes MXF files (SMPTE ST 377-1) for an editor to open directly: OP1a (ST 378) with one VC-3 picture track (ST 2019-4) and 1 to 16 PCM sound tracks (ST 382), frame-wrapped (ST 379-2), and OP-Atom (ST 390) with one VC-3 track or one mono PCM track, clip-wrapped, the files Avid Media Composer imports. It was made for [findit-studio/mediaio#93], whose stage 1 it is.

The crate is the core: it reads no packet and writes no file. It judges a file's spec and sizes it, makes the one allocation it ever makes, the head and the tail, and hands back the bytes it owns and the plan of each content package, naming the caller's essence where it goes. The caller, mediaio's adapter, owns the sink, every write and every seek.

| item | what it is | it needs |
|---|---|---|
| `plan` | judges a `Spec` (refusals by name) and sizes the file: the head, each edit unit, the tail, the limits | `core` |
| `vc3::check` | judges one VC-3 picture against the descriptor its CID declares: the frame size and every header field the descriptor states | `core` |
| the cadence | the samples of each edit unit at 48 kHz, `samples_before` and `samples_in`, exact at every rate | `core` |
| `Writer` | the file: `open`, `head`, `admit_picture` and `unit` for each OP1a package, `append` for an OP-Atom clip, `finish` | `alloc` |

Nothing allocates but `Writer::open`, once, exactly the head and the tail (`try_reserve_exact`); nothing allocates per package. There is no `unsafe` code.

## Status

Stage 1's core and its strict reader are written and held to the readers below; nothing is published. The adapter that drives the core over a sink, `MxfMuxer` in mediaio, is the next piece.

## Example

```rust
use mxfgoat::{Colour, Pattern, Pcm, Piece, Rate, Spec, Timecode, Timestamp, Writer, ZEROS, plan};

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let sound = [Pcm::new(2, 24)];
  let spec = Spec {
    pattern: Pattern::Op1a,
    rate: Rate::new(25, 1),
    cid: Some(1237),
    sound: &sound,
    colour: Colour::default(),
    start: Timecode::default(),
    seed: [7; 16],
    created: Timestamp { year: 2026, month: 12, day: 16, hour: 0, minute: 0, second: 0, quarter_ms: 0 },
    company: "findit-studio",
    product: "mxfgoat",
    version: "0.1.0",
    window: 8,
  };
  let mut w = Writer::open(plan(&spec)?)?;
  let mut file = w.head().to_vec();

  // One package: a picture of the CID's frame size and 1,920 samples.
  let picture = vec![0u8; w.shape().picture_bytes().unwrap() as usize];
  let samples = vec![0u8; 1920 * 6];
  w.admit_picture()?;
  for piece in w.unit(&[1920])? {
    match piece {
      Piece::Own(bytes) => file.extend_from_slice(bytes),
      Piece::Picture => file.extend_from_slice(&picture),
      Piece::Sound { samples: n, .. } => file.extend_from_slice(&samples[..n as usize * 6]),
      Piece::Silence { samples: n, .. } => file.extend_from_slice(&ZEROS[..n as usize * 6]),
    }
  }

  // The tail at the end, then the two runs of the head rewritten in place.
  let done = w.finish()?;
  file.extend_from_slice(done.tail);
  for (at, run) in done.runs {
    file[at as usize..at as usize + run.len()].copy_from_slice(run);
  }
  assert_eq!(file.len() as u64, w.shape().file_len(1).unwrap());
  Ok(())
}
```

## What the caller owes it

- **Pictures it has judged.** The descriptor states a picture's layout, raster, depth and CID; `vc3::check` proves a picture agrees, and the caller refuses one that does not, before `admit_picture`.
- **Every package it admits.** In OP1a a package's sound is the cadence's (`Shape::samples_in`); a track that has ended is given fewer samples and the rest is written as silence from `ZEROS`. `finish` refuses while an admitted picture's package is unwritten.
- **The head's two runs rewritten.** `finish` yields the tail, written where the file ends, and the bytes of the header partition and of the body pack (with an OP-Atom clip's key and length), written again at their offsets; `field_map` names every field that changes.
- **A seed.** Every identity the file carries is derived from the spec, the seed and `created`; the same three make the same file, byte for byte.

## Features

- `std` (default): implies `alloc`.
- `alloc`: `Writer`. Without it the crate is `no_std` and allocates nothing: `plan`, the cadence and `vc3::check`.
- `test-support`: `Writer::skip_units`, which advances a session without its bytes, so that a test reaches the limits of a file of 2⁶³ bytes.

## Tests

The laws in `tests/` hold every file the core writes to a strict reader, `mxfgoat-check`, a crate of this workspace that shares no code with the core: its keys, labels and tags are typed again from the standards, so that a wrong constant has to be wrong twice to pass. It walks the KLV, checks the partitions, the primer, every set and reference, the index and the essence, predicts the whole file from the spec alone and compares them byte for byte, and checks the rewrites at finish against the bytes written before. `tests/golden.rs` holds the core to the design's reference builder on 52 files, byte for byte.

`tests/readers.rs` writes files of pictures from FFmpeg's own VC-3 encoder at every CID and of PCM, opens each directly with FFmpeg 9.0.x (`ffprobe` and the decoders), bmx's `mxf2raw` and MediaInfo, and holds what they read to what was written: the pictures copied out byte for byte, the sound decoded to the samples written and the silence after them, the rates, rasters, field order, timecodes, durations, strings and colour. The programs are found on the `PATH`, or where `MXFGOAT_FFMPEG`, `MXFGOAT_FFPROBE`, `MXFGOAT_MXF2RAW` and `MXFGOAT_MEDIAINFO` point; a reading whose program is missing, or an FFmpeg other than 9.0.x, is skipped and says why. With `MXFGOAT_READERS=required` it fails instead: CI's `readers` lane sets it, over FFmpeg 9.0.2 and bmx at `278a902` built from their sources (`ci/ffmpeg.sh`, `ci/bmx.sh`).

`cargo bench --bench units` measures a package's pieces, a package copied into a sink, and a file's plan, open and finish.

#### License

`mxfgoat` is under the terms of both the MIT license and the
Apache License (Version 2.0).

See [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT) for details.

Copyright (c) 2026 FinDIT Studio authors.

[Github-url]: https://github.com/findit-studio/mxfgoat/
[CI-url]: https://github.com/findit-studio/mxfgoat/actions/workflows/ci.yml
[doc-url]: https://docs.rs/mxfgoat
[crates-url]: https://crates.io/crates/mxfgoat
[codecov-url]: https://app.codecov.io/gh/findit-studio/mxfgoat/
[zh-cn-url]: https://github.com/findit-studio/mxfgoat/tree/main/README-zh_CN.md
[findit-studio/mediaio#93]: https://github.com/findit-studio/mediaio/issues/93
