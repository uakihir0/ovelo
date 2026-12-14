//! rawidprobe — decode method at arbitrary code_off/pc — args via env
fn main() {
    let raw = std::fs::read("/tmp/aegisx/classes.dex").expect("dex");
    let df = ovelo_dex::DexFile::open(raw.clone()).expect("parse");
    let base = 0x168148 + 0x10;
    for pc in [0x0usize, 0x1, 0x4, 0x6, 0x8, 0xb, 0xe] {
        let pc_byte = base + pc * 2;
        if pc_byte + 4 > raw.len() { break; }
        let insn0 = u16::from_le_bytes([raw[pc_byte], raw[pc_byte + 1]]);
        let insn1 = u16::from_le_bytes([raw[pc_byte + 2], raw[pc_byte + 3]]);
        println!("pc {pc:#x}: unit0={insn0:#06x} unit1={insn1:#06x} opcode={:#04x}", insn0 & 0xff);
        let opc = insn0 & 0xff;
        if (0x6e..=0x72).contains(&opc) || (0x74..=0x78).contains(&opc) {
            let midx = insn1 as u32;
            if let Ok(m) = df.method(midx) {
                let cls = df.type_descriptor(m.class_idx as u32).unwrap_or_else(|_| "?".into());
                let name = df.string(m.name_idx).unwrap_or_else(|_| "?".into());
                println!("  method[{midx}] = {cls} {name}");
            }
        }
    }
}
