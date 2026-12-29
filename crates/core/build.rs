// Compile the vendored, plain-text Rime tables offline. This build script
// consumes only tab-separated data and never interprets YAML tags or scripts.
use sha2::{Digest, Sha256};
use std::{cmp::Reverse, collections::HashMap, fs, path::PathBuf};
#[derive(Debug)]
struct Row<'a> {
    key: String,
    word: &'a str,
    weight: u32,
}
fn push(v: &mut Vec<u8>, n: usize) {
    v.extend_from_slice(&u32::try_from(n).expect("index too large").to_le_bytes());
}
fn compile(name: &str, stem: &str, sha: &str, min: usize) {
    let file = format!("../../data/{name}");
    println!("cargo:rerun-if-changed={file}");
    let data = fs::read_to_string(&file)
        .expect("table")
        .replace("\r\n", "\n");
    assert_eq!(
        format!("{:x}", Sha256::digest(data.as_bytes())),
        sha,
        "verify source and license for {name}"
    );
    let shape = stem != "pinyin";
    let mut seen: HashMap<(String, &str), usize> = HashMap::new();
    let mut rows: Vec<Row<'_>> = Vec::new();
    let body = data
        .split_once("\n...\n")
        .map_or(data.trim_start_matches('\u{feff}'), |(_, d)| d);
    for line in body.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let mut word = fields.next().unwrap();
        let key = fields.next().expect("invalid table row").replace(' ', "");
        let weight = fields
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u32>().expect("weight"))
            .unwrap_or(0);
        if word.is_empty() && line.ends_with("\t全角空格") {
            word = "　"
        }
        if key.is_empty()
            || key.len() > if shape { 4 } else { 48 }
            || !key
                .bytes()
                .all(|b| b.is_ascii_lowercase() && (!shape || b != b'z'))
            || word.is_empty()
            || word.contains('\0')
        {
            continue;
        }
        match seen.entry((key.clone(), word)) {
            std::collections::hash_map::Entry::Occupied(o) => {
                let r = &mut rows[*o.get()];
                r.weight = r.weight.max(weight);
            }
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(rows.len());
                rows.push(Row { key, word, weight });
            }
        }
    }
    drop(seen);
    assert!(rows.len() >= min);
    rows.sort_by(|a, b| a.key.cmp(&b.key).then(b.weight.cmp(&a.weight)));
    let mut reverse: Vec<_> = if shape {
        (0..rows.len()).collect()
    } else {
        Vec::new()
    };
    reverse.sort_by_key(|&i| {
        let r = &rows[i];
        (r.word, Reverse(r.key.len()), Reverse(r.weight))
    });
    let mut pool = Vec::new();
    let mut offsets = HashMap::new();
    let mut intern = |s: &str| {
        *offsets.entry(s.to_owned()).or_insert_with(|| {
            let off = pool.len();
            pool.extend_from_slice(s.as_bytes());
            off
        })
    };
    // UTF-8 for both codes and text. Sorted arrays allow direct binary search
    // on read-only embedded pages. No startup parsing or per-process copy.
    let mut out = b"MDUTF802".to_vec();
    push(&mut out, rows.len());
    push(&mut out, reverse.len());
    for r in &rows {
        for s in [r.key.as_str(), r.word] {
            push(&mut out, intern(s))
        }
        for s in [r.key.as_str(), r.word] {
            out.extend_from_slice(&u16::try_from(s.len()).unwrap().to_le_bytes())
        }
        push(&mut out, r.weight as usize);
    }
    for n in reverse {
        push(&mut out, n);
    }
    out.extend_from_slice(&pool);
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join(format!("{stem}.bin"));
    fs::write(dest, out).unwrap();
}
fn main() {
    compile(
        "wubi86_jidian.dict.yaml",
        "wubi86",
        "89df3685e4a0c3d319a1c56a3a64e3df4ee3bfa3ba3892a6dadc77b21c989c5b",
        89000,
    );
    compile(
        "wubi98.tsv",
        "wubi98",
        "f59f8e4377e5a8bc9f31022b191242602b4d282288e3ae8cdf9d4c1f1798a4a4",
        105000,
    );
    compile(
        "pinyin_simp.dict.yaml",
        "pinyin",
        "4887cd556cce2e9dfdcfb3d8b53d91d332afaacaeeaf036331a07b657a20a38f",
        99000,
    );
}
