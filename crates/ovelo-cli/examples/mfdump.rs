#![allow(missing_docs)]
//! dump launcher resolution + intent filters of an apk
use ovelo_apk::zip::{parse_central_directory, read_entry, ZipLimits};
fn main() {
    let apk = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&apk).unwrap();
    let (_cd, ents) = parse_central_directory(&bytes, &ZipLimits::default()).unwrap();
    for e in &ents {
        if e.name != "AndroidManifest.xml" { continue }
        let buf = read_entry(&bytes, e).unwrap();
        let info = ovelo_apk::manifest::parse_manifest(&buf).unwrap();
        println!("package: {}", info.package);
        println!("launcher: {:?}", info.launcher_activity);
        for f in &info.activity_intent_filters {
            let has_main = f.actions.iter().any(|a| a.contains("MAIN"));
            let has_launch = f.categories.iter().any(|c| c.contains("LAUNCHER"));
            if has_main || has_launch {
                println!("filter owner={} enabled={} main={} launcher={} cats={:?}", f.activity, f.enabled, has_main, has_launch, f.categories);
            }
        }
    }
}
