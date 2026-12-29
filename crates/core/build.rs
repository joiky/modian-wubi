// Compile the vendored, plain-text Rime tables offline. This build script
// consumes only tab-separated data and never interprets YAML tags or scripts.
#[path = "src/prefix.rs"]
mod prefix;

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
fn packed(value: usize, length: usize) -> usize {
    assert!(value < 1 << 24 && length <= u8::MAX as usize);
    value | length << 24
}

// Cache the same 48 rows that the runtime would keep, before removing
// duplicates against user entries and exact hits. This also bounds the
// amount of work done when the user types a common first or second key.
fn shortlists(rows: &[Row<'_>], shape: bool) -> Vec<u8> {
    let mut lists = Vec::new();
    for depth in 1..=8 {
        let mut first = 0;
        for group in rows.chunk_by(|a, b| a.key.get(..depth) == b.key.get(..depth)) {
            let end = first + group.len();
            if group.len() >= 48
                && let Some(key) = group[0].key.get(..depth)
            {
                let start = first + group.partition_point(|row| row.key.len() == depth);
                if end - start >= 48 {
                    let mut indices: Vec<_> = (start..end).collect();
                    indices.sort_unstable_by_key(|&i| {
                        let row = &rows[i];
                        (
                            if shape { row.key.len() } else { 0 },
                            Reverse(row.weight),
                            i,
                        )
                    });
                    let mut prefix = [0; 8];
                    prefix[..depth].copy_from_slice(key.as_bytes());
                    indices.truncate(48);
                    lists.push((prefix, indices));
                }
            }
            first = end;
        }
    }
    lists.sort_unstable_by_key(|&(prefix, _)| prefix);
    let mut data = Vec::new();
    for (prefix, indices) in lists {
        data.extend_from_slice(&prefix);
        for i in indices {
            push(&mut data, i);
        }
    }
    data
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
    let mut offsets = HashMap::<&str, usize>::new();
    let mut intern = |s| {
        *offsets.entry(s).or_insert_with(|| {
            let off = pool.len();
            pool.extend_from_slice(s.as_bytes());
            off
        })
    };
    // MDUTF804: 24-byte header, 12-byte rows, reverse row IDs, optional
    // first-character offsets, forward ranges, shortlists and the UTF-8 pool.
    // All sections are immutable and require no startup parsing or copying.
    let lists = shortlists(&rows, shape);
    let mut out = b"MDUTF804".to_vec();
    push(&mut out, rows.len());
    push(&mut out, reverse.len());
    push(&mut out, lists.len());
    push(&mut out, 0); // Patched with the pool offset below.
    for r in &rows {
        if shape {
            let mut code = [0; 4];
            code[..r.key.len()].copy_from_slice(r.key.as_bytes());
            out.extend_from_slice(&code);
        } else {
            push(&mut out, intern(r.key.as_str()));
        }
        push(&mut out, packed(intern(r.word), r.word.len()));
        push(&mut out, packed(r.weight as usize, r.key.len()));
    }
    for &n in &reverse {
        push(&mut out, n);
    }
    if shape {
        // The reverse index remains sorted by word. Two adjacent offsets
        // bound the range for a character and all words beginning with it.
        let mut start = 0;
        for ch in '\u{3400}'..='\u{a000}' {
            let mut buf = [0; 4];
            let key: &str = ch.encode_utf8(&mut buf);
            while start < reverse.len() && rows[reverse[start]].word < key {
                start += 1;
            }
            push(&mut out, start);
        }
    }
    let mut counts = [0; prefix::COUNT];
    for row in &rows {
        counts[prefix::slot(row.key.as_bytes()).expect("lowercase code")] += 1;
    }
    let start = out.len();
    let mut total = 0;
    for count in counts {
        push(&mut out, total);
        total += count;
    }
    push(&mut out, total);
    assert_eq!(out.len() - start, prefix::BYTES);
    out.extend_from_slice(&lists);
    let pool_start = u32::try_from(out.len()).expect("table too large");
    out[20..24].copy_from_slice(&pool_start.to_le_bytes());
    out.extend_from_slice(&pool);
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join(format!("{stem}.bin"));
    fs::write(dest, out).unwrap();
}
fn main() {
    println!("cargo:rerun-if-changed=src/prefix.rs");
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
