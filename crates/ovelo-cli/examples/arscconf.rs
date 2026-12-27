#![allow(missing_docs)]
//! Dump type-chunk config structure for the string table.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn u16at(b: &[u8], p: usize) -> u16 { u16::from_le_bytes([b[p], b[p+1]]) }
fn u32at(b: &[u8], p: usize) -> u32 { u32::from_le_bytes([b[p], b[p+1], b[p+2], b[p+3]]) }
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    let e = ents.iter().find(|e| e.name == "resources.arsc").unwrap();
    let buf = read_entry(&bytes, e).unwrap();
    // table header
    let mut pos = 12; // table header is 12 bytes
    let pkg_count = u32at(&buf, 8);
    println!("pkg_count={pkg_count}");
    for _ in 0..pkg_count {
        // package chunk
        let psize = u32at(&buf, pos + 4) as usize;
        let pkg_id = u32at(&buf, pos + 8);
        let pend = pos + psize;
        println!("pkg id={pkg_id:#x} size={psize}");
        let mut c = pos + u16at(&buf, pos + 2) as usize;
        while c + 8 <= pend {
            let ctype = u16at(&buf, c);
            let csize = u32at(&buf, c + 4) as usize;
            if csize == 0 { break; }
            if ctype == 0x201 { // TYPE_SPEC
                let type_id = buf[c + 8];
                let entry_count = u32at(&buf, c + 12);
                println!("  typespec type={type_id:#x} entries={entry_count}");
            } else if ctype == 0x202 { // TYPE
                let type_id = buf[c + 8];
                let entry_count = u32at(&buf, c + 12);
                let config_size = u32at(&buf, c + 16);
                // config locale at c+header.. use raw: byte at c+20+? just print config size + locale bytes
                let hs = u16at(&buf, c + 2) as usize;
                let conf = &buf[c + hs - config_size as usize + 0.. c + hs];
                let locale0 = conf.get(4).copied().unwrap_or(0);
                let locale1 = conf.get(5).copied().unwrap_or(0);
                println!("    type type={type_id:#x} entries={entry_count} confsize={config_size} loc={}{}", locale0 as char, locale1 as char);
            } else {
                println!("  chunk type={ctype:#x} size={csize}");
            }
            c += csize;
        }
        pos = pend;
    }
}
