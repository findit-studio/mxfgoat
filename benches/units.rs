//! The core's cost per content package and per file (design §9.3): the
//! pieces of one package alone, the package copied into a sink the way the
//! adapter writes it, and a whole file's plan, open and finish.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use mxfgoat::{Colour, Pattern, Pcm, Piece, Rate, Spec, Timecode, Timestamp, Writer, ZEROS, plan};

const CREATED: Timestamp = Timestamp {
  year: 2026,
  month: 12,
  day: 16,
  hour: 0,
  minute: 0,
  second: 0,
  quarter_ms: 0,
};

fn spec(sound: &[Pcm]) -> Spec<'_> {
  Spec {
    pattern: Pattern::Op1a,
    rate: Rate::new(30000, 1001),
    cid: Some(1253),
    sound,
    colour: Colour::default(),
    start: Timecode::default(),
    seed: [7; 16],
    created: CREATED,
    company: "findit-studio",
    product: "mxfgoat",
    version: "0.1.0",
    window: 8,
  }
}

fn tracks(t: usize) -> Vec<Pcm> {
  vec![Pcm::new(2, 24); t]
}

/// One package: admit, yield its pieces, copy each into the sink.
fn package(w: &mut Writer, sink: &mut Vec<u8>, picture: &[u8], sound: &[u8]) {
  sink.clear();
  let n = w.written();
  w.admit_picture().unwrap();
  let shape = *w.shape();
  let s = shape.samples_in(n);
  let supplied = [s; 16];
  let t = shape.sound().len();
  let ba: Vec<u32> = shape.sound().iter().map(|p| p.block_align()).collect();
  for piece in w.unit(&supplied[..t]).unwrap() {
    match piece {
      Piece::Own(b) => sink.extend_from_slice(b),
      Piece::Picture => sink.extend_from_slice(picture),
      Piece::Sound { track, samples } => {
        sink.extend_from_slice(&sound[..(samples * ba[track as usize]) as usize])
      }
      Piece::Silence { track, samples } => {
        let mut left = (samples * ba[track as usize]) as usize;
        while left > 0 {
          let k = left.min(ZEROS.len());
          sink.extend_from_slice(&ZEROS[..k]);
          left -= k;
        }
      }
    }
  }
}

fn bench(c: &mut Criterion) {
  let mut group = c.benchmark_group("pieces");
  for t in [1usize, 4, 16] {
    let sound = tracks(t);
    group.throughput(Throughput::Elements(1));
    group.bench_with_input(BenchmarkId::from_parameter(t), &t, |b, &t| {
      let mut w = Writer::open(plan(&spec(&sound)).unwrap()).unwrap();
      b.iter(|| {
        w.admit_picture().unwrap();
        let n = w.written();
        let s = w.shape().samples_in(n);
        let supplied = [s; 16];
        black_box(w.unit(black_box(&supplied[..t])).unwrap());
      });
    });
  }
  group.finish();

  let mut group = c.benchmark_group("package");
  for t in [1usize, 4, 16] {
    let sound = tracks(t);
    let mut w = Writer::open(plan(&spec(&sound)).unwrap()).unwrap();
    let unit = w.shape().unit_bytes();
    let picture = vec![0x5Au8; w.shape().picture_bytes().unwrap() as usize];
    let samples = vec![0xA5u8; w.shape().max_samples() as usize * 6];
    let mut sink = Vec::with_capacity(unit as usize);
    group.throughput(Throughput::Bytes(unit));
    group.bench_with_input(BenchmarkId::from_parameter(t), &t, |b, _| {
      b.iter(|| package(&mut w, &mut sink, &picture, &samples));
    });
  }
  group.finish();

  let mut group = c.benchmark_group("file");
  for t in [1usize, 16] {
    let sound = tracks(t);
    group.bench_with_input(BenchmarkId::from_parameter(t), &t, |b, _| {
      let picture = vec![0u8; 188_416];
      let samples = vec![0u8; 1602 * 6];
      let mut sink = Vec::with_capacity(1 << 20);
      b.iter(|| {
        let mut w = Writer::open(plan(black_box(&spec(&sound))).unwrap()).unwrap();
        black_box(w.head());
        package(&mut w, &mut sink, &picture, &samples);
        let done = w.finish().unwrap();
        black_box((done.tail, done.runs));
      });
    });
  }
  group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
