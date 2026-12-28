//! Manifest probe: print the parsed package, launcher activity and activity
//! list of an apk — debugging aid for empty-launcher boot failures.
fn main() {
    let path = std::env::args().nth(1).expect("apk");
    let data = std::fs::read(path).expect("read");
    let info = ovelo_apk::inspect_apk(&data).expect("inspect");
    println!("pkg: {}", info.manifest.package);
    println!("launcher: {:?}", info.manifest.launcher_activity);
    println!("activities:");
    for a in &info.manifest.activities {
        println!("  {}", a);
    }
}
