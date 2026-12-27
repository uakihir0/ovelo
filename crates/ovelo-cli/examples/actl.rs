//! Activity-launcher probe: inspect and fire launcher activities of an apk.

fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let data = std::fs::read(path).expect("read");
    let info = ovelo_apk::inspect_apk(&data).expect("inspect");
    println!("activities with labels: {}", info.manifest.activity_labels.len());
    for (k, v) in &info.manifest.activity_labels {
        println!("  {} -> {:?}", k, v);
    }
}
