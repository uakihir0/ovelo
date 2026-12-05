//! Build script: link-time main-thread stack sizing for deep dex recursion.

fn main() {
    // dex execution recurses natively once per guest method invocation;
    // deep measure/layout passes (compose measureAndLayout over the node
    // tree) nest thousands of calls and exhaust the default 8MB macOS
    // main-thread stack (winit pins dex execution to the main thread).
    // The main thread's stack size is fixed at exec time from the Mach-O
    // header, so it must be raised at link time — 1GB. Linux/Android
    // builds are unaffected (their main-thread stack follows ulimit).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bin=ovelo=-Wl,-stack_size,0x20000000");
    }
}
