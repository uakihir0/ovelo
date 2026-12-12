//! protoprobe — dump full proto descriptors for the two onCreateView overloads
fn main() {
    let raw = std::fs::read("/tmp/aegisx/classes.dex").expect("dex");
    let df = ovelo_dex::DexFile::open(raw).expect("parse");
    for (label, midx) in [("BIG(10638)", 10638u32), ("SMALL(10639)", 10639u32)] {
        if let Ok(m) = df.method(midx) {
            if let Ok(p) = df.proto(m.proto_idx as u32) {
                let ret = df.type_descriptor(p.return_type_idx as u32).unwrap_or_else(|_| "?".into());
                let params = df.proto_params(p).unwrap_or_default()
                    .iter()
                    .map(|t| df.type_descriptor(*t as u32).unwrap_or_else(|_| "?".into()))
                    .collect::<Vec<_>>();
                println!("{label} proto#{}: ret={ret} params={}", m.proto_idx, params.join(","));
            }
        }
    }
}
