//! permscan — dump the `<uses-permission>` names and activity list from
//! a binary AndroidManifest.xml. Permission-flow investigations need the
//! declared set to reason about install-time grants (cont.1672).
//!
//! usage: cargo run -p ovelo-apk --example permscan -- <AndroidManifest.xml>

fn main() {
    let path = std::env::args().nth(1).expect("path to binary AndroidManifest.xml");
    let data = std::fs::read(&path).expect("read");
    let m = ovelo_apk::manifest::parse_manifest(&data).expect("parse");
    println!("permissions: {:?}", m.permissions);
    println!("activities: {:?}", m.activities);
}
