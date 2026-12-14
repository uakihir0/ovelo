//! Benchmark manifest intent-filter scanning with memory-mapped APK files.
#![allow(unsafe_code)]
fn main() {
    let base = std::path::Path::new(&std::env::var("HOME").unwrap())
        .join(".ovelo/store/apks");
    let mut paths: Vec<_> = std::fs::read_dir(&base)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    paths.sort();
    let t0 = std::time::Instant::now();
    let mut done = 0usize;
    for path in &paths {
        let ts = std::time::Instant::now();
        let n = (|| -> Option<usize> {
            let file = std::fs::File::open(path).ok()?;
            let mmap = unsafe { memmap2::Mmap::map(&file) }.ok()?;
            let bytes: &[u8] = &mmap;
            let entries = ovelo_apk::zip::parse_central_directory(
                bytes,
                &ovelo_apk::zip::ZipLimits::default(),
            )
            .ok()?;
            let entry = entries.1.iter().find(|e| e.name == "AndroidManifest.xml")?;
            let xml = ovelo_apk::zip::read_entry(bytes, entry).ok()?;
            let info = ovelo_apk::manifest::parse_manifest(&xml).ok()?;
            Some(info.receiver_intent_filters.len()
                + info.activity_intent_filters.len()
                + info.service_intent_filters.len())
        })();
        let dt = ts.elapsed();
        if dt.as_millis() > 100 {
            println!("SLOW {:?} {}ms {:?}", path.file_name().unwrap(), dt.as_millis(), n);
        }
        if n.is_none() {
            println!("FAIL {:?}", path.file_name().unwrap());
        }
        done += 1;
        if done.is_multiple_of(500) {
            println!("{} in {:?}", done, t0.elapsed());
        }
    }
    println!("done {} apks in {:?}", done, t0.elapsed());
}
