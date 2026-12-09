// sigdbg — verbose APK v2 signature verification debugging
use ovelo_apk::sig::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    match verify_v2(&bytes) {
        Ok(infos) => {
            for i in &infos {
                println!("OK signer alg={:#x} subject={} weak={}", i.sig_alg, i.subject, i.weak_digest);
            }
        }
        Err(e) => println!("ERR {e:?}"),
    }
}
