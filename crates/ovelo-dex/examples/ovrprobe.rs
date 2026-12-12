//! ovrprobe — list all onCreateView overloads of FragmentLayoutInflaterFactory with sizes
fn main() {
    let raw = std::fs::read("/tmp/aegisx/classes.dex").expect("dex");
    let df = ovelo_dex::DexFile::open(raw).expect("parse");
    for def in df.class_defs() {
        let desc = df.type_descriptor(def.class_idx as u32).unwrap_or_default();
        if !desc.contains("FragmentLayoutInflaterFactory") {
            continue;
        }
        if let Ok(cd) = df.class_data(def) {
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                if let Ok(mid) = df.method(m.method_idx as u32) {
                    let name = df.string(mid.name_idx).unwrap_or_default();
                    if name == "onCreateView" {
                        let proto = format!("proto#{}", mid.proto_idx);
                        println!("{} idx={} code_off={:#x} proto={}", name, m.method_idx, m.code_off, proto);
                    }
                }
            }
        }
    }
}
