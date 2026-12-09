// sigdbg — verbose APK v2/v3 signature verification debugging
use ovelo_apk::sig::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let r = verify_v2(&bytes).or_else(|e| verify_v3(&bytes).map_err(|e3| {
        println!("v2: {} / v3: {}", e.cause(), e3.cause());
        e3
    }));
    match r {
        Ok(infos) => {
            for i in &infos {
                println!(
                    "OK signer alg={:#x} subject={} weak={}",
                    i.sig_alg, i.subject, i.weak_digest
                );
            }
        }
        Err(e) => println!("ERR {e:?}"),
    }
}
