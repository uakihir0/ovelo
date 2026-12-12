//! rawidprobe — decode the raw method index at scrollBy$1+0x31 in aegis classes.dex
fn main() {
    let raw = std::fs::read("/tmp/aegisx/classes.dex").expect("dex");
    let df = ovelo_dex::DexFile::open(raw.clone()).expect("parse");
    let base = 0x1887a0 + 0x10;
    for pc in [0x2eusize, 0x31, 0x22] {
        let pc_byte = base + pc * 2;
        let insn0 = u16::from_le_bytes([raw[pc_byte], raw[pc_byte + 1]]);
        let insn1 = u16::from_le_bytes([raw[pc_byte + 2], raw[pc_byte + 3]]);
        println!("pc {pc:#x}: unit0={insn0:#06x} unit1={insn1:#06x} opcode={:#04x}", insn0 & 0xff);
        if (insn0 & 0xff) == 0x6e || (insn0 & 0xff) == 0x6f || (insn0 & 0xff) == 0x71 {
            let midx = insn1 as u32;
            match df.method(midx) {
                Ok(m) => {
                    let cls = df.type_descriptor(m.class_idx as u32).unwrap_or_else(|_| "?".into());
                    let name = df.string(m.name_idx).unwrap_or_else(|_| "?".into());
                    println!("  method[{midx}] = {cls} {name}");
                }
                Err(e) => println!("  method[{midx}] ERROR {e}"),
            }
        }
    }
}
