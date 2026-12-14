//! Benchmark APK inspection across the local ovelo APK store.
fn main() {
    let store = std::path::Path::new(&std::env::var("HOME").unwrap()).join(".ovelo/store/apks");
    let mut total = 0usize; let mut n = 0; let mut bytes_total = 0u64;
    let t0 = std::time::Instant::now();
    for e in std::fs::read_dir(&store).unwrap() {
        let p = e.unwrap().path();
        let Ok(b) = std::fs::read(&p) else { continue };
        bytes_total += b.len() as u64;
        let t1 = std::time::Instant::now();
        let ok = ovelo_apk::inspect_apk(&b).is_ok();
        total += t1.elapsed().as_micros() as usize;
        if ok { n += 1; }
    }
    println!("apks={} parse_total={}ms wall={}ms total_mb={}", n, total/1000, t0.elapsed().as_millis(), bytes_total/1_000_000);
}
