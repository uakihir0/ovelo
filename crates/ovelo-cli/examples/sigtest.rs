//! Quick harness for running verify_v1 against a real foxydroid index jar.
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let bytes = std::fs::read(path).expect("read");
    match ovelo_apk::sig::verify_v1(&bytes) {
        Ok(infos) => {
            println!("verify_v1 OK: {} signers, cert_der len {}", infos.len(), infos.first().map(|i| i.cert_der.len()).unwrap_or(0));
        }
        Err(e) => println!("verify_v1 FAIL: {e}"),
    }
}
