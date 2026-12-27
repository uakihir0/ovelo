//! Query the application/activity label resolution of an apk.

fn main() {
    let path = std::env::args().nth(1).expect("apk path");
    let cls = std::env::args().nth(2).unwrap_or_default();
    let data = std::fs::read(path).expect("read");
    println!("app label: {:?}", ovelo_dexrt::package_label(&data));
    if !cls.is_empty() {
        println!("activity label: {:?}", ovelo_dexrt::package_activity_label(&data, &cls));
    }
}
