//! cargo run --offline --locked --release -p modian-core --example bench -- 500
//! Measures core key handling only. No file, UI, or platform services are used.
use modian_core::{Engine, Key, Learning, MAX_ENTRIES, Options, Services};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

fn code(mut i: usize) -> String {
    (0..4)
        .map(|_| {
            let c = b'a' + (i % 25) as u8;
            i /= 25;
            c as char
        })
        .collect()
}

fn personal(mut options: Options) -> Engine {
    options.user = (0..MAX_ENTRIES)
        .map(|i| (code(i), format!("custom-{i:04}")))
        .collect();
    let mut engine = Engine::new(options, Services::default());
    engine.set_learned(
        (0..2048)
            .map(|i| Learning::new('A', &code(i), &format!("learned-{i:04}")))
            .collect(),
    );
    engine
}

fn measure(name: &str, mut engine: Engine, input: &str, rounds: usize, snapshot: bool) {
    let keys: Vec<_> = input.chars().map(Key::from).collect();
    // Hash one untimed trace, including every page of candidates and reverse hints.
    let mut trace = DefaultHasher::new();
    for &key in &keys {
        engine.feed(key).hash(&mut trace);
        engine.code().hash(&mut trace);
        engine.selected().hash(&mut trace);
        (engine.stage() as u8).hash(&mut trace);
        for item in engine.list() {
            (&item.text, &item.hint, item.source as u8).hash(&mut trace);
        }
    }
    let mut samples = Vec::with_capacity(keys.len() * rounds);
    for round in 0..rounds + 16 {
        engine.reset();
        for &key in &keys {
            let start = Instant::now();
            if snapshot {
                let mut next = engine.clone();
                black_box(next.feed(black_box(key)));
                engine = next.clone();
                black_box(&next);
            } else {
                black_box(engine.feed(black_box(key)));
            }
            black_box(engine.list());
            let elapsed = start.elapsed();
            if round >= 16 {
                samples.push(elapsed.as_nanos() as u64);
            }
        }
    }
    report(name, samples, trace);
}

fn report(name: &str, mut samples: Vec<u64>, trace: DefaultHasher) {
    samples.sort_unstable();
    let us = |ns: u64| ns as f64 / 1_000.0;
    let pct = |p: usize| us(samples[(samples.len() * p).div_ceil(100) - 1]);
    println!(
        "{name:<23} {:>8} {:>9.3} {:>9.3} {:>9.3} {:>9.3}  {:016x}",
        samples.len(),
        us(samples.iter().sum()) / samples.len() as f64,
        pct(50),
        pct(95),
        pct(99),
        trace.finish()
    );
}

// No previous result can be reused. Each of the 1,250 distinct codes starts
// with a new session. Time only the four letter keys. Tables remain mapped.
fn fresh(name: &str, options: Options) {
    let mut samples = Vec::with_capacity(5000);
    let mut trace = DefaultHasher::new();
    for i in 0..1250 {
        let mut engine = Engine::new(options.clone(), Services::default());
        for key in code((i * 191_387) % 25usize.pow(4)).chars().map(Key::from) {
            let start = Instant::now();
            let result = black_box(engine.feed(black_box(key)));
            black_box(engine.list());
            samples.push(start.elapsed().as_nanos() as u64);
            result.hash(&mut trace);
            engine.code().hash(&mut trace);
            engine.selected().hash(&mut trace);
            (engine.stage() as u8).hash(&mut trace);
            for item in engine.list() {
                (&item.text, &item.hint, item.source as u8).hash(&mut trace);
            }
        }
    }
    report(name, samples, trace);
}

fn main() {
    let rounds = std::env::args()
        .nth(1)
        .map_or(500, |s| s.parse::<usize>().expect("rounds"));
    assert!(rounds > 0);
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/wubi86.bin")).len()
        + include_bytes!(concat!(env!("OUT_DIR"), "/wubi98.bin")).len()
        + include_bytes!(concat!(env!("OUT_DIR"), "/pinyin.bin")).len();
    println!(
        "Embedded tables: {bytes} bytes; {rounds} rounds + 16 warmup (fresh: 1250 new sessions); microseconds/key"
    );
    println!(
        "{:<23} {:>8} {:>9} {:>9} {:>9} {:>9}  trace",
        "scenario", "keys", "mean", "p50", "p95", "p99"
    );
    for (table, scheme, sentence) in [
        (0, "86", "wqvb,anlw.cqqb wget ggtt ltif."),
        (1, "98", "wqvb,anlw.cqqb wget ggte ltif."),
    ] {
        let make = |mode| Options {
            table,
            mode,
            ..Options::default()
        };
        let run = |name: &str, mode, input, snapshot| {
            measure(
                &format!("{scheme}/{name}"),
                Engine::new(make(mode), Services::default()),
                input,
                rounds,
                snapshot,
            );
        };
        fresh(&format!("{scheme}/fresh-wubi"), make(1));
        fresh(&format!("{scheme}/fresh-mixed"), make(0));
        run("wubi", 1, sentence, false);
        run("mixed", 0, "wqvb,zhongguo.k l nihao shurufa ", false);
        run(
            "pinyin",
            2,
            "nihao,shijie.huanying shiyong wubi shurufa.",
            false,
        );
        run("prefix", 1, "w\x1bk\x1ba\x1by\x1bt\x1bg\x1b", false);
        run(
            "dense-pinyin",
            2,
            "yi yu ji zhi xi yan li qi fu xian ",
            false,
        );
        run("wildcard", 1, "wzvb\x1bkhzg\x1bkzzg\x1b", false);
        run(
            "snapshot-mixed",
            0,
            "wqvb,zhongguo.k l nihao shurufa ",
            true,
        );
        measure(
            &format!("{scheme}/10k+2048"),
            personal(make(1)),
            "wqvb,anlw.aaaa baaa khlg ",
            rounds,
            false,
        );
    }
}
