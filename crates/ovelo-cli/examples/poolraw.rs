#![allow(missing_docs)]
//! Dump raw pool bytes for a given string index.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn u16at(b: &[u8], p: usize) -> u16 { u16::from_le_bytes([b[p], b[p+1]]) }
fn u32at(b: &[u8], p: usize) -> u32 { u32::from_le_bytes([b[p], b[p+1], b[p+2], b[p+3]]) }
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let idx: usize = std::env::args().nth(2).unwrap().trim_start_matches("0x").parse().or_else(|_| usize::from_str_radix(std::env::args().nth(2).unwrap().trim_start_matches("0x"), 16)).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    let e = ents.iter().find(|e| e.name == "resources.arsc").unwrap();
    let buf = read_entry(&bytes, e).unwrap();
    // global string pool: first chunk after 12-byte table header
    let hs = u16at(&buf, 2) as usize;
    let pos = hs;
    assert_eq!(u16at(&buf, pos), 0x0001, "string pool type");
    let header_size = u16at(&buf, pos + 2) as usize;
    let string_count = u32at(&buf, pos + 8) as usize;
    let flags = u32at(&buf, pos + 16);
    let strings_start = u32at(&buf, pos + 20) as usize;
    println!("count={string_count} flags={flags:#x} utf8={}", flags & 0x100 != 0);
    let off = u32at(&buf, pos + header_size + idx * 4) as usize;
    let start = pos + strings_start + off;
    println!("idx={idx} off={off:#x} start={start:#x}");
    let raw: Vec<String> = buf[start..start+40].iter().map(|b| format!("{b:02x}")).collect();
    println!("raw: {}", raw.join(" "));
    // interpret: first utf16 len bytes
    println!("as ascii: {:?}", buf[start..start+40].iter().map(|&b| if (32..127).contains(&b) { b as char } else { '.' }).collect::<String>());
}
