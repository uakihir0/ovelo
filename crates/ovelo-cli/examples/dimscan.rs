//! Scan all TYPE_DIMENSION entries in an APK's arsc and print raw data
//! words plus decoded values — empirical anchor for complex_to_float.
use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let res = ApkResources::open(blob).unwrap();
    let mut n = 0;
    for typeix in 0x7f010000u32..0x7f200000 {
        let _ = typeix;
        break;
    }
    // iterate plausible id space across type bytes
    for id in (0x7f000000u32..0x7f200000).step_by(1) {
        if let Some(ev) = res.entry_value(id) {
            if ev.data_type == 0x05 {
                let radix = (ev.data >> 4) & 0x3;
                let unit = ev.data & 0xf;
                if n < 40 {
                    println!(
                        "{id:#x} {:?} data={:#x} radix={radix} unit={unit}",
                        res.resource_name(id).unwrap_or_default(),
                        ev.data
                    );
                }
                n += 1;
            }
        }
    }
    println!("total dim entries: {n}");
}
