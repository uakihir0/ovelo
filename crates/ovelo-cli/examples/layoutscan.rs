#![allow(missing_docs)]
//! Frequency census of fully-qualified layout element class names across
//! a directory of APKs — the type-edge/inflation audit source.
use ovelo_apk::{
    manifest::parse_axml,
    zip::{parse_central_directory, read_entry, ZipLimits},
};
use std::collections::HashMap;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let limit: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(80);
    let mut counts: HashMap<String, u32> = HashMap::new();
    let mut scanned = 0usize;
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        if scanned >= limit { break }
        let bytes = match std::fs::read(e.path()) { Ok(b) => b, _ => continue };
        scanned += 1;
        let Ok((_cd, ents)) = parse_central_directory(&bytes, &ZipLimits::default()) else { continue };
        for ent in &ents {
            if !ent.name.starts_with("res/layout") || !ent.name.ends_with(".xml") { continue }
            let Ok(xml) = read_entry(&bytes, ent) else { continue };
            let Ok(els) = parse_axml(&xml) else { continue };
            for el in &els {
                if el.name.contains('.') {
                    *counts.entry(el.name.clone()).or_insert(0) += 1;
                }
            }
        }
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (name, n) in v.iter().take(60) {
        println!("{n:5} {name}");
    }
}
