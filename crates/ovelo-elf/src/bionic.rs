//! Bionic shim skeleton (design doc §05 phase 2).
//!
//! What this provides now:
//! * Per-thread `errno` and TLS slots — Android's Bionic keeps `errno` in the
//!   TLS area (`TLS_SLOT_ERRNO`); Apple keeps `x18` reserved and uses a
//!   different `tpidrro_el0` layout, so we cannot adopt Bionic's register
//!   conventions directly. The shim instead owns an explicit per-thread state
//!   object the runtime threads through calls.
//! * The fixed-argument integer memory/string functions (`memcpy`, `memset`,
//!   `strlen`, `strcmp`, `memmove`) implemented against the guest [`Image`].
//!
//! Deliberate TODOs (documented ABI differences, not bugs):
//! * Variadic functions (`printf` family, `open`, ...) — ARM64 variadic ABI
//!   spills named arguments differently; needs a trampoline that repacks the
//!   va_list. Not started.
//! * `x18` ShadowCallStack vs Apple-reserved — on macOS `x18` must not be
//!   used by host code, but Bionic-compiled objects treat it as the SCS
//!   pointer. The future JIT/JNI trampoline must save/restore or mask it.
//! * TLS layout — Bionic's TLS slot array (keys, stack guard, sanitizer)
//!   lives at a fixed negative offset from `tpidr_el0`; we model slots as a
//!   map for now and will need the real layout once pthread/emutls arrive.
//! * Syscalls — Bionic inlines raw syscalls (`svc #0`) in many paths; those
//!   must trap into the broker, not reach the host kernel.

use crate::{err, Image};
use ovelo_error::Result;
use std::collections::HashMap;

/// `TLS_SLOT_ERRNO` in Bionic's TLS array.
pub const TLS_SLOT_ERRNO: u32 = 0;

/// Synthetic shim function table: allowlisted `libc.so` imports resolve to
/// these vaddrs until real trampolines exist (§05 phase 2).
const SHIM_BASE: u64 = 0x7f00_0000_0000;
const SHIM_FNS: &[&str] = &["memcpy", "memmove", "memset", "strlen", "strcmp", "__errno"];

/// Shim entry address for an exported Bionic symbol, if implemented.
pub fn shim_addr(name: &str) -> Option<u64> {
    SHIM_FNS
        .iter()
        .position(|&f| f == name)
        .map(|i| SHIM_BASE + i as u64 * 0x10)
}

/// Per-thread Bionic state owned by the shim.
#[derive(Default)]
pub struct Bionic {
    errno: i32,
    tls: HashMap<u32, u64>,
}

impl Bionic {
    /// Fresh per-thread state (errno = 0, empty TLS slots).
    pub fn new() -> Self {
        Self::default()
    }

    /// Current `errno` value.
    pub fn errno(&self) -> i32 {
        self.errno
    }
    /// Set `errno` and mirror it into `TLS_SLOT_ERRNO`.
    pub fn set_errno(&mut self, v: i32) {
        self.errno = v;
        self.tls.insert(TLS_SLOT_ERRNO, v as u64);
    }
    /// Read a TLS slot (0 when unset).
    pub fn tls_slot(&self, slot: u32) -> u64 {
        self.tls.get(&slot).copied().unwrap_or(0)
    }
    /// Write a TLS slot.
    pub fn set_tls_slot(&mut self, slot: u32, v: u64) {
        self.tls.insert(slot, v);
    }

    /// `void *memcpy(void *dst, const void *src, size_t n) -> dst`.
    pub fn memcpy(&mut self, image: &mut Image, dst: u64, src: u64, n: u64) -> Result<u64> {
        let mut buf = vec![0u8; n as usize];
        image.read(src, &mut buf)?;
        image.write(dst, &buf)?;
        Ok(dst)
    }

    /// `void *memmove(...)` — overlap-safe.
    pub fn memmove(&mut self, image: &mut Image, dst: u64, src: u64, n: u64) -> Result<u64> {
        self.memcpy(image, dst, src, n) // snapshot into buf makes it overlap-safe
    }

    /// `void *memset(void *dst, int c, size_t n) -> dst`.
    pub fn memset(&mut self, image: &mut Image, dst: u64, c: u64, n: u64) -> Result<u64> {
        image.write(dst, &vec![c as u8; n as usize])?;
        Ok(dst)
    }

    /// `size_t strlen(const char *s)`.
    pub fn strlen(&self, image: &Image, s: u64) -> Result<u64> {
        let mut n = 0u64;
        loop {
            let mut b = [0u8; 1];
            image.read(s + n, &mut b)?;
            if b[0] == 0 {
                return Ok(n);
            }
            n += 1;
            if n > (1 << 26) {
                return Err(err("bionic.strlen.unbounded"));
            }
        }
    }

    /// `int strcmp(const char *a, const char *b)`.
    pub fn strcmp(&self, image: &Image, a: u64, b: u64) -> Result<i32> {
        let mut n = 0u64;
        loop {
            let (mut x, mut y) = ([0u8; 1], [0u8; 1]);
            image.read(a + n, &mut x)?;
            image.read(b + n, &mut y)?;
            if x[0] != y[0] {
                return Ok(x[0] as i32 - y[0] as i32);
            }
            if x[0] == 0 {
                return Ok(0);
            }
            n += 1;
            if n > (1 << 26) {
                return Err(err("bionic.strcmp.unbounded"));
            }
        }
    }

    /// Look up an implemented shim by export name (for `libc.so` resolution).
    /// Unknown names return `None` so the caller can raise `AbiSymbol` for
    /// imports Bionic does not yet cover.
    pub fn provides(name: &str) -> bool {
        SHIM_FNS.contains(&name)
    }
}

/// Bionic memory/string shim oracle pins — memcpy/memmove/memset/
/// strlen/strcmp exact against C semantics on the guest image.
#[cfg(test)]
mod bionic_probe_tests {
    use super::Bionic;
    use crate::image::{Image, PagePerm};

    fn img_with(init: &[(u64, &[u8])]) -> Image {
        let mut img = Image::new();
        img.map_segment(0x10000, &[], 0x4000, PagePerm::READ | PagePerm::WRITE).unwrap();
        for (addr, bytes) in init {
            img.write(*addr, bytes).unwrap();
        }
        img
    }

    #[test]
    fn probe_memcpy_memset() {
        let mut b = Bionic::new();
        let mut img = img_with(&[(0x10100, b"hello world")]);
        // memcpy 5 bytes from "hello" to 0x10200
        b.memcpy(&mut img, 0x10200, 0x10100, 5).unwrap();
        let mut buf = [0u8; 5];
        img.read(0x10200, &mut buf).unwrap();
        assert_eq!(&buf, b"hello");
        // memset 3 bytes of 0x41 at 0x10200
        b.memset(&mut img, 0x10200, 0x41, 3).unwrap();
        img.read(0x10200, &mut buf[..3]).unwrap();
        assert_eq!(&buf[..3], b"AAA");
        // memcpy returns dst
        assert_eq!(b.memcpy(&mut img, 0x10300, 0x10100, 2).unwrap(), 0x10300);
    }

    #[test]
    fn probe_memmove_overlap() {
        let mut b = Bionic::new();
        let mut img = img_with(&[(0x10100, b"abcdefgh")]);
        // forward overlap: move [0x10100..0x10105] to 0x10102 — must not smear
        b.memmove(&mut img, 0x10102, 0x10100, 5).unwrap();
        let mut buf = [0u8; 8];
        img.read(0x10100, &mut buf).unwrap();
        assert_eq!(&buf, b"ababcdeh", "overlap-safe: {buf:?}");
    }

    #[test]
    fn probe_strlen_strcmp() {
        let b = Bionic::new();
        let img = img_with(&[(0x10100, b"abc\0"), (0x10200, b"abd\0")]);
        assert_eq!(b.strlen(&img, 0x10100).unwrap(), 3);
        assert_eq!(b.strlen(&img, 0x10103).unwrap(), 0, "at terminator");
        // strcmp abc vs abd — negative (c < d)
        let r = b.strcmp(&img, 0x10100, 0x10200).unwrap();
        assert!(r < 0, "abc < abd: {r}");
        // equal strings
        assert_eq!(b.strcmp(&img, 0x10100, 0x10100).unwrap(), 0);
        // abd vs abc — positive
        assert!(b.strcmp(&img, 0x10200, 0x10100).unwrap() > 0);
    }
}
