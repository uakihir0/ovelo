#![allow(missing_docs)]
use ovelo_dexrt::res::ApkResources;
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let blob = std::fs::read(&apk).unwrap();
    let res = ApkResources::open(blob).unwrap();
    for id in 0x7f100000u32..0x7f140000 {
        if let Some(name) = res.resource_name(id) {
            let nl = name.to_lowercase();
            if ["home", "library", "subscriptions", "downloads"].iter().any(|k| nl.ends_with(k)) {
                let v = res.string_of(id);
                println!("{id:#x} {name} = {:?}", v);
            }
        }
    }
}
