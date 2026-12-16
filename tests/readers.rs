//! L11 and RT4, RT11 on real content (design §10.4): pictures from
//! FFmpeg's own `dnxhd` encoder at every CID and PCM from its sources,
//! written whole by the core as the adapter will, the file opened
//! directly by FFmpeg 9.0.x (ffprobe and the decoder), bmx's `mxf2raw`,
//! MediaInfo and `mxfgoat-check`.
//!
//! The tools are found on `PATH`, or at `MXFGOAT_FFMPEG`,
//! `MXFGOAT_FFPROBE`, `MXFGOAT_MXF2RAW` and `MXFGOAT_MEDIAINFO`. A
//! missing tool skips its readings, unless `MXFGOAT_READERS=required`,
//! where it fails the test (CI's readers lane).

mod common;

use std::{
  collections::HashMap,
  path::{Path, PathBuf},
  process::{Command, Output},
};

use common::{Desc, Pictures, write_session};
use mxfgoat::{Cid, Colour, Pattern, Timecode, vc3};

struct Tools {
  ffmpeg: Option<PathBuf>,
  ffprobe: Option<PathBuf>,
  mxf2raw: Option<PathBuf>,
  mediainfo: Option<PathBuf>,
}

fn find(var: &str, name: &str, probe: &str) -> Option<PathBuf> {
  let path = std::env::var_os(var).map_or_else(|| PathBuf::from(name), PathBuf::from);
  let ok = Command::new(&path)
    .arg(probe)
    .output()
    .is_ok_and(|o| o.status.success() || !o.stdout.is_empty());
  ok.then_some(path)
}

fn tools() -> Tools {
  let mut t = Tools {
    ffmpeg: find("MXFGOAT_FFMPEG", "ffmpeg", "-version"),
    ffprobe: find("MXFGOAT_FFPROBE", "ffprobe", "-version"),
    mxf2raw: find("MXFGOAT_MXF2RAW", "mxf2raw", "--version"),
    mediainfo: find("MXFGOAT_MEDIAINFO", "mediainfo", "--Version"),
  };
  let required = std::env::var("MXFGOAT_READERS").is_ok_and(|v| v == "required");
  // The readings are FFmpeg 9.0.x's (the design's are 9.0.2's): another
  // version is no reader of these laws, and is skipped as a missing one.
  for (name, found) in [("ffmpeg", &mut t.ffmpeg), ("ffprobe", &mut t.ffprobe)] {
    if let Some(f) = found {
      let v = run(Command::new(&*f).arg("-version"));
      let first = String::from_utf8_lossy(&v.stdout);
      let first = first.lines().next().unwrap_or("").to_owned();
      let nine = first.starts_with(&format!("{name} version 9.0"))
        || first.starts_with(&format!("{name} version n9.0"));
      if !nine {
        assert!(!required, "the readers are FFmpeg 9.0.x: {first}");
        eprintln!("readers: {first} is not FFmpeg 9.0.x; its readings are skipped");
        *found = None;
      }
    }
  }
  for (name, found) in [
    ("ffmpeg", &t.ffmpeg),
    ("ffprobe", &t.ffprobe),
    ("mxf2raw", &t.mxf2raw),
    ("mediainfo", &t.mediainfo),
  ] {
    if found.is_none() {
      assert!(!required, "MXFGOAT_READERS=required and no {name}");
      eprintln!("readers: no {name}; its readings are skipped");
    }
  }
  t
}

fn run(c: &mut Command) -> Output {
  let o = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
  assert!(
    o.status.success(),
    "{c:?} failed: {}",
    String::from_utf8_lossy(&o.stderr)
  );
  o
}

fn dir() -> PathBuf {
  let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("readers");
  std::fs::create_dir_all(&d).unwrap();
  d
}

const BITRATE: [(u32, &str); 10] = [
  (1235, "185M"),
  (1237, "120M"),
  (1238, "185M"),
  (1241, "185M"),
  (1242, "120M"),
  (1243, "185M"),
  (1250, "90M"),
  (1251, "90M"),
  (1252, "60M"),
  (1253, "36M"),
];

const NOISE: &str = "nullsrc=size={s}:rate=25,format={f},noise=alls=100:allf=t:all_seed=7";

/// `frames` pictures of `cid` from FFmpeg's encoder, of a content graph,
/// made once and kept.
fn encode(
  ffmpeg: &Path,
  cid: u32,
  content: &str,
  graph: &str,
  frames: u32,
  extra: &[&str],
) -> Vec<u8> {
  let c = Cid::from_number(cid).unwrap();
  let (w, h) = c.raster();
  let fmt = if c.depth() == 10 {
    "yuv422p10le"
  } else {
    "yuv422p"
  };
  let tag = extra.join("").replace(['=', ' ', ',', '+'], "");
  let path = dir().join(format!("{cid}-{content}-{frames}{tag}.dnxhd"));
  if let Ok(b) = std::fs::read(&path) {
    return b;
  }
  let mut g = graph
    .replace("{s}", &format!("{w}x{h}"))
    .replace("{f}", fmt);
  let interlaced = c.interlaced();
  if interlaced && !extra.iter().any(|e| e.contains("setfield")) {
    g.push_str(",setfield=tff");
  }
  let rate = BITRATE.iter().find(|r| r.0 == cid).unwrap().1;
  let mut cmd = Command::new(ffmpeg);
  cmd.args(["-v", "error", "-f", "lavfi", "-i", &g]);
  cmd.args([
    "-frames:v",
    &frames.to_string(),
    "-threads",
    "1",
    "-pix_fmt",
    fmt,
  ]);
  if interlaced {
    cmd.args(["-flags", "+ildct"]);
  }
  cmd.args(extra);
  cmd.args(["-c:v", "dnxhd", "-b:v", rate, "-f", "dnxhd", "pipe:1"]);
  let out = run(&mut cmd).stdout;
  assert_eq!(
    out.len(),
    frames as usize * c.frame_size() as usize,
    "{cid} {content}"
  );
  let tmp = path.with_extension("part");
  std::fs::write(&tmp, &out).unwrap();
  std::fs::rename(&tmp, &path).unwrap();
  out
}

/// `samples` of a sine per channel at 48 kHz, as FFmpeg's sources make it,
/// little-endian at `bits`; each track and channel its own frequency.
fn pcm(ffmpeg: &Path, track: usize, channels: u8, bits: u8, samples: u64) -> Vec<u8> {
  let path = dir().join(format!("pcm-{track}-{channels}-{bits}-{samples}.raw"));
  if let Ok(b) = std::fs::read(&path) {
    return b;
  }
  let exprs: Vec<String> = (0..channels)
    .map(|c| {
      format!(
        "0.5*sin({}*2*PI*t)",
        220 + 37 * track as u32 + 101 * c as u32
      )
    })
    .collect();
  let src = format!(
    "aevalsrc={}:s=48000:d={}",
    exprs.join("|"),
    samples as f64 / 48_000.0 + 0.1
  );
  let fmt = if bits == 16 { "s16le" } else { "s24le" };
  let out = run(Command::new(ffmpeg).args([
    "-v",
    "error",
    "-f",
    "lavfi",
    "-i",
    &src,
    "-c:a",
    &format!("pcm_{fmt}"),
    "-f",
    fmt,
    "pipe:1",
  ]))
  .stdout;
  let ba = channels as usize * bits as usize / 8;
  let out = out[..samples as usize * ba].to_vec();
  std::fs::write(&path, &out).unwrap();
  out
}

/// The inputs of a real session, for the strict reader.
struct Real<'a> {
  frame: usize,
  pictures: &'a [u8],
  pcm: &'a [Vec<u8>],
  tracks: &'a [(u8, u8)],
  ends: Vec<u64>,
}

impl mxfgoat_check::Inputs for Real<'_> {
  fn picture(&self, n: u64) -> Vec<u8> {
    let k = n as usize % (self.pictures.len() / self.frame);
    self.pictures[k * self.frame..(k + 1) * self.frame].to_vec()
  }
  fn sound(&self, track: usize, from: u64, count: u64) -> Vec<u8> {
    let (c, b) = self.tracks[track];
    let ba = c as usize * b as usize / 8;
    let real = self.ends[track].saturating_sub(from).min(count) as usize;
    let mut v = self.pcm[track][from as usize * ba..(from as usize + real) * ba].to_vec();
    v.resize(count as usize * ba, 0);
    v
  }
}

/// `key=value` lines of ffprobe's flat writer.
fn flat(o: &[u8]) -> HashMap<String, String> {
  String::from_utf8_lossy(o)
    .lines()
    .filter_map(|l| l.split_once('='))
    .map(|(k, v)| (k.to_string(), v.trim_matches('"').to_string()))
    .collect()
}

fn label(t: Timecode) -> String {
  let sep = if t.drop { ';' } else { ':' };
  format!(
    "{:02}:{:02}:{:02}{sep}{:02}",
    t.hours, t.minutes, t.seconds, t.frames
  )
}

fn sha1_hex(b: &[u8]) -> String {
  mxfgoat_check::digest::hex(&mxfgoat_check::digest::sha1(b))
}

struct Case {
  desc: Desc,
  units: u64,
  short: Vec<u64>,
  content: &'static str,
}

/// Writes a case with real pictures and sound, then reads it back.
fn read_back(t: &Tools, case: &Case) {
  let Some(ffmpeg) = &t.ffmpeg else { return };
  let d = &case.desc;
  let name = format!(
    "{:?}-{}x{}-{:?}-{}-{}",
    d.pattern,
    d.rate.0,
    d.rate.1,
    d.cid,
    d.tracks.len(),
    case.units
  );
  let frames = match d.pattern {
    Pattern::SoundAtom => 0,
    _ => case.units.min(48) as u32,
  };
  let pictures = d.cid.map_or_else(Vec::new, |cid| {
    encode(
      ffmpeg,
      cid,
      case.content,
      "gradients=size={s}:rate=25:c0=black:c1=white:x0=0:y0=0:x1=1279:y1=719:speed=0.05:seed=7,format={f}",
      frames,
      &[],
    )
  });
  let frame = d
    .cid
    .map_or(0, |c| Cid::from_number(c).unwrap().frame_size() as usize);
  let tracks: Vec<(u8, u8)> = d.tracks.iter().map(|p| (p.channels, p.bits)).collect();
  let shape = *d.writer().shape();
  let total = match d.pattern {
    Pattern::Op1a => shape.samples_before(case.units) as u64,
    _ => case.units,
  };
  let ends: Vec<u64> = (0..tracks.len())
    .map(|i| total - case.short.get(i).copied().unwrap_or(0))
    .collect();
  let sound: Vec<Vec<u8>> = tracks
    .iter()
    .enumerate()
    .map(|(i, &(c, b))| pcm(ffmpeg, i, c, b, total))
    .collect();
  let (file, before, _) = write_session(
    d,
    case.units,
    &case.short,
    &Pictures::Real(&pictures),
    Some(&sound),
  );
  let path = dir().join(format!("{name}.mxf"));
  std::fs::write(&path, &file).unwrap();

  // The strict reader, with the extraction of every picture and sample,
  // and finish's rewrites.
  let e = common::expect(d, &tracks, case.units);
  let given = Real {
    frame,
    pictures: &pictures,
    pcm: &sound,
    tracks: &tracks,
    ends: ends.clone(),
  };
  mxfgoat_check::check(&file, &e, Some(&given)).unwrap_or_else(|f| panic!("{name}: {f}"));
  mxfgoat_check::rewrites(
    &before,
    &file,
    &mxfgoat_check::Session {
      units: case.units,
      samples: &ends,
      window: d.window,
    },
  )
  .unwrap_or_else(|f| panic!("{name}: {f}"));

  // What the file holds, as the readers must return it.
  let picture_bytes: Vec<u8> = (0..if d.pattern == Pattern::SoundAtom {
    0
  } else {
    case.units
  })
    .flat_map(|n| mxfgoat_check::Inputs::picture(&given, n))
    .collect();
  let sound_bytes: Vec<Vec<u8>> = (0..tracks.len())
    .map(|i| mxfgoat_check::Inputs::sound(&given, i, 0, total))
    .collect();

  // FFmpeg: nothing at level error over the whole file.
  let o = run(
    Command::new(ffmpeg)
      .args(["-v", "error", "-i"])
      .arg(&path)
      .args(["-map", "0", "-f", "null", "-"]),
  );
  assert!(
    o.stderr.is_empty(),
    "{name}: FFmpeg logs {}",
    String::from_utf8_lossy(&o.stderr)
  );
  // The pictures, copied: the input's, in order.
  if d.cid.is_some() {
    let o = run(
      Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-map", "0:v", "-c", "copy", "-f", "dnxhd", "pipe:1"]),
    );
    assert!(
      o.stdout == picture_bytes,
      "{name}: FFmpeg's pictures are not the input's"
    );
  }
  // Each sound stream, decoded: wire track j's samples, then silence.
  for (j, &(_, bits)) in tracks.iter().enumerate() {
    let fmt = if bits == 16 { "s16le" } else { "s24le" };
    let o = run(
      Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-map", &format!("0:a:{j}"), "-f", fmt, "pipe:1"]),
    );
    assert!(
      o.stdout == sound_bytes[j],
      "{name}: FFmpeg's sound stream {j} is not wire track {j}'s samples"
    );
  }

  if let Some(ffprobe) = &t.ffprobe {
    let o = run(Command::new(ffprobe).args([
      "-v", "error", "-count_packets", "-show_entries",
      "stream=codec_name,width,height,pix_fmt,field_order,r_frame_rate,sample_aspect_ratio,display_aspect_ratio,color_space,color_transfer,color_primaries,color_range,channels,bits_per_raw_sample,duration_ts,nb_read_packets:stream_tags=track_name:format_tags",
      "-of", "flat=s=_",
    ]).arg(&path));
    let f = flat(&o.stdout);
    let get = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
    assert_eq!(get("format_tags_company_name"), d.strings.0, "{name}");
    assert_eq!(get("format_tags_product_name"), d.strings.1, "{name}");
    assert_eq!(get("format_tags_product_version"), d.strings.2, "{name}");
    assert_eq!(
      get("format_tags_timecode"),
      label(d.start),
      "{name}: timecode"
    );
    let c = &d.created;
    let created = format!(
      "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}000Z",
      c.year,
      c.month,
      c.day,
      c.hour,
      c.minute,
      c.second,
      c.quarter_ms as u32 * 4
    );
    assert_eq!(get("format_tags_modification_date"), created, "{name}");
    let mut s = 0;
    if let Some(cid) = d.cid {
      let c = Cid::from_number(cid).unwrap();
      let (w, h) = c.raster();
      let p = |k: &str| get(&format!("streams_stream_0_{k}")).to_string();
      assert_eq!(p("codec_name"), "dnxhd", "{name}");
      assert_eq!(
        (p("width"), p("height")),
        (w.to_string(), h.to_string()),
        "{name}"
      );
      assert_eq!(
        p("pix_fmt"),
        if c.depth() == 10 {
          "yuv422p10le"
        } else {
          "yuv422p"
        },
        "{name}"
      );
      assert_eq!(
        p("field_order"),
        if c.interlaced() { "tt" } else { "progressive" },
        "{name}"
      );
      assert_eq!(
        p("r_frame_rate"),
        format!("{}/{}", d.rate.0, d.rate.1),
        "{name}"
      );
      assert_eq!(
        (p("sample_aspect_ratio"), p("display_aspect_ratio")),
        ("1:1".into(), "16:9".into()),
        "{name}"
      );
      assert_eq!(p("nb_read_packets"), case.units.to_string(), "{name}");
      assert_eq!(p("color_space"), "bt709", "{name}");
      assert_eq!(p("color_transfer"), "bt709", "{name}");
      let declared = |b: bool, v: &str| if b { v.to_string() } else { "unknown".into() };
      assert_eq!(
        p("color_primaries"),
        declared(d.colour.primaries, "bt709"),
        "{name}"
      );
      assert_eq!(p("color_range"), declared(d.colour.range, "tv"), "{name}");
      assert_eq!(p("tags_track_name"), "V1", "{name}");
      s = 1;
    }
    for (j, &(ch, bits)) in tracks.iter().enumerate() {
      let p = |k: &str| get(&format!("streams_stream_{}_{k}", s + j)).to_string();
      assert_eq!(p("codec_name"), format!("pcm_s{bits}le"), "{name}");
      assert_eq!(p("channels"), ch.to_string(), "{name}");
      assert_eq!(p("tags_track_name"), format!("A{}", j + 1), "{name}");
      match d.pattern {
        Pattern::Op1a => assert_eq!(p("nb_read_packets"), case.units.to_string(), "{name}"),
        _ => assert_eq!(p("duration_ts"), case.units.to_string(), "{name}"),
      }
    }
    // Picture packets at 0 … N − 1.
    if d.cid.is_some() {
      let o = run(
        Command::new(ffprobe)
          .args([
            "-v",
            "error",
            "-select_streams",
            "v",
            "-show_entries",
            "packet=pts",
            "-of",
            "csv=p=0",
          ])
          .arg(&path),
      );
      let pts: Vec<u64> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| l.trim().trim_end_matches(',').parse().unwrap())
        .collect();
      assert_eq!(
        pts,
        (0..case.units).collect::<Vec<_>>(),
        "{name}: picture pts"
      );
    }
  }

  if let Some(mxf2raw) = &t.mxf2raw {
    let o = run(
      Command::new(mxf2raw)
        .args(["--info", "--check-complete", "--track-chksum", "sha1"])
        .arg(&path),
    );
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let has = |s: &str| {
      assert!(
        text.contains(s),
        "{name}: mxf2raw does not say {s:?}:\n{text}"
      )
    };
    has("is_complete     : true");
    let (rate, count) = match d.pattern {
      Pattern::SoundAtom => ((48_000, 1), case.units),
      _ => (d.rate, case.units),
    };
    has(&format!("edit_rate       : {}/{}", rate.0, rate.1));
    has(&format!("(count='{count}')"));
    has(&format!("company_name    : {}", d.strings.0));
    has(&format!("product_name    : {}", d.strings.1));
    has(&format!("version_string  : {}", d.strings.2));
    has(&format!("material        : {}", label(d.start)));
    if d.pattern == Pattern::Op1a {
      has(&format!("file_source     : {}", label(d.start)));
    }
    if let Some(cid) = d.cid {
      let c = Cid::from_number(cid).unwrap();
      has(&format!("_{cid}\n"));
      has(&format!("component_depth : {}", c.depth()));
      has(if c.interlaced() {
        "Separate_Fields"
      } else {
        "Full_Frame"
      });
      has(&format!(
        "checksum        : {} (type='SHA1')",
        sha1_hex(&picture_bytes)
      ));
      has(if d.colour.siting {
        "Cositing (value='0')"
      } else {
        "Unknown (value='255')"
      });
    }
    for (j, &(ch, bits)) in tracks.iter().enumerate() {
      has(&format!(
        "checksum        : {} (type='SHA1')",
        sha1_hex(&sound_bytes[j])
      ));
      has(&format!("bits_per_sample      : {bits}"));
      has(&format!(
        "block_align          : {}",
        ch as u32 * bits as u32 / 8
      ));
      has(&format!("channel_count        : {ch}"));
    }
  }

  if let Some(mediainfo) = &t.mediainfo {
    let o = run(
      Command::new(mediainfo)
        .arg("--Inform=General;%Format%|%Format_Profile%|%Duration%")
        .arg(&path),
    );
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    let parts: Vec<&str> = s.split('|').collect();
    assert_eq!(parts[0], "MXF", "{name}: MediaInfo {s}");
    assert_eq!(
      parts[1],
      if d.pattern == Pattern::Op1a {
        "OP-1a"
      } else {
        "OP-Atom"
      },
      "{name}: MediaInfo {s}"
    );
    let ms: f64 = parts[2].parse().unwrap_or(0.0);
    let (secs, frame_ms) = match d.pattern {
      Pattern::SoundAtom => (
        case.units as f64 / 48_000.0,
        1000.0 * d.rate.1 as f64 / d.rate.0 as f64,
      ),
      _ => (
        case.units as f64 * d.rate.1 as f64 / d.rate.0 as f64,
        1000.0 * d.rate.1 as f64 / d.rate.0 as f64,
      ),
    };
    assert!(
      (ms - 1000.0 * secs).abs() <= frame_ms + 0.5,
      "{name}: MediaInfo's duration {ms} ms against {} ms",
      1000.0 * secs
    );
  }
  let _ = std::fs::remove_file(&path);
}

fn cases() -> Vec<Case> {
  let mut out = Vec::new();
  let case = |desc: Desc, units: u64, short: &[u64]| Case {
    desc,
    units,
    short: short.to_vec(),
    content: "gradients",
  };
  // Every CID in VC-3 OP-Atom, and one picture.
  for (cid, _) in BITRATE {
    let rate = if matches!(cid, 1241..=1243) {
      (30000, 1001)
    } else {
      (25, 1)
    };
    out.push(case(
      Desc::new(Pattern::Vc3Atom, rate, Some(cid), &[]),
      3,
      &[],
    ));
  }
  out.push(case(
    Desc::new(Pattern::Vc3Atom, (25, 1), Some(1237), &[]),
    1,
    &[],
  ));
  out.push(case(
    Desc::new(Pattern::Vc3Atom, (30000, 1001), Some(1242), &[]),
    1,
    &[],
  ));
  // OP1a: AF1a, AF1b, AF1c and AF1d-short's shapes, and every rate.
  out.push(case(
    Desc::new(Pattern::Op1a, (25, 1), Some(1237), &[(1, 24), (2, 16)]),
    10,
    &[],
  ));
  out.push(case(
    Desc::new(
      Pattern::Op1a,
      (30000, 1001),
      Some(1242),
      &[(1, 16), (2, 24)],
    ),
    10,
    &[],
  ));
  out.push(case(
    Desc::new(Pattern::Op1a, (60000, 1001), Some(1252), &[(1, 24); 16]),
    10,
    &[],
  ));
  out.push(case(
    Desc::new(Pattern::Op1a, (24000, 1001), Some(1253), &[(1, 24)]),
    48,
    &[1000],
  ));
  for rate in [(24, 1), (30, 1), (50, 1), (60, 1)] {
    out.push(case(
      Desc::new(Pattern::Op1a, rate, Some(1253), &[(2, 24), (8, 16)]),
      7,
      &[0, 333],
    ));
  }
  // Sound OP-Atom, both depths, a timecode duration rounded up.
  out.push(case(
    Desc::new(Pattern::SoundAtom, (25, 1), None, &[(1, 24)]),
    96_001,
    &[],
  ));
  out.push(case(
    Desc::new(Pattern::SoundAtom, (30000, 1001), None, &[(1, 16)]),
    48_049,
    &[],
  ));
  // Declared colour and drop-frame labels.
  let mut colour = Desc::new(Pattern::Vc3Atom, (25, 1), Some(1235), &[]);
  colour.colour = Colour {
    primaries: true,
    range: true,
    siting: true,
  };
  out.push(case(colour, 2, &[]));
  let mut df = Desc::new(Pattern::Op1a, (30000, 1001), Some(1253), &[(2, 24)]);
  df.start = Timecode {
    hours: 1,
    minutes: 2,
    seconds: 3,
    frames: 4,
    drop: true,
  };
  out.push(case(df, 6, &[]));
  let mut df60 = Desc::new(Pattern::Vc3Atom, (60000, 1001), Some(1253), &[]);
  df60.start = Timecode {
    hours: 23,
    minutes: 59,
    seconds: 59,
    frames: 59,
    drop: true,
  };
  out.push(case(df60, 4, &[]));
  out
}

#[test]
fn real_files_read_back() {
  let t = tools();
  for c in cases() {
    read_back(&t, &c);
  }
}

#[test]
fn rt4_legal_pictures_are_taken() {
  let t = tools();
  let Some(ffmpeg) = &t.ffmpeg else { return };
  let contents = [
    ("black", "color=black:size={s}:rate=25,format={f}"),
    ("grey", "color=0x6b6b6b:size={s}:rate=25,format={f}"),
    (
      "gradient",
      "gradients=size={s}:rate=25:c0=black:c1=white:x0=0:y0=0:x1=1279:y1=719:speed=0.01:seed=7,format={f}",
    ),
    ("noise", NOISE),
    (
      "half-noise",
      "nullsrc=size={s}:rate=25,format={f},noise=alls=100:allf=t:all_seed=7,drawbox=0:0:iw:ih/2:black:fill",
    ),
  ];
  for (cid, _) in BITRATE {
    let c = Cid::from_number(cid).unwrap();
    let f = c.frame_size() as usize;
    let mut all = Vec::new();
    for (name, graph) in contents {
      let two = encode(ffmpeg, cid, name, graph, 2, &[]);
      for p in two.chunks(f) {
        assert_eq!(vc3::check(c, p), Ok(()), "CID {cid} {name}");
      }
      all.extend_from_slice(&two);
    }
    // Every picture taken as a first packet and as a later one, in both
    // patterns, and returned byte for byte.
    let n = (all.len() / f) as u64;
    let rate = if c.interlaced() { (25, 1) } else { (50, 1) };
    for pattern in [Pattern::Vc3Atom, Pattern::Op1a] {
      let tracks: &[(u8, u8)] = if pattern == Pattern::Op1a {
        &[(1, 24)]
      } else {
        &[]
      };
      let d = Desc::new(pattern, rate, Some(cid), tracks);
      let (file, _, _) = write_session(&d, n, &[], &Pictures::Real(&all), None);
      let path = dir().join(format!("rt4-{cid}-{pattern:?}.mxf"));
      std::fs::write(&path, &file).unwrap();
      let o = run(
        Command::new(ffmpeg)
          .args(["-v", "error", "-i"])
          .arg(&path)
          .args(["-map", "0:v", "-c", "copy", "-f", "dnxhd", "pipe:1"]),
      );
      assert!(
        o.stdout == all,
        "CID {cid} {pattern:?}: the payloads are not the input's"
      );
      let _ = std::fs::remove_file(&path);
    }
  }
  // The twin of Codex 180's EqualStride: CID 1235's black picture, whose 67
  // scan strides are all equal, is legal and taken.
  let black = encode(ffmpeg, 1235, "black", contents[0].1, 2, &[]);
  let at = 0x170;
  let index: Vec<u32> = (0..68)
    .map(|i| u32::from_be_bytes(black[at + 4 * i..at + 4 * i + 4].try_into().unwrap()))
    .collect();
  let strides: Vec<u32> = index.windows(2).map(|w| w[1] - w[0]).collect();
  assert!(
    strides.iter().all(|&s| s == strides[0]),
    "the black picture's strides are equal"
  );
  assert_eq!(vc3::check(Cid::C1235, &black[..917_504]), Ok(()));
}

#[test]
fn rt4_bottom_field_first_is_named() {
  let t = tools();
  let Some(ffmpeg) = &t.ffmpeg else { return };
  let graph = "testsrc2=s={s}:r=25";
  let bff = encode(
    ffmpeg,
    1242,
    "testsrc2-bff",
    graph,
    3,
    &["-vf", "setfield=bff"],
  );
  let tff = encode(
    ffmpeg,
    1242,
    "testsrc2-tff",
    graph,
    3,
    &["-vf", "setfield=tff"],
  );
  let f = 606_208;
  for p in bff.chunks(f) {
    assert_eq!(
      vc3::check(Cid::C1242, p),
      Err(vc3::Vc3Refusal::BottomFieldFirst),
      "FFmpeg's bottom-field-first picture"
    );
    assert_eq!(p[5] & 3, 3);
    assert_eq!(p[f / 2 + 5] & 3, 2);
  }
  for p in tff.chunks(f) {
    assert_eq!(vc3::check(Cid::C1242, p), Ok(()));
  }
  // The top-first pictures, written, read back top field first.
  let d = Desc::new(Pattern::Vc3Atom, (25, 1), Some(1242), &[]);
  let (file, _, _) = write_session(&d, 3, &[], &Pictures::Real(&tff), None);
  let path = dir().join("rt4-tff.mxf");
  std::fs::write(&path, &file).unwrap();
  if let Some(ffprobe) = &t.ffprobe {
    let o = run(
      Command::new(ffprobe)
        .args([
          "-v",
          "error",
          "-select_streams",
          "v",
          "-show_entries",
          "stream=field_order:frame=top_field_first,interlaced_frame",
          "-of",
          "flat=s=_",
        ])
        .arg(&path),
    );
    let fl = flat(&o.stdout);
    assert_eq!(
      fl.get("streams_stream_0_field_order").map(String::as_str),
      Some("tt")
    );
    for k in 0..3 {
      assert_eq!(
        fl.get(&format!("frames_frame_{k}_top_field_first"))
          .map(String::as_str),
        Some("1")
      );
    }
  }
  let _ = std::fs::remove_file(&path);
  // Any other wrong pair keeps the field's own name.
  let mut both = tff[..f].to_vec();
  both[f / 2 + 5] = (both[f / 2 + 5] & !3) | 2;
  assert_eq!(
    vc3::check(Cid::C1242, &both),
    Err(vc3::Vc3Refusal::Header {
      unit: 1,
      field: vc3::Field::Ffc
    })
  );
}

#[test]
fn rt11_embedded_timecode_is_payload() {
  let t = tools();
  let Some(ffmpeg) = &t.ffmpeg else { return };
  let start = Timecode {
    hours: 10,
    minutes: 20,
    seconds: 30,
    frames: 5,
    drop: false,
  };
  for (cid, rate) in [(1237, (25, 1)), (1242, (30000, 1001))] {
    let c = Cid::from_number(cid).unwrap();
    let f = c.frame_size() as usize;
    let units = if c.interlaced() { 2 } else { 1 };
    let plain = encode(
      ffmpeg,
      cid,
      "tc-gradient",
      "gradients=size={s}:rate=25:c0=black:c1=white:x0=0:y0=0:x1=1279:y1=719:speed=0.05:seed=7,format={f}",
      3,
      &[],
    );
    let mut stamped = plain.clone();
    for p in stamped.chunks_mut(f) {
      for u in 0..units {
        let h = &mut p[u * f / units..];
        h[0x30] = 0x80;
        h[0x31..0x39].copy_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
      }
    }
    for p in stamped.chunks(f) {
      assert_eq!(vc3::check(c, p), Ok(()), "TCP and its timecode are payload");
    }
    for (pictures, has) in [(&plain, false), (&stamped, true)] {
      let raw = dir().join(format!("rt11-{cid}-{has}.dnxhd"));
      std::fs::write(&raw, pictures).unwrap();
      for pattern in [Pattern::Op1a, Pattern::Vc3Atom] {
        let tracks: &[(u8, u8)] = if pattern == Pattern::Op1a {
          &[(1, 24)]
        } else {
          &[]
        };
        let mut d = Desc::new(pattern, rate, Some(cid), tracks);
        d.start = start;
        let (file, _, _) = write_session(&d, 3, &[], &Pictures::Real(pictures), None);
        let path = dir().join(format!("rt11-{cid}-{has}-{pattern:?}.mxf"));
        std::fs::write(&path, &file).unwrap();
        let o = run(
          Command::new(ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&path)
            .args(["-map", "0:v", "-c", "copy", "-f", "dnxhd", "pipe:1"]),
        );
        assert!(&o.stdout == pictures, "the payloads are the input's");
        if let Some(ffprobe) = &t.ffprobe {
          let o = run(
            Command::new(ffprobe)
              .args([
                "-v",
                "error",
                "-show_entries",
                "format_tags=timecode",
                "-of",
                "flat=s=_",
              ])
              .arg(&path),
          );
          assert_eq!(
            flat(&o.stdout)
              .get("format_tags_timecode")
              .map(String::as_str),
            Some("10:20:30:05")
          );
        }
        if let Some(mediainfo) = &t.mediainfo {
          let inform = "--Inform=Video;%TimeCode_FirstFrame%|%TimeCode_DropFrame%";
          let mxf = run(Command::new(mediainfo).arg(inform).arg(&path)).stdout;
          let es = run(Command::new(mediainfo).arg(inform).arg(&raw)).stdout;
          let mxf = String::from_utf8_lossy(&mxf).trim().to_string();
          let es = String::from_utf8_lossy(&es).trim().to_string();
          assert_eq!(
            mxf, es,
            "CID {cid} {pattern:?}: MediaInfo's picture timecode, MXF against raw"
          );
          if has {
            assert_eq!(mxf, "00:00:00:01|No", "CID {cid}");
          } else {
            assert_eq!(mxf, "|", "CID {cid}");
          }
        }
        let _ = std::fs::remove_file(&path);
      }
      let _ = std::fs::remove_file(&raw);
    }
  }
}

/// The header fields §4.5's check does not read, per coding unit: (first
/// byte, width, mask), the bits of ST 2019-1 Table 8 that no row of the
/// check names — the reserved and constant bits, CRCF, TCP and its
/// timecode, UDL and its user data, MSIPS — beside the scan index entries
/// past Ns (design §4.5, "Fields the check does not read").
const UNREAD: [(usize, usize, u8); 17] = [
  (0x005, 1, 0xEC),
  (0x006, 1, 0xDF),
  (0x007, 1, 0xF8),
  (0x008, 16, 0xFF),
  (0x021, 1, 0x1F),
  (0x022, 1, 0xFB),
  (0x023, 5, 0xFF),
  (0x02C, 1, 0x18),
  (0x02D, 3, 0xFF),
  (0x030, 1, 0xFF),
  (0x031, 8, 0xFF),
  (0x039, 38, 0xFF),
  (0x05F, 1, 0xFF),
  (0x060, 260, 0xFF),
  (0x164, 6, 0xFF),
  (0x16A, 2, 0xFF),
  (0x16E, 2, 0xFF),
];

/// RT11's bmx step: one VC-3 OP-Atom file per CID with every field the
/// check does not read inverted at once, in every unit of every picture.
/// The check takes each picture, the payload comes back whole, and
/// `mxf2raw --info --track-chksum` reads the file as it reads the file of
/// the pictures as encoded, but for the picture track's checksum, which
/// must differ, and the time of the run, which it prints first.
#[test]
fn rt11_unread_fields_are_payload_to_bmx() {
  let t = tools();
  let (Some(ffmpeg), Some(mxf2raw)) = (&t.ffmpeg, &t.mxf2raw) else {
    return;
  };
  for cid in [1235, 1237, 1238, 1241, 1242, 1243, 1250, 1251, 1252, 1253] {
    let c = Cid::from_number(cid).unwrap();
    let f = c.frame_size() as usize;
    let units = if c.interlaced() { 2 } else { 1 };
    let ns = c.raster().1.div_ceil(16 * units as u32) as usize;
    let extra: &[&str] = if c.interlaced() {
      &["-vf", "setfield=tff", "-flags", "+ildct"]
    } else {
      &[]
    };
    let plain = encode(
      ffmpeg,
      cid,
      "sweep-gradient",
      "gradients=size={s}:rate=25:c0=black:c1=white:x0=0:y0=0:x1=1279:y1=719:speed=0.05:seed=7,format={f}",
      2,
      extra,
    );
    let mut inverted = plain.clone();
    let size = f / units;
    for p in inverted.chunks_mut(f) {
      for u in 0..units {
        let h = &mut p[u * size..(u + 1) * size];
        for &(at, n, mask) in &UNREAD {
          for b in &mut h[at..at + n] {
            *b ^= mask;
          }
        }
        for i in ns..68 {
          h[0x170 + 4 * i..0x174 + 4 * i].copy_from_slice(&[0xFF; 4]);
        }
      }
      assert_eq!(
        vc3::check(c, p),
        Ok(()),
        "CID {cid}: unread fields are payload"
      );
    }
    assert_ne!(plain, inverted);
    let rate = if c.interlaced() { (25, 1) } else { (50, 1) };
    let d = Desc::new(Pattern::Vc3Atom, rate, Some(cid), &[]);
    let path = dir().join(format!("rt11-sweep-{cid}.mxf"));
    let mut infos = Vec::new();
    for pictures in [&plain, &inverted] {
      let (file, _, _) = write_session(&d, 2, &[], &Pictures::Real(pictures), None);
      std::fs::write(&path, &file).unwrap();
      let o = run(
        Command::new(ffmpeg)
          .args(["-v", "error", "-i"])
          .arg(&path)
          .args(["-map", "0:v", "-c", "copy", "-f", "dnxhd", "pipe:1"]),
      );
      assert!(
        &o.stdout == pictures,
        "CID {cid}: the payloads are the input's"
      );
      let o = run(
        Command::new(mxf2raw)
          .args(["--info", "--track-chksum", "sha1"])
          .arg(&path),
      );
      infos.push(String::from_utf8_lossy(&o.stdout).to_string());
    }
    let _ = std::fs::remove_file(&path);
    let (a, b) = (infos[0].lines(), infos[1].lines());
    let (a, b): (Vec<&str>, Vec<&str>) = (a.collect(), b.collect());
    assert_eq!(a.len(), b.len(), "CID {cid}: mxf2raw prints as many lines");
    let mut checksums = 0;
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
      if i == 0 && x.trim_start().starts_with("(created=") {
        continue;
      }
      if x.trim_start().starts_with("checksum") {
        assert_ne!(x, y, "CID {cid}: the picture track's checksum");
        checksums += 1;
        continue;
      }
      assert_eq!(x, y, "CID {cid}: mxf2raw line {i}");
    }
    assert_eq!(checksums, 1, "CID {cid}: one track, one checksum");
  }
}
