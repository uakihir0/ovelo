#![allow(missing_docs)]
use ovelo_dex::DexFile;
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let d = DexFile::parse(bytes).unwrap();
        let n = d.field_ids_len();
        println!("{path} fields={n}");
        let mut hits = 0;
        for i in 0..n {
            let f = d.field(i as u32).unwrap();
            let owner = d.type_descriptor(f.class_idx as u32).unwrap_or_default();
            if owner.contains("tructPollfd") || owner.contains("ileDescriptor") {
                let name = d.string(f.name_idx).unwrap_or_default();
                println!("  field[{i}] {owner}->{name}");
                hits += 1;
            }
        }
        println!("  hits={hits}");
    }
}
