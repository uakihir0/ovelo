#![allow(missing_docs)]
//! Walk arsc chunks properly; for the string type, dump raw locale+config bytes of each TYPE chunk.
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn u16at(b: &[u8], p: usize) -> u16 { u16::from_le_bytes([b[p], b[p+1]]) }
fn u32at(b: &[u8], p: usize) -> u32 { u32::from_le_bytes([b[p], b[p+1], b[p+2], b[p+3]]) }
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    let e = ents.iter().find(|e| e.name == "resources.arsc").unwrap();
    let buf = read_entry(&bytes, e).unwrap();
    let mut pos = u16at(&buf, 2) as usize; // table header size
    let size = u32at(&buf, 4) as usize;
    while pos + 8 <= size {
        let ty = u16at(&buf, pos);
        let ch = u16at(&buf, pos + 2) as usize;
        let cs = u32at(&buf, pos + 4) as usize;
        if ty == 0x0200 { // package
            let pend = pos + cs;
            let mut c = pos + ch;
            while c + 8 <= pend {
                let ct = u16at(&buf, c);
                let cch = u16at(&buf, c + 2) as usize;
                let ccs = u32at(&buf, c + 4) as usize;
                if ccs == 0 { break; }
                if ct == 0x0201 {
                    let type_id = buf[c + 8];
                    println!("typespec id={type_id:#x}");
                }
                if ct == 0x0202 {
                    let type_id = buf[c + 8];
                    let entry_count = u32at(&buf, c + 12);
                    // config begins after the type header; header size cch, config size field is first u32 of config
                    let _conf_off = c + cch;
                    // actually config lives INSIDE header: ResTable_type header includes ResTable_config
                    // type header: type u16, headerSize u16, size u32, id u8, res0 u8, res1 u16, entryCount u32, entriesStart u32, then ResTable_config
                    let cfg = c + 20; // config starts at offset 20 within chunk (after entriesStart)
                    let cfg_size = u32at(&buf, cfg);
                    let lang = [buf[cfg + 4 + 4], buf[cfg + 4 + 5]];
                    let region = [buf[cfg + 4 + 6], buf[cfg + 4 + 7]];
                    if type_id == 0x13 {
                        println!("type string entries={entry_count} cfgsize={cfg_size} lang={:02x} {:02x} region={:02x} {:02x} rawcfg={:02x?}", lang[0], lang[1], region[0], region[1], &buf[cfg..cfg + (cfg_size as usize + 4).min(64)]);
                    }
                }
                c += ccs;
            }
        }
        pos += cs;
    }
}
