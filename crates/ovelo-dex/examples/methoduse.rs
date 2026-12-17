#![allow(missing_docs)]
//! Corpus method-use coverage scan: walks every dex in the APK corpus,
//! extracts invoke instructions targeting java/javax classes, and reports
//! the most-used (class, method) pairs — the input for lane-coverage diffing.
//! Usage: methoduse <corpus-dir> [topn]

use ovelo_dex::{decode_all, DexFile};
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = &args[1];
    let topn: usize = args.get(2).and_then(|x| x.parse().ok()).unwrap_or(120);
    let mut uses: HashMap<(String, String), u64> = HashMap::new();
    let mut files = 0u32;
    let mut apks: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "apk"))
        .collect();
    apks.sort();
    for apk in apks {
        let data = match std::fs::read(&apk) {
            Ok(d) => d,
            Err(_) => continue,
        };
        // central-directory walk for classes*.dex entries
        let entries = zip_entries(&data);
        let mut done = false;
        for (name, payload) in entries {
            if !(name.starts_with("classes") && name.ends_with(".dex")) || done {
                continue;
            }
            if payload.len() < 8 || &payload[..3] != b"dex" {
                continue;
            }
            done = true;
            files += 1;
            let Ok(d) = DexFile::parse(payload) else { continue };
            for def in d.class_defs() {
                let cd = match d.class_data(def) {
                    Ok(c) => c,
                    _ => continue,
                };
                for enc in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    if enc.code_off == 0 {
                        continue;
                    }
                    let code = match d.code_item(enc.code_off) {
                        Ok(Some(c)) => c,
                        _ => continue,
                    };
                    let insns = decode_all(&code.insns).unwrap_or_default();
                    for ins in &insns {
                        let Some(idx) = ins.idx else { continue };
                        // only invoke-family opcodes carry method refs
                        if !matches!(ins.opcode, 0x6e..=0x72 | 0x74..=0x78) {
                            continue;
                        }
                        let Ok(m) = d.method(idx) else { continue };
                        let owner = d.type_descriptor(m.class_idx as u32).unwrap_or_default();
                        if !(owner.starts_with("Ljava/") || owner.starts_with("Ljavax/")) {
                            continue;
                        }
                        let name = d.string(m.name_idx).unwrap_or_default();
                        *uses.entry((owner.to_string(), name.to_string())).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let mut ranked: Vec<_> = uses.iter().collect();
    ranked.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    println!("{files} corpus dex files scanned; top {topn} java/javax method references:");
    for ((cls, name), n) in ranked.iter().take(topn) {
        println!("{n:>8} {cls}.{name}");
    }
}

/// Central-directory zip walk with deflate decompression.
fn zip_entries(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if data.len() < 22 {
        return out;
    }
    let mut scan = data.len() - 22;
    let eocd = loop {
        if data[scan..scan + 4] == [0x50, 0x4b, 0x05, 0x06] {
            break scan;
        }
        if scan == 0 || data.len() - scan > 66000 {
            return out;
        }
        scan -= 1;
    };
    let count = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
    let mut cpos = u32::from_le_bytes(data[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    for _ in 0..count {
        if cpos + 46 > data.len() || data[cpos..cpos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let method = u16::from_le_bytes([data[cpos + 10], data[cpos + 11]]);
        let csize = u32::from_le_bytes(data[cpos + 20..cpos + 24].try_into().unwrap()) as usize;
        let usize_ = u32::from_le_bytes(data[cpos + 24..cpos + 28].try_into().unwrap()) as usize;
        let nlen = u16::from_le_bytes([data[cpos + 28], data[cpos + 29]]) as usize;
        let elen = u16::from_le_bytes([data[cpos + 30], data[cpos + 31]]) as usize;
        let clen = u16::from_le_bytes([data[cpos + 32], data[cpos + 33]]) as usize;
        let lho = u32::from_le_bytes(data[cpos + 42..cpos + 46].try_into().unwrap()) as usize;
        let nm = String::from_utf8_lossy(&data[cpos + 46..cpos + 46 + nlen]).to_string();
        cpos += 46 + nlen + elen + clen;
        if lho + 30 > data.len() {
            continue;
        }
        let lnlen = u16::from_le_bytes([data[lho + 26], data[lho + 27]]) as usize;
        let lelen = u16::from_le_bytes([data[lho + 28], data[lho + 29]]) as usize;
        let start = lho + 30 + lnlen + lelen;
        let end = (start + csize).min(data.len());
        let raw = &data[start..end];
        let payload = if method == 8 {
            match inflate(raw, usize_) {
                Some(v) => v,
                None => continue,
            }
        } else {
            raw.to_vec()
        };
        out.push((nm, payload));
    }
    out
}

fn inflate(raw: &[u8], expect: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::with_capacity(expect);
    flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out).ok()?;
    Some(out)
}
