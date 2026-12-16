<div align="center">
<h1>mxfgoat</h1>
</div>
<div align="center">

纯 Rust、Sans-I/O 的 MXF 写入器：OP1a 与 OP-Atom，VC-3 与 PCM，每个文件一次分配，无依赖。

[<img alt="github" src="https://img.shields.io/badge/github-findit--studio/mxfgoat-8da0cb?style=for-the-badge&logo=Github" height="22">][Github-url]
<img alt="LoC" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fgist.githubusercontent.com%2Fal8n%2F327b2a8aef9003246e45c6e47fe63937%2Fraw%2Fmxfgoat" height="22">
[<img alt="Build" src="https://img.shields.io/github/actions/workflow/status/findit-studio/mxfgoat/ci.yml?logo=Github-Actions&style=for-the-badge" height="22">][CI-url]
[<img alt="codecov" src="https://img.shields.io/codecov/c/gh/findit-studio/mxfgoat?style=for-the-badge&token=6R3QFWRWHL&logo=codecov" height="22">][codecov-url]

[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-mxfgoat-66c2a5?style=for-the-badge&labelColor=555555&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">][doc-url]
[<img alt="crates.io" src="https://img.shields.io/crates/v/mxfgoat?style=for-the-badge&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iaXNvLTg4NTktMSI/Pg0KPCEtLSBHZW5lcmF0b3I6IEFkb2JlIElsbHVzdHJhdG9yIDE5LjAuMCwgU1ZHIEV4cG9ydCBQbHVnLUluIC4gU1ZHIFZlcnNpb246IDYuMDAgQnVpbGQgMCkgIC0tPg0KPHN2ZyB2ZXJzaW9uPSIxLjEiIGlkPSJMYXllcl8xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIiB4PSIwcHgiIHk9IjBweCINCgkgdmlld0JveD0iMCAwIDUxMiA1MTIiIHhtbDpzcGFjZT0icHJlc2VydmUiPg0KPGc+DQoJPGc+DQoJCTxwYXRoIGQ9Ik0yNTYsMEwzMS41MjgsMTEyLjIzNnYyODcuNTI4TDI1Niw1MTJsMjI0LjQ3Mi0xMTIuMjM2VjExMi4yMzZMMjU2LDB6IE0yMzQuMjc3LDQ1Mi41NjRMNzQuOTc0LDM3Mi45MTNWMTYwLjgxDQoJCQlsMTU5LjMwMyw3OS42NTFWNDUyLjU2NHogTTEwMS44MjYsMTI1LjY2MkwyNTYsNDguNTc2bDE1NC4xNzQsNzcuMDg3TDI1NiwyMDIuNzQ5TDEwMS44MjYsMTI1LjY2MnogTTQzNy4wMjYsMzcyLjkxMw0KCQkJbC0xNTkuMzAzLDc5LjY1MVYyNDAuNDYxbDE1OS4zMDMtNzkuNjUxVjM3Mi45MTN6IiBmaWxsPSIjRkZGIi8+DQoJPC9nPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPC9zdmc+DQo=" height="22">][crates-url]
[<img alt="crates.io" src="https://img.shields.io/crates/d/mxfgoat?color=critical&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBzdGFuZGFsb25lPSJubyI/PjwhRE9DVFlQRSBzdmcgUFVCTElDICItLy9XM0MvL0RURCBTVkcgMS4xLy9FTiIgImh0dHA6Ly93d3cudzMub3JnL0dyYXBoaWNzL1NWRy8xLjEvRFREL3N2ZzExLmR0ZCI+PHN2ZyB0PSIxNjQ1MTE3MzMyOTU5IiBjbGFzcz0iaWNvbiIgdmlld0JveD0iMCAwIDEwMjQgMTAyNCIgdmVyc2lvbj0iMS4xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHAtaWQ9IjM0MjEiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkzIiB3aWR0aD0iNDgiIGhlaWdodD0iNDgiIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIj48ZGVmcz48c3R5bGUgdHlwZT0idGV4dC9jc3MiPjwvc3R5bGU+PC9kZWZzPjxwYXRoIGQ9Ik00NjkuMzEyIDU3MC4yNHYtMjU2aDg1LjM3NnYyNTZoMTI4TDUxMiA3NTYuMjg4IDM0MS4zMTIgNTcwLjI0aDEyOHpNMTAyNCA2NDAuMTI4QzEwMjQgNzgyLjkxMiA5MTkuODcyIDg5NiA3ODcuNjQ4IDg5NmgtNTEyQzEyMy45MDQgODk2IDAgNzYxLjYgMCA1OTcuNTA0IDAgNDUxLjk2OCA5NC42NTYgMzMxLjUyIDIyNi40MzIgMzAyLjk3NiAyODQuMTYgMTk1LjQ1NiAzOTEuODA4IDEyOCA1MTIgMTI4YzE1Mi4zMiAwIDI4Mi4xMTIgMTA4LjQxNiAzMjMuMzkyIDI2MS4xMkM5NDEuODg4IDQxMy40NCAxMDI0IDUxOS4wNCAxMDI0IDY0MC4xOTJ6IG0tMjU5LjItMjA1LjMxMmMtMjQuNDQ4LTEyOS4wMjQtMTI4Ljg5Ni0yMjIuNzItMjUyLjgtMjIyLjcyLTk3LjI4IDAtMTgzLjA0IDU3LjM0NC0yMjQuNjQgMTQ3LjQ1NmwtOS4yOCAyMC4yMjQtMjAuOTI4IDIuOTQ0Yy0xMDMuMzYgMTQuNC0xNzguMzY4IDEwNC4zMi0xNzguMzY4IDIxNC43MiAwIDExNy45NTIgODguODMyIDIxNC40IDE5Ni45MjggMjE0LjRoNTEyYzg4LjMyIDAgMTU3LjUwNC03NS4xMzYgMTU3LjUwNC0xNzEuNzEyIDAtODguMDY0LTY1LjkyLTE2NC45MjgtMTQ0Ljk2LTE3MS43NzZsLTI5LjUwNC0yLjU2LTUuODg4LTMwLjk3NnoiIGZpbGw9IiNmZmZmZmYiIHAtaWQ9IjM0MjIiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkwIiBjbGFzcz0iIj48L3BhdGg+PC9zdmc+&style=for-the-badge" height="22">][crates-url]
<img alt="license" src="https://img.shields.io/badge/License-Apache%202.0/MIT-blue.svg?style=for-the-badge&fontColor=white&logoColor=f5c076&logo=data:image/svg+xml;base64,PCFET0NUWVBFIHN2ZyBQVUJMSUMgIi0vL1czQy8vRFREIFNWRyAxLjEvL0VOIiAiaHR0cDovL3d3dy53My5vcmcvR3JhcGhpY3MvU1ZHLzEuMS9EVEQvc3ZnMTEuZHRkIj4KDTwhLS0gVXBsb2FkZWQgdG86IFNWRyBSZXBvLCB3d3cuc3ZncmVwby5jb20sIFRyYW5zZm9ybWVkIGJ5OiBTVkcgUmVwbyBNaXhlciBUb29scyAtLT4KPHN2ZyBmaWxsPSIjZmZmZmZmIiBoZWlnaHQ9IjgwMHB4IiB3aWR0aD0iODAwcHgiIHZlcnNpb249IjEuMSIgaWQ9IkNhcGFfMSIgeG1sbnM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDAvc3ZnIiB4bWxuczp4bGluaz0iaHR0cDovL3d3dy53My5vcmcvMTk5OS94bGluayIgdmlld0JveD0iMCAwIDI3Ni43MTUgMjc2LjcxNSIgeG1sOnNwYWNlPSJwcmVzZXJ2ZSIgc3Ryb2tlPSIjZmZmZmZmIj4KDTxnIGlkPSJTVkdSZXBvX2JnQ2FycmllciIgc3Ryb2tlLXdpZHRoPSIwIi8+Cg08ZyBpZD0iU1ZHUmVwb190cmFjZXJDYXJyaWVyIiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiLz4KDTxnIGlkPSJTVkdSZXBvX2ljb25DYXJyaWVyIj4gPGc+IDxwYXRoIGQ9Ik0xMzguMzU3LDBDNjIuMDY2LDAsMCw2Mi4wNjYsMCwxMzguMzU3czYyLjA2NiwxMzguMzU3LDEzOC4zNTcsMTM4LjM1N3MxMzguMzU3LTYyLjA2NiwxMzguMzU3LTEzOC4zNTcgUzIxNC42NDgsMCwxMzguMzU3LDB6IE0xMzguMzU3LDI1OC43MTVDNzEuOTkyLDI1OC43MTUsMTgsMjA0LjcyMywxOCwxMzguMzU3UzcxLjk5MiwxOCwxMzguMzU3LDE4IHMxMjAuMzU3LDUzLjk5MiwxMjAuMzU3LDEyMC4zNTdTMjA0LjcyMywyNTguNzE1LDEzOC4zNTcsMjU4LjcxNXoiLz4gPHBhdGggZD0iTTE5NC43OTgsMTYwLjkwM2MtNC4xODgtMi42NzctOS43NTMtMS40NTQtMTIuNDMyLDIuNzMyYy04LjY5NCwxMy41OTMtMjMuNTAzLDIxLjcwOC0zOS42MTQsMjEuNzA4IGMtMjUuOTA4LDAtNDYuOTg1LTIxLjA3OC00Ni45ODUtNDYuOTg2czIxLjA3Ny00Ni45ODYsNDYuOTg1LTQ2Ljk4NmMxNS42MzMsMCwzMC4yLDcuNzQ3LDM4Ljk2OCwyMC43MjMgYzIuNzgyLDQuMTE3LDguMzc1LDUuMjAxLDEyLjQ5NiwyLjQxOGM0LjExOC0yLjc4Miw1LjIwMS04LjM3NywyLjQxOC0xMi40OTZjLTEyLjExOC0xNy45MzctMzIuMjYyLTI4LjY0NS01My44ODItMjguNjQ1IGMtMzUuODMzLDAtNjQuOTg1LDI5LjE1Mi02NC45ODUsNjQuOTg2czI5LjE1Miw2NC45ODYsNjQuOTg1LDY0Ljk4NmMyMi4yODEsMCw0Mi43NTktMTEuMjE4LDU0Ljc3OC0zMC4wMDkgQzIwMC4yMDgsMTY5LjE0NywxOTguOTg1LDE2My41ODIsMTk0Ljc5OCwxNjAuOTAzeiIvPiA8L2c+IDwvZz4KDTwvc3ZnPg==" height="22">

[English][en-url] | 简体中文

</div>

## 概述

`mxfgoat` 写出可被剪辑软件直接打开的 MXF 文件（SMPTE ST 377-1）：OP1a（ST 378），一条 VC-3 画面轨（ST 2019-4）加 1 至 16 条 PCM 声音轨（ST 382），按帧封装（ST 379-2）；以及 OP-Atom（ST 390），一条 VC-3 轨或一条单声道 PCM 轨，按片段封装，即 Avid Media Composer 导入的文件。它为 [findit-studio/mediaio#93] 而写，是其第一阶段。

本 crate 是核心：它不读取数据包，也不写文件。它审查文件的 spec 并计算尺寸，做它唯一的一次分配（文件头与文件尾），交还它自己拥有的字节以及每个内容包的写入计划，并标明调用方的素材应写在哪里。sink、每一次写入与每一次 seek 都归调用方（mediaio 的适配器）所有。

| 项 | 作用 | 需要 |
|---|---|---|
| `plan` | 审查 `Spec`（按名称拒绝）并计算文件尺寸：文件头、每个编辑单元、文件尾、上限 | `core` |
| `vc3::check` | 按 CID 所声明的描述符审查一帧 VC-3 画面：帧大小以及描述符所声明的每个头字段 | `core` |
| 节奏（cadence） | 48 kHz 下每个编辑单元的采样数，`samples_before` 与 `samples_in`，在每种帧率下都精确 | `core` |
| `Writer` | 文件本身：`open`、`head`，OP1a 每个包的 `admit_picture` 与 `unit`，OP-Atom 片段的 `append`，`finish` | `alloc` |

除 `Writer::open` 外没有任何分配；它只分配一次，恰好是文件头与文件尾的大小（`try_reserve_exact`）；每个包都不分配。没有 `unsafe` 代码。

## 状态

第一阶段的核心与严格读取器已写成，并经下文所列读取器检验；尚未发布。在 sink 上驱动核心的适配器（mediaio 中的 `MxfMuxer`）是下一部分。

## 示例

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

  // 一个包：一帧该 CID 帧大小的画面与 1,920 个采样。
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

  // 文件尾写在末尾，然后就地重写文件头的两段。
  let done = w.finish()?;
  file.extend_from_slice(done.tail);
  for (at, run) in done.runs {
    file[at as usize..at as usize + run.len()].copy_from_slice(run);
  }
  assert_eq!(file.len() as u64, w.shape().file_len(1).unwrap());
  Ok(())
}
```

## 调用方须承担的

- **先审查画面。** 描述符声明了画面的布局、光栅、位深与 CID；`vc3::check` 证明画面与之一致，调用方在 `admit_picture` 之前拒绝不一致的画面。
- **写出每个已接纳的包。** OP1a 中每个包的声音按节奏给出（`Shape::samples_in`）；已结束的轨给出更少的采样，其余部分由 `ZEROS` 写成静音。只要有已接纳画面的包尚未写出，`finish` 就拒绝。
- **重写文件头的两段。** `finish` 交出文件尾（写在文件末尾），以及头分区与 body 分区包（OP-Atom 还含片段的 key 与 length）的字节，须在各自偏移处重写；`field_map` 列出每个会改变的字段。
- **一个种子。** 文件中的每个标识都由 spec、种子与 `created` 推出；三者相同则文件逐字节相同。

## 特性

- `std`（默认）：包含 `alloc`。
- `alloc`：`Writer`。没有它时 crate 为 `no_std` 且不做任何分配：`plan`、节奏与 `vc3::check`。
- `test-support`：`Writer::skip_units`，在不产生字节的情况下推进会话，使测试能到达 2⁶³ 字节文件的上限。

## 测试

`tests/` 中的定律用严格读取器 `mxfgoat-check` 检验核心写出的每个文件。它是本 workspace 的另一个 crate，与核心不共享任何代码：其 key、label 与 tag 都按标准重新录入，错误的常量必须错两次才会通过。它遍历 KLV，检查分区、primer、每个 set 与引用、索引与素材，仅凭 spec 预测整个文件并逐字节比较，并以 finish 之前已写出的字节检查 finish 时的重写。`tests/golden.rs` 在 52 个文件上逐字节核对核心与设计的参考构建器。

`tests/readers.rs` 用 FFmpeg 自带的 VC-3 编码器在每个 CID 下生成画面，加上 PCM 写成文件，再用 FFmpeg 9.0.x（`ffprobe` 与解码器）、bmx 的 `mxf2raw` 与 MediaInfo 直接打开，并把读出的内容与写入的内容对照：画面逐字节拷出，声音解码为写入的采样及其后的静音，帧率、光栅、场序、时间码、时长、字符串与色彩。这些程序从 `PATH` 中查找，或由 `MXFGOAT_FFMPEG`、`MXFGOAT_FFPROBE`、`MXFGOAT_MXF2RAW` 与 `MXFGOAT_MEDIAINFO` 指定；缺少程序或 FFmpeg 不是 9.0.x 时，该项读取被跳过并说明原因。设置 `MXFGOAT_READERS=required` 时改为失败：CI 的 `readers` 通道设置了它，使用从源码构建的 FFmpeg 9.0.2 与 bmx `278a902`（`ci/ffmpeg.sh`、`ci/bmx.sh`）。

`cargo bench --bench units` 测量一个包的 pieces、一个包复制进 sink 的开销，以及一个文件的 plan、open 与 finish。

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
[en-url]: https://github.com/findit-studio/mxfgoat/tree/main/README.md
[findit-studio/mediaio#93]: https://github.com/findit-studio/mediaio/issues/93
