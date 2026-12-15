# elftest-aarch64.so

Fixture for the in-process ELF loader tests: a minimal aarch64-linux
ET_DYN shared object exporting `answer` (-> 42), `addmul` (a*2+b) and
`caller` (internal cross-reference, -> 7).

Regenerate (macOS, no sysroot needed):

    clang -target aarch64-linux-gnu -c -fPIC -o elftest.o elftest.c
    ~/.rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld \
        -flavor gnu -shared -o elftest-aarch64.so elftest.o
